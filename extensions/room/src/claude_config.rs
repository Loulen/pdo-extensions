//! What Room reads, and never writes, of Claude Code's own configuration: the
//! one of the session itself, since an extension of identity may give each
//! person another folder (`CLAUDE_CONFIG_DIR`).
//!
//! No hook of the core says that Claude Code asks « Trust this folder? »: the
//! page learns it here. Claude Code records the answer in `.claude.json`, for
//! the folder; `trusts` says which other folders are enough.
//!
//! Nor does the core know whether a conversation of the Harnais vocal was ever
//! written: it relaunches with `--resume <id>`, and Claude Code ends at once
//! when it finds none. The page learns it here too, from the command line and
//! the environment of the relaunched session.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use pdo_extension_kit::serde_json::{self, Value};

pub struct ClaudeConfig {
    /// The home folder of the sessions whose environment cannot be read.
    home: PathBuf,
    /// The sessions seen past the question: it is asked once.
    answered: Mutex<HashSet<String>>,
}

impl ClaudeConfig {
    pub fn under(home: &Path) -> Self {
        Self {
            home: home.to_path_buf(),
            answered: Mutex::new(HashSet::new()),
        }
    }

    /// Whether the live session `id`, working in `cwd`, still asks if its
    /// folder is trusted. `false` when nothing tells.
    pub fn asks_for_trust(&self, id: &str, cwd: &Path) -> bool {
        if self.answered().contains(id) {
            return false;
        }
        let environment = environment_of(id);
        let home = variable(&environment, "HOME").unwrap_or_else(|| self.home.clone());
        let file = variable(&environment, "CLAUDE_CONFIG_DIR")
            .unwrap_or_else(|| home.clone())
            .join(".claude.json");
        let config: Value = match std::fs::read(&file) {
            Ok(text) => match serde_json::from_slice(&text) {
                Ok(config) => config,
                Err(_) => return false,
            },
            // Claude Code never ran there: it asks before anything else.
            Err(e) => return e.kind() == std::io::ErrorKind::NotFound,
        };
        if !trusts(&config, cwd) {
            return !same_folder(cwd, &home);
        }
        // Only what was read in the session's own configuration is kept.
        if !environment.is_empty() {
            self.answered().insert(id.to_string());
        }
        false
    }

    /// Whether the conversation the session `id` was relaunched into is
    /// written; `None` while nothing tells.
    pub fn resumes_a_conversation(&self, id: &str) -> Option<bool> {
        let (process, conversation) =
            processes_of(id).find_map(|p| resumed(&p.folder).map(|c| (p, c)))?;
        let folder = variable(&process.environment, "CLAUDE_CONFIG_DIR").unwrap_or_else(|| {
            let home = variable(&process.environment, "HOME");
            home.unwrap_or_else(|| self.home.clone()).join(".claude")
        });
        is_written(&folder.join("projects"), &conversation)
    }

