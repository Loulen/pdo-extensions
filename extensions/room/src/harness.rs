//! The Harnais vocal, `claude-voice`: the harness every Room runs on, declared
//! in the instance's harness file (`<home>/.pdo/harnesses/descriptors.yaml`).
//!
//! That file belongs to a person: Room only ever adds its block at the end, and
//! only when reading the result back gives the same file plus that one harness.
//! Anything else (another indentation, a flow mapping, a file the core cannot
//! read…) changes nothing: the page shows the block to copy.

use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde_yaml::Value;

/// The harness's name.
pub const NAME: &str = "claude-voice";

/// The key of the harnesses in the file.
const HARNESSES: &str = "harnesses";

/// The harness, as it is added under `harnesses:`.
///
/// - No `CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC`, and `DISABLE_TELEMETRY`
///   emptied: either one takes the voice call out of Claude Code.
/// - `--permission-mode default`: approvals are asked on screen.
/// - `--allowedTools` allows in advance what showing something on the Écran
///   partagé takes, and nothing else: one command, and writing the pages to show
///   in the folder Room keeps them in (`screen`). Claude Code asks for approval
///   when the page is in the command: a quote after a brace is enough. The option
///   takes several values: another one must follow it, or it would swallow the
///   prompt.
/// - `resume_by_id`: without it, a relaunch would start an empty conversation.
const BLOCK: &str = r#"  claude-voice:
    binary: claude
    launch: ["exec", "claude", '--allowedTools "Bash(pdo ext room show:*)" "Edit(~/.pdo/extensions/room/pages/**)"', "--permission-mode default", "--model {model}", "--effort {effort}", "--session-id {session_id}", "{prompt}"]
    resume: ["exec", "claude", '--allowedTools "Bash(pdo ext room show:*)" "Edit(~/.pdo/extensions/room/pages/**)"', "--permission-mode default", "{resume}", "--model {model}", "--effort {effort}"]
    resume_by_id: "--resume"
    resume_blind: "--continue"
    env: { DISABLE_TELEMETRY: "" }
"#;

/// The block to copy by hand. A second `harnesses:` line would make the core
/// ignore the whole file, hence its comment.
pub fn block_to_copy() -> String {
    format!("{HARNESSES}: # leave this line out if your file already has it\n{BLOCK}")
}

/// What « Add it » did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Added {
    /// The harness is declared now.
    Yes,
    /// It was declared already: nothing changed.
    Already,
    /// It could not be added without a risk: nothing changed.
    ByHand,
}

/// The harness file of the instance.
pub struct HarnessFile {
    path: PathBuf,
    /// One « Add it » at a time.
    adding: Mutex<()>,
}

