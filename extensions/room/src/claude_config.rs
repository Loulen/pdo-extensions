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
//!
//! Two more things, for the calls. Whether Claude Code waits for an answer in
//! its terminal: to the core, a session that asks for an approval still runs,
//! but Claude Code writes `"status": "waiting"` in `sessions/<its process>.json`.
//! And whether « Voice requests while locked » is on, by the key
//! `voiceRequestsWhileLocked` of `.claude.json`; absent, it is off. Both were
//! read on 2.1.358, and are no contract: the page says nothing of what cannot be
//! read, and reminds of the setting.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime};

use pdo_extension_kit::serde_json::{self, Value};
use serde::Serialize;

use crate::processes;

/// How often a file of a session that was not there is looked for: this reads
/// every process of the machine.
const SEARCH: Duration = Duration::from_secs(5);

pub struct ClaudeConfig {
    /// The home folder of the sessions whose environment cannot be read.
    home: PathBuf,
    /// The sessions seen past the question: it is asked once.
    answered: Mutex<HashSet<String>>,
    /// By session.
    files: Mutex<HashMap<String, Files>>,
}

/// Whether Claude does what it is asked aloud, by the setting « Voice requests
/// while locked » of its session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum VoiceRequests {
    On,
    Off,
    /// The configuration of the session cannot be read.
    Unknown,
}

/// The files of the Claude Code of a session.
struct Files {
    searched: Instant,
    /// `sessions/<process>.json`, once it is there.
    status: Option<PathBuf>,
    /// `.claude.json`, once the environment of the session is read.
    config: Option<PathBuf>,
    /// What `config` said, and when it was written.
    voice: Option<(SystemTime, VoiceRequests)>,
}

impl ClaudeConfig {
    pub fn under(home: &Path) -> Self {
        Self {
            home: home.to_path_buf(),
            answered: Mutex::default(),
            files: Mutex::default(),
        }
    }

    /// Whether the Claude Code of the live session `id` waits for an answer in
    /// its terminal. `false` when nothing tells.
    pub fn waits(&self, id: &str) -> bool {
        self.with_files(id, |files| {
            let status = std::fs::read(files.status.as_ref()?).ok()?;
            let status: Value = serde_json::from_slice(&status).ok()?;
            Some(status["status"] == "waiting")
        })
        .unwrap_or_default()
    }

    /// Whether « Voice requests while locked » is on for the live session `id`.
    pub fn voice_requests(&self, id: &str) -> VoiceRequests {
        self.with_files(id, |files| {
            let config = files.config.as_ref()?;
            let written = std::fs::metadata(config).ok()?.modified().ok()?;
            if files.voice.is_none_or(|(at, _)| at != written) {
                // Half written, it is read again the next time.
                let config = std::fs::read(config).ok()?;
                let config: Value = serde_json::from_slice(&config).ok()?;
                let on = config["voiceRequestsWhileLocked"] == true;
                let voice = [VoiceRequests::Off, VoiceRequests::On][usize::from(on)];
                files.voice = Some((written, voice));
            }
            files.voice
        })
        .map_or(VoiceRequests::Unknown, |(_, voice)| voice)
    }

    /// The session `id` ended.
    pub fn forget(&self, id: &str) {
        lock(&self.files).remove(id);
    }

    /// Reads something of the files of the session `id`, looked for again now
    /// and then while one is not there.
    fn with_files<T>(&self, id: &str, read: impl FnOnce(&mut Files) -> T) -> T {
        let mut known = lock(&self.files);
        let there = |file: &Option<PathBuf>| file.as_ref().is_some_and(|file| file.is_file());
        let search = known.get(id).is_none_or(|files| {
            !(there(&files.status) && there(&files.config)) && files.searched.elapsed() > SEARCH
        });
        if search {
            known.insert(id.to_string(), self.search(id));
        }
        read(known.get_mut(id).expect("it was just put there"))
    }

    fn search(&self, id: &str) -> Files {
        let mut files = Files {
            searched: Instant::now(),
            status: None,
            config: None,
            voice: None,
        };
        for process in processes::of_session(id) {
            files.config.get_or_insert_with(|| {
                let home = variable(&process.environment, "CLAUDE_CONFIG_DIR")
                    .or_else(|| variable(&process.environment, "HOME"));
                home.unwrap_or_else(|| self.home.clone())
                    .join(".claude.json")
            });
            // The first one: Claude Code may run another in its turn.
            let number = process.folder.file_name().unwrap_or_default();
            let name = Path::new(number).with_extension("json");
            let status = self
                .folder(&process.environment)
                .join("sessions")
                .join(name);
            if status.is_file() {
                files.status = Some(status);
                break;
            }
        }
        files
    }

    /// The configuration folder of a Claude Code that has `environment`.
    fn folder(&self, environment: &[u8]) -> PathBuf {
        variable(environment, "CLAUDE_CONFIG_DIR").unwrap_or_else(|| {
            let home = variable(environment, "HOME");
            home.unwrap_or_else(|| self.home.clone()).join(".claude")
        })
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
            processes::of_session(id).find_map(|p| resumed(&p.folder).map(|c| (p, c)))?;
        let folder = self.folder(&process.environment);
        is_written(&folder.join("projects"), &conversation)
    }

    fn answered(&self) -> std::sync::MutexGuard<'_, HashSet<String>> {
        lock(&self.answered)
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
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
    processes::of_session(id)
        .next()
        .map(|process| process.environment)
        .unwrap_or_default()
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
    use std::time::{Duration, Instant};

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
        // Empty for an instant after the launch.
        let limit = Instant::now() + Duration::from_secs(10);
        while environment_of(&id).is_empty() && Instant::now() < limit {
            std::thread::sleep(Duration::from_millis(5));
        }
        let claude = ClaudeConfig::under(home.path());
        let asks = claude.asks_for_trust(&id, Path::new("/work/repo"));
        session.kill().unwrap();
        session.wait().unwrap();
        assert!(!asks);
    }
}