    fn answered(&self) -> std::sync::MutexGuard<'_, HashSet<String>> {
        self.answered.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// Whether `config` trusts `cwd`, by the rule of Claude Code (observed on
/// 2.1.358): a folder above it that is trusted is enough, but only up to the root
/// of its Git repository. A trusted parent says nothing of a repository inside
/// it. For a worktree, the repository it comes from is enough too. Only real
/// paths count, not the links that lead to them.
fn trusts(config: &Value, cwd: &Path) -> bool {
    let cwd = cwd.canonicalize().unwrap_or_else(|_| cwd.to_path_buf());
    let root = cwd.ancestors().find(|folder| folder.join(".git").exists());
    let main = root.and_then(main_repository);
    cwd.ancestors()
        .take_while(|folder| root.is_none_or(|root| folder.starts_with(root)))
        .chain(main.as_deref())
        .any(|folder| {
            let folder = folder.to_string_lossy();
            config["projects"][folder.as_ref()]["hasTrustDialogAccepted"] == true
        })
}

/// The repository the worktree at `root` comes from: the folder that holds its
/// `.git`, or the repository itself when it is bare. `None` when `root` is no
/// worktree.
fn main_repository(root: &Path) -> Option<PathBuf> {
    let link = std::fs::read_to_string(root.join(".git")).ok()?;
    let git = root.join(link.strip_prefix("gitdir:")?.trim());
    let common = std::fs::read_to_string(git.join("commondir")).ok()?;
    let common = git.join(common.trim()).canonicalize().ok()?;
    if common.ends_with(".git") {
        common.parent().map(Path::to_path_buf)
    } else {
        Some(common)
    }
}

/// The answer given for the home folder is never recorded: nothing tells.
fn same_folder(a: &Path, b: &Path) -> bool {
    a == b || matches!((a.canonicalize(), b.canonicalize()), (Ok(a), Ok(b)) if a == b)
}

/// Whether the folder `projects` of Claude Code, one folder for each working
/// folder, holds `conversation`; `None` when it cannot be read.
fn is_written(projects: &Path, conversation: &str) -> Option<bool> {
    let folders = match std::fs::read_dir(projects) {
        Ok(folders) => folders,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Some(false),
        Err(_) => return None,
    };
    let file = format!("{conversation}.jsonl");
    for folder in folders {
        if folder.ok()?.path().join(&file).is_file() {
            return Some(true);
        }
    }
    Some(false)
}

/// The conversation the process at `folder` was asked to resume.
fn resumed(folder: &Path) -> Option<String> {
    let line = std::fs::read(folder.join("cmdline")).ok()?;
    let mut arguments = line.split(|b| *b == 0).skip_while(|a| *a != b"--resume");
    let id = std::str::from_utf8(arguments.nth(1)?).ok()?;
    (!id.is_empty()).then(|| id.to_string())
}

/// The environment of the session `id`; empty when no process has it.
fn environment_of(id: &str) -> Vec<u8> {
    processes_of(id)
        .next()
        .map(|process| process.environment)
        .unwrap_or_default()
}

struct Process {
    /// Its folder in `/proc`.
    folder: PathBuf,
    environment: Vec<u8>,
}

/// The processes of the session `id`: those of this user that carry its
/// `PDO_SESSION_ID`. None off Linux.
fn processes_of(id: &str) -> impl Iterator<Item = Process> {
    let wanted = format!("PDO_SESSION_ID={id}").into_bytes();
    std::fs::read_dir("/proc")
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.file_name().as_encoded_bytes()[0].is_ascii_digit())
        .filter_map(|entry| {
            let folder = entry.path();
            let environment = std::fs::read(folder.join("environ")).ok()?;
            Some(Process {
                folder,
                environment,
            })
        })
        .filter(move |process| process.environment.split(|b| *b == 0).any(|v| v == wanted))
}

/// The folder the variable `name` of `environment` names, if it is set.
fn variable(environment: &[u8], name: &str) -> Option<PathBuf> {
    environment
        .split(|b| *b == 0)
        .filter_map(|v| std::str::from_utf8(v).ok()?.split_once('='))
        .find(|(n, value)| *n == name && !value.is_empty())
        .map(|(_, value)| PathBuf::from(value))
}

#[cfg(test)]
mod tests {
    use super::*;
    use pdo_extension_kit::serde_json::json;

    fn config(home: &Path, folder: &str, accepted: bool) {
        let config = json!({ "projects": { folder: { "hasTrustDialogAccepted": accepted } } });
        std::fs::write(home.join(".claude.json"), config.to_string()).unwrap();
    }