impl HarnessFile {
    /// The harness file of the PDO whose home folder is `home`.
    pub fn under(home: &Path) -> Self {
        Self {
            path: home.join(".pdo").join("harnesses").join("descriptors.yaml"),
            adding: Mutex::new(()),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Whether the harness is declared, whatever its content.
    pub fn is_declared(&self) -> bool {
        std::fs::read_to_string(&self.path)
            .ok()
            .and_then(|text| serde_yaml::from_str(&text).ok())
            .is_some_and(|file| declares(&file))
    }

    /// Declares the harness at the end of the file, or leaves the file as it is.
    pub fn add(&self) -> Added {
        let _one = self.adding.lock().unwrap_or_else(|e| e.into_inner());
        match std::fs::read_to_string(&self.path) {
            Ok(text) => match addition(&text) {
                Addition::Declared => Added::Already,
                Addition::Append(end) => done(append(&self.path, &text, &end)),
                Addition::Unsafe => Added::ByHand,
            },
            Err(e) if e.kind() == ErrorKind::NotFound => done(create(&self.path)),
            Err(_) => Added::ByHand,
        }
    }
}

fn done(written: std::io::Result<()>) -> Added {
    match written {
        Ok(()) => Added::Yes,
        Err(e) => {
            eprintln!("room: the harness file was left as it was: {e}");
            Added::ByHand
        }
    }
}

fn declares(file: &Value) -> bool {
    file.get(HARNESSES).and_then(|h| h.get(NAME)).is_some()
}

/// What adding the harness to a file takes.
#[derive(Debug, PartialEq, Eq)]
enum Addition {
    Declared,
    /// To write after the file's last byte.
    Append(String),
    Unsafe,
}

fn addition(text: &str) -> Addition {
    let Ok(before) = serde_yaml::from_str::<Value>(text) else {
        return Addition::Unsafe;
    };
    if declares(&before) {
        return Addition::Declared;
    }
    let has_key = before.get(HARNESSES).is_some();
    let mut end = String::new();
    if !text.is_empty() {
        if !text.ends_with('\n') {
            end.push('\n');
        }
        end.push('\n');
    }
    if !has_key {
        end.push_str(HARNESSES);
        end.push_str(":\n");
    }
    end.push_str(BLOCK);
    if text.contains("\r\n") {
        end = end.replace('\n', "\r\n");
    }
    // Read back: the same file, plus this harness at its place.
    let after = serde_yaml::from_str::<Value>(&format!("{text}{end}"));
    match (after, with_harness(before)) {
        (Ok(after), Some(expected)) if after == expected => Addition::Append(end),
        _ => Addition::Unsafe,
    }
}

/// `file` plus the harness; `None` when it has no place for it.
fn with_harness(file: Value) -> Option<Value> {
    let harness: Value = serde_yaml::from_str::<Value>(BLOCK)
        .ok()?
        .get(NAME)?
        .clone();
    let mut file = match file {
        Value::Null => serde_yaml::Mapping::new(),
        Value::Mapping(file) => file,
        _ => return None,
    };
    let harnesses = file
        .entry(HARNESSES.into())
        .or_insert(Value::Mapping(Default::default()));
    if harnesses.is_null() {
        *harnesses = Value::Mapping(Default::default());
    }
    harnesses.as_mapping_mut()?.insert(NAME.into(), harness);
    Some(Value::Mapping(file))
}

/// Writes `end` after the last byte of the file at `path`, which must still
/// hold `text`; a write that fails is taken back.
fn append(path: &Path, text: &str, end: &str) -> std::io::Result<()> {
    let mut file = std::fs::OpenOptions::new().append(true).open(path)?;
    if std::fs::read(path)? != text.as_bytes() {
        return Err(std::io::Error::other("it changed in the meantime"));
    }
    if let Err(e) = file
        .write_all(end.as_bytes())
        .and_then(|()| file.sync_all())
    {
        file.set_len(text.len() as u64)?;
        return Err(e);
    }
    Ok(())
}

/// Creates the file at `path` with the harness alone; never over a file.
fn create(path: &Path) -> std::io::Result<()> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let mut file = std::fs::File::create_new(path)?;
    if let Err(e) = file.write_all(format!("{HARNESSES}:\n{BLOCK}").as_bytes()) {
        drop(file);
        let _ = std::fs::remove_file(path);
        return Err(e);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A file as people write it: comments, block lists, another harness.
    const PI: &str = "# My harnesses\n\nharnesses:\n  pi:\n    binary: pi\n    # resident\n    launch:\n      - exec\n      - pi\n      - \"{prompt}\"\n    env:\n      PI_TELEMETRY: \"0\"\n";

    fn file(text: Option<&str>) -> (tempfile::TempDir, HarnessFile) {
        let home = tempfile::tempdir().unwrap();
        let file = HarnessFile::under(home.path());
        if let Some(text) = text {
            std::fs::create_dir_all(file.path().parent().unwrap()).unwrap();
            std::fs::write(file.path(), text).unwrap();
        }
        (home, file)
    }

    fn read(file: &HarnessFile) -> String {
        std::fs::read_to_string(file.path()).unwrap()
    }

    fn harness(text: &str) -> Value {
        serde_yaml::from_str::<Value>(text).unwrap()[HARNESSES][NAME].clone()
    }

    fn strings(value: &Value) -> Vec<&str> {
        value
            .as_sequence()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap())
            .collect()
    }

    #[test]
    fn the_block_declares_a_harness_the_core_launches_and_resumes() {
        let harness = harness(&block_to_copy());
        for argv in ["launch", "resume"] {
            let argv = strings(&harness[argv]);
            // The core refuses a harness whose binary does not lead its pane.
            assert_eq!(argv[..2], ["exec", harness["binary"].as_str().unwrap()]);
            // One command and one folder allowed in advance, and an option after
            // them whatever the model and the effort: a token with an empty hole
            // is dropped.
            let allowed: Vec<_> = argv.iter().filter(|a| a.contains("allowed")).collect();
            assert_eq!(
                allowed,
                [
                    &r#"--allowedTools "Bash(pdo ext room show:*)" "Edit(~/.pdo/extensions/room/pages/**)""#
                ]
            );
            let at = argv.iter().position(|a| a.contains("allowed")).unwrap();
            assert_eq!(argv[at + 1], "--permission-mode default");
        }
        assert_eq!(strings(&harness["launch"]).last(), Some(&"{prompt}"));
        assert!(strings(&harness["launch"]).contains(&"--session-id {session_id}"));
        assert!(strings(&harness["resume"]).contains(&"{resume}"));
        assert_eq!(harness["resume_by_id"], "--resume");
        assert_eq!(harness["resume_blind"], "--continue");
        let env = harness["env"].as_mapping().unwrap();
        assert_eq!(env.len(), 1);
        assert_eq!(env["DISABLE_TELEMETRY"], "");
    }

    #[test]
    fn it_is_added_at_the_end_and_every_byte_before_stays() {
        for text in [
            PI,
            PI.trim_end(),
            &PI.replace('\n', "\r\n"),
            "# nothing yet\n",
            "",
            "harnesses:\n",
            "other: 1\n",
        ] {
            let (_home, file) = file(Some(text));
            assert!(!file.is_declared());
            assert_eq!(file.add(), Added::Yes, "{text:?}");
            let after = read(&file);
            assert!(after.starts_with(text), "{after}");
            assert_eq!(harness(&after), harness(&block_to_copy()));
            assert!(file.is_declared());
        }
    }

    #[test]
    fn an_absent_file_is_created() {
        let (_home, file) = file(None);
        assert!(!file.is_declared());
        assert_eq!(file.add(), Added::Yes);
        assert_eq!(harness(&read(&file)), harness(&block_to_copy()));
    }

    #[test]
    fn a_harness_declared_already_is_never_changed() {
        for text in [
            "harnesses:\n  claude-voice:\n    binary: mine\n",
            "harnesses: { claude-voice: { binary: mine } }\n",
            "harnesses:\n  claude-voice:\n",
        ] {
            let (_home, file) = file(Some(text));
            assert!(file.is_declared());
            assert_eq!(file.add(), Added::Already);
            assert_eq!(read(&file), text);
        }
        let (_home, file) = file(Some(PI));
        assert_eq!(file.add(), Added::Yes);
        let once = read(&file);
        assert_eq!(file.add(), Added::Already);
        assert_eq!(read(&file), once);
    }

    #[test]
    fn anything_unexpected_changes_nothing() {
        for text in [
            // Another indentation.
            "harnesses:\n    pi:\n        binary: pi\n",
            "harnesses:\n pi:\n  binary: pi\n",
            // A flow mapping.
            "harnesses: { pi: { binary: pi } }\n",
            "harnesses: {}\n",
            // `harnesses` is not the last key: the end belongs to another.
            "harnesses:\n  pi:\n    binary: pi\nother:\n  a: 1\n",
            // Not a mapping, or a file the core cannot read.
            "- pi\n",
            "harnesses:\n  - pi\n",
            "harnesses: [pi\n",
            "harnesses:\n  pi:\n    binary: pi\n  pi:\n    binary: pi\n",
            // The document is closed, or there are two.
            "harnesses:\n  pi:\n    binary: pi\n...\n",
            "a: 1\n---\nb: 2\n",
            // A text that keeps its trailing lines would change.
            "harnesses:\n  pi:\n    binary: pi\n    note: |+\n      text\n",
        ] {
            let (_home, file) = file(Some(text));
            assert_eq!(file.add(), Added::ByHand, "{text}");
            assert_eq!(read(&file), text);
        }
    }

    #[test]
    fn a_file_changed_in_the_meantime_is_left_alone() {
        let (_home, file) = file(Some(PI));
        assert!(append(file.path(), "what was read before\n", BLOCK).is_err());
        assert_eq!(read(&file), PI);
    }

    #[test]
    fn a_file_that_is_not_text_is_left_alone() {
        let (_home, file) = file(Some(""));
        std::fs::write(file.path(), [0xff, 0xfe, 0x00]).unwrap();
        assert_eq!(file.add(), Added::ByHand);
        assert_eq!(std::fs::read(file.path()).unwrap(), [0xff, 0xfe, 0x00]);
    }
}
