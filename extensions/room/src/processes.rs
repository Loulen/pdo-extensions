//! The processes of this machine, read in `/proc`. None off Linux.

use std::path::PathBuf;

pub struct Process {
    /// Its folder in `/proc`.
    pub folder: PathBuf,
    pub environment: Vec<u8>,
}

fn folders() -> impl Iterator<Item = PathBuf> {
    std::fs::read_dir("/proc")
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.file_name().as_encoded_bytes()[0].is_ascii_digit())
        .map(|entry| entry.path())
}

/// The processes of the session `id`: those of this user that carry its
/// `PDO_SESSION_ID`.
pub fn of_session(id: &str) -> impl Iterator<Item = Process> + '_ {
    folders()
        .filter_map(|folder| {
            let environment = std::fs::read(folder.join("environ")).ok()?;
            Some(Process {
                folder,
                environment,
            })
        })
        .filter(move |process| carries(&process.environment, id))
}

/// Whether `process` is one of the session `id`.
pub fn is_of_session(process: u32, id: &str) -> bool {
    let environment = std::fs::read(format!("/proc/{process}/environ")).unwrap_or_default();
    carries(&environment, id)
}

fn carries(environment: &[u8], id: &str) -> bool {
    let wanted = format!("PDO_SESSION_ID={id}").into_bytes();
    environment.split(|b| *b == 0).any(|v| v == wanted)
}

/// The processes `argument` was given to, as it is.
pub fn with_argument(argument: &str) -> Vec<i32> {
    folders()
        .filter(|folder| {
            std::fs::read(folder.join("cmdline"))
                .is_ok_and(|line| line.split(|b| *b == 0).any(|a| a == argument.as_bytes()))
        })
        .filter_map(|folder| folder.file_name()?.to_str()?.parse().ok())
        .collect()
}

/// Sends `signal` to `process`; one that is gone is no failure.
pub fn signal(process: i32, signal: libc::c_int) {
    // SAFETY: a system call on numbers; it touches no memory of this process.
    unsafe { libc::kill(process, signal) };
}