    #[test]
    fn it_asks_until_the_folder_or_one_above_is_trusted() {
        let home = tempfile::tempdir().unwrap();
        let claude = ClaudeConfig::under(home.path());
        let cwd = Path::new("/work/repo");
        assert!(claude.asks_for_trust("s1", cwd), "Claude never ran there");
        config(home.path(), "/work/repo", false);
        assert!(claude.asks_for_trust("s1", cwd));
        config(home.path(), "/work/other", true);
        assert!(claude.asks_for_trust("s1", cwd));
        config(home.path(), "/work", true);
        assert!(!claude.asks_for_trust("s1", cwd));
        config(home.path(), "/work/repo", true);
        assert!(!claude.asks_for_trust("s2", cwd));
    }

    /// Each case was tried on Claude Code 2.1.358.
    #[test]
    fn a_trusted_folder_above_a_repository_does_not_answer_for_it() {
        let work = tempfile::tempdir().unwrap();
        let work = work.path().canonicalize().unwrap();
        let folder = |path: &str| {
            std::fs::create_dir_all(work.join(path)).unwrap();
        };
        folder("plain/a");
        folder("repo/.git/worktrees/tree");
        folder("repo/a/b");
        folder("repo/nested/.git");
        folder("bare.git/worktrees/bare-tree");
        for (tree, repository) in [("tree", "repo/.git"), ("bare-tree", "bare.git")] {
            folder(tree);
            let git = work.join(repository).join("worktrees").join(tree);
            std::fs::write(git.join("commondir"), "../..\n").unwrap();
            let link = format!("gitdir: {}\n", git.display());
            std::fs::write(work.join(tree).join(".git"), link).unwrap();
        }
        #[cfg(unix)]
        std::os::unix::fs::symlink(work.join("repo"), work.join("link")).unwrap();

        for (cwd, trusted, enough) in [
            ("plain/a", "", true),
            ("repo", "", false),
            ("repo", "repo", true),
            ("repo/a/b", "", false),
            ("repo/a/b", "repo", true),
            ("repo/a/b", "repo/a", true),
            ("repo/nested", "repo", false),
            ("tree", "", false),
            ("tree", "tree", true),
            ("tree", "repo", true),
            ("bare-tree", "", false),
            ("bare-tree", "bare.git", true),
            #[cfg(unix)]
            ("link", "repo", true),
            #[cfg(unix)]
            ("link", "link", false),
        ] {
            let trusted_folder = match trusted {
                "" => work.clone(),
                inside => work.join(inside),
            };
            let config = json!({ "projects": {
                trusted_folder.to_str().unwrap(): { "hasTrustDialogAccepted": true }
            } });
            assert_eq!(
                trusts(&config, &work.join(cwd)),
                enough,
                "{cwd:?} with {trusted:?} trusted"
            );
        }
    }

    #[test]
    fn nothing_is_said_when_nothing_tells() {
        let home = tempfile::tempdir().unwrap();
        let claude = ClaudeConfig::under(home.path());
        config(home.path(), "/work/other", true);
        assert!(
            !claude.asks_for_trust("s1", home.path()),
            "the home's answer is never recorded"
        );
        std::fs::write(home.path().join(".claude.json"), "{ half").unwrap();
        assert!(!claude.asks_for_trust("s2", Path::new("/work/repo")));
    }

    /// The session's own configuration folder wins over the home's.
    #[cfg(target_os = "linux")]
    #[test]
    fn the_configuration_is_the_one_of_the_session() {
        let home = tempfile::tempdir().unwrap();
        let personal = tempfile::tempdir().unwrap();
        config(home.path(), "/work/repo", false);
        config(personal.path(), "/work/repo", true);
        let id = format!("pdo-hosted-test-{}", std::process::id());
        let mut session = std::process::Command::new("sleep")
            .arg("30")
            .env("PDO_SESSION_ID", &id)
            .env("CLAUDE_CONFIG_DIR", personal.path())
            .spawn()
            .unwrap();
        let claude = ClaudeConfig::under(home.path());
        let asks = claude.asks_for_trust(&id, Path::new("/work/repo"));
        session.kill().unwrap();
        session.wait().unwrap();
        assert!(!asks);
    }
}
