//! What the machine that runs PDO has for the sound: its programs, its ALSA
//! plugin, the sound server of its user.

use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use super::server::run;

/// The plugin that leads ALSA, which Claude Code uses, to PulseAudio.
const ALSA_PLUGIN: &str = "libasound_module_pcm_pulse.so";

/// How long the user's sound server may take to say what it is: a session waits
/// for the answer, and the core waits two seconds in all.
const ANSWER: Duration = Duration::from_millis(1000);

#[derive(Debug, Clone)]
pub struct Machine {
    pub linux: bool,
    /// Where its programs are.
    pub programs: Vec<PathBuf>,
    /// Where its libraries are; ALSA's plugins are in `alsa-lib`, there or one
    /// folder below.
    pub libraries: Vec<PathBuf>,
    /// The socket of its user's sound server, there or not.
    pub server: PathBuf,
}

impl Machine {
    /// The machine this process runs on.
    pub fn here() -> Self {
        let path = std::env::var_os("PATH").unwrap_or_default();
        let mut programs: Vec<_> = std::env::split_paths(&path).collect();
        programs.push("/usr/bin".into());
        Self {
            linux: cfg!(target_os = "linux"),
            programs,
            libraries: ["/usr/lib", "/usr/lib64"].map(PathBuf::from).into(),
            server: user_server(),
        }
    }

    pub(super) fn program(&self, name: &str) -> Option<PathBuf> {
        let files = self.programs.iter().map(|folder| folder.join(name));
        files.into_iter().find(|file| file.is_file())
    }

    /// The Debian and Ubuntu packages a Room lacks here, on a private server or
    /// on the user's.
    pub(super) fn missing(&self, private: bool) -> Vec<&'static str> {
        let mut packages = Vec::new();
        if private && self.program("pulseaudio").is_none() {
            // It brings its utils.
            packages.push("pulseaudio");
        } else if ["pactl", "pacat", "parec"]
            .iter()
            .any(|name| self.program(name).is_none())
        {
            packages.push("pulseaudio-utils");
        }
        if !self.has_alsa_plugin() {
            packages.push("libasound2-plugins");
        }
        packages
    }

    fn has_alsa_plugin(&self) -> bool {
        self.libraries.iter().any(|libraries| {
            let below = std::fs::read_dir(libraries).into_iter().flatten().flatten();
            std::iter::once(libraries.clone())
                .chain(below.map(|entry| entry.path()))
                .any(|folder| folder.join("alsa-lib").join(ALSA_PLUGIN).is_file())
        })
    }

    /// The socket of the user's PipeWire, if it answers. A server that answers
    /// is PipeWire's where PulseAudio is not installed; else, it is asked.
    pub(super) fn pipewire(&self) -> Option<&Path> {
        std::os::unix::net::UnixStream::connect(&self.server).ok()?;
        if self.program("pulseaudio").is_some() {
            let mut info = Command::new(self.program("pactl")?);
            info.env("LC_ALL", "C")
                .arg("-s")
                .arg(format!("unix:{}", self.server.display()))
                .arg("info");
            let said = run(info, ANSWER).ok()?;
            let name = said.lines().find(|line| line.starts_with("Server Name:"))?;
            if !name.contains("PipeWire") {
                return None;
            }
        }
        Some(&self.server)
    }
}

/// Where the sound server of this user listens, as its clients look for it.
fn user_server() -> PathBuf {
    let named = std::env::var("PULSE_SERVER").ok();
    if let Some(socket) = named.as_deref().and_then(|name| name.strip_prefix("unix:")) {
        return socket.into();
    }
    // A daemon started as a service may not have the variable.
    let runtime = std::env::var_os("XDG_RUNTIME_DIR").map_or_else(
        || {
            let user = std::fs::metadata("/proc/self").map_or(0, |process| process.uid());
            PathBuf::from(format!("/run/user/{user}"))
        },
        PathBuf::from,
    );
    runtime.join("pulse/native")
}
