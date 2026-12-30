//! The two virtual devices of a Room, on the sound server its session was
//! given: PipeWire's, or a private PulseAudio.

use std::collections::BTreeMap;
use std::io::Read;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use super::machine::Machine;
use crate::processes;

/// How long a server may take to answer a request, and a private one to start
/// or to stop.
const ANSWER: Duration = Duration::from_secs(5);
const LOOK: Duration = Duration::from_millis(20);

/// The longest path of a Unix socket.
const SOCKET_MAX: usize = 107;

pub(super) struct Server {
    folder: PathBuf,
    /// `unix:<socket>`, as PulseAudio's clients read it.
    address: String,
    session: String,
}

/// The devices are null sinks: what is played there is heard on their monitor.
#[derive(Clone, Copy)]
enum Device {
    Speaker,
    Microphone,
}

const DEVICES: [Device; 2] = [Device::Speaker, Device::Microphone];

impl Server {
    /// The server of the session `session`, being launched.
    pub fn choose(machine: &Machine, folder: PathBuf, session: &str) -> Self {
        let address = match machine.pipewire() {
            Some(socket) => address_of(socket),
            None => address_of(&private_socket(&folder)),
        };
        Self {
            folder,
            address,
            session: session.into(),
        }
    }

    /// The server `session` was given, by what its `folder` says.
    pub fn given(folder: PathBuf, session: &str) -> Option<Self> {
        let address = std::fs::read_to_string(folder.join("server")).ok()?;
        Some(Self {
            folder,
            address,
            session: session.into(),
        })
    }

    pub fn folder(&self) -> &PathBuf {
        &self.folder
    }

    pub fn is_private(&self) -> bool {
        self.address == address_of(&private_socket(&self.folder))
    }

    /// Writes what the session and the next start of the extension read.
    pub fn write(&self) -> std::io::Result<()> {
        std::fs::write(self.folder.join("server"), &self.address)?;
        let default = self.folder.join("default.conf");
        std::fs::write(
            &default,
            "pcm.!default { type pulse hint { show on description \"Room\" } }\n\
             ctl.!default { type pulse }\n",
        )?;
        // The first hook of ALSA's own file reads the files of the machine, once
        // this one is read: a default device set there (`pipewire-alsa` does)
        // would win. Ours is read by a second hook, after them.
        std::fs::write(
            self.folder.join("asound.conf"),
            format!(
                "</usr/share/alsa/alsa.conf>\n\
                 @hooks.1 {{ func load files [ \"{}\" ] }}\n",
                default.display()
            ),
        )
    }

    /// What leads the session to its devices, and to no other: without them,
    /// Claude would play into its own microphone, or hear the person's.
    pub fn variables(&self) -> BTreeMap<String, String> {
        let alsa = self.folder.join("asound.conf").display().to_string();
        BTreeMap::from([
            ("PULSE_SERVER".into(), self.address.clone()),
            ("PULSE_SINK".into(), self.name(Device::Speaker)),
            ("PULSE_SOURCE".into(), self.monitor(Device::Microphone)),
            ("ALSA_CONFIG_PATH".into(), alsa),
        ])
    }

    /// Sets up what is not there yet: the private server, the devices.
    pub fn set_up(&self, machine: &Machine) -> Result<(), String> {
        let mut found = self.sinks(machine);
        if self.is_private() && found.is_err() {
            self.start(machine)?;
            found = self.sinks(machine);
        }
        let found = found?;
        for device in DEVICES {
            let name = self.name(device);
            if !found.contains(&name) {
                self.ask(machine, |pactl| {
                    pactl
                        .args(["load-module", "module-null-sink"])
                        .arg(format!("sink_name={name}"))
                        .arg("rate=48000")
                        .arg(format!(
                            "sink_properties='device.description=\"{}\" priority.session={}'",
                            device.description(),
                            device.priority()
                        ))
                })?;
            }
        }
        Ok(())
    }

    /// Removes the devices, with the server when it is private.
    pub fn take_down(&self, machine: &Machine) -> Result<(), String> {
        if self.is_private() {
            return self.stop();
        }
        // No server, or no way to have talked to it: no device.
        let gone = std::os::unix::net::UnixStream::connect(&self.address["unix:".len()..]).is_err();
        if gone || machine.program("pactl").is_none() {
            return Ok(());
        }
        let modules = self.ask(machine, |pactl| pactl.args(["list", "short", "modules"]))?;
        for module in modules.lines() {
            let ours = |device| {
                let name = format!("sink_name={}", self.name(device));
                module.split_whitespace().any(|word| word == name)
            };
            if let (true, Some(id)) = (DEVICES.into_iter().any(ours), module.split('\t').next()) {
                self.ask(machine, |pactl| pactl.args(["unload-module", id]))?;
            }
        }
        Ok(())
    }

    /// Starts the private server, and waits until it answers.
    fn start(&self, machine: &Machine) -> Result<(), String> {
        let socket = private_socket(&self.folder);
        let path = socket.display().to_string();
        if path.len() > SOCKET_MAX || path.contains(|c: char| c.is_whitespace() || c == '\'') {
            return Err(format!(
                "The path {path} is too long for a sound server, or has a space."
            ));
        }
        let program = machine
            .program("pulseaudio")
            .ok_or("PulseAudio is not installed.")?;
        // One that no longer answers.
        self.stop()?;
        let _ = std::fs::remove_file(&socket);
        let failed = |e: std::io::Error| format!("PulseAudio did not start: {e}.");
        let log = self.folder.join("pulseaudio.log");
        let mut command = Command::new(program);
        command
            // On its own: neither the secrets of the extension nor the
            // person's settings, and it stays when the extension stops.
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .env("HOME", &self.folder)
            .env("PULSE_RUNTIME_PATH", &self.folder)
            .env("PULSE_STATE_PATH", &self.folder)
            .current_dir(&self.folder)
            .process_group(0)
            .args(["-n", "--daemonize=no", "--use-pid-file=no"])
            .args(["--exit-idle-time=-1", "--disable-shm=yes"])
            .args(["--realtime=no", "--high-priority=no"])
            .args(["--log-target=stderr", "--log-level=error"])
            .args(["-L", &self.listening()])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(std::fs::File::create(&log).map_err(failed)?);
        let mut server = command.spawn().map_err(failed)?;
        let limit = Instant::now() + ANSWER;
        let started = loop {
            if self.sinks(machine).is_ok() {
                break Ok(());
            }
            if server.try_wait().map_err(failed)?.is_some() || Instant::now() > limit {
                let log = std::fs::read_to_string(&log).unwrap_or_default();
                let why = log.lines().last().unwrap_or("it does not answer");
                break Err(format!("PulseAudio did not start: {why}."));
            }
            std::thread::sleep(LOOK);
        };
        // Its end is read, whenever it comes: no zombie.
        std::thread::spawn(move || server.wait());
        if started.is_err() {
            self.stop()?;
        }
        started
    }

    /// Stops the private server, which another run of the extension may have
    /// started.
    fn stop(&self) -> Result<(), String> {
        let listening = self.listening();
        let running = || processes::with_argument(&listening);
        for signal in [libc::SIGTERM, libc::SIGKILL] {
            for process in running() {
                processes::signal(process, signal);
            }
            let limit = Instant::now() + ANSWER / 2;
            while Instant::now() < limit {
                if running().is_empty() {
                    return Ok(());
                }
                std::thread::sleep(LOOK);
            }
        }
        Err("its PulseAudio does not stop".into())
    }

    /// The argument that makes a private server listen; it names it, too.
    fn listening(&self) -> String {
        format!(
            "module-native-protocol-unix socket={} auth-anonymous=1",
            private_socket(&self.folder).display()
        )
    }

    /// The names of the sinks of the server.
    fn sinks(&self, machine: &Machine) -> Result<Vec<String>, String> {
        let sinks = self.ask(machine, |pactl| pactl.args(["list", "short", "sinks"]))?;
        let name = |line: &str| line.split('\t').nth(1).map(str::to_string);
        Ok(sinks.lines().filter_map(name).collect())
    }

    /// Whether the session records its microphone. Others may: a mixer shows
    /// the level of every device.
    pub fn is_recorded(&self, machine: &Machine) -> Result<bool, String> {
        let microphone = self.monitor(Device::Microphone);
        let sources = self.ask(machine, |pactl| pactl.args(["list", "short", "sources"]))?;
        let columns = |line: &str| {
            let mut columns = line.split('\t').map(str::to_string);
            Some((columns.next()?, columns.next()?))
        };
        let Some((microphone, _)) = sources
            .lines()
            .filter_map(columns)
            .find(|(_, name)| *name == microphone)
        else {
            return Err("The microphone is not there.".into());
        };
        let outputs = self.ask(machine, |pactl| pactl.args(["list", "source-outputs"]))?;
        let mut outputs = outputs.split("Source Output #").skip(1);
        Ok(outputs.any(|output| {
            let field = |name| output.lines().find_map(|l| l.trim().strip_prefix(name));
            let process = field("application.process.id = ");
            let process = process.and_then(|id| id.trim_matches('"').parse().ok());
            field("Source: ") == Some(&microphone)
                // One that does not say who it is may be Claude.
                && process.is_none_or(|id| processes::is_of_session(id, &self.session))
        }))
    }

    fn ask(
        &self,
        machine: &Machine,
        request: impl FnOnce(&mut Command) -> &mut Command,
    ) -> Result<String, String> {
        let mut pactl = self.client(machine, "pactl").ok_or("pactl is missing.")?;
        request(&mut pactl);
        run(pactl, ANSWER).map_err(|e| format!("The sound server does not answer: {e}."))
    }

    fn client(&self, machine: &Machine, name: &str) -> Option<Command> {
        let mut client = Command::new(machine.program(name)?);
        client.env("LC_ALL", "C").args(["-s", &self.address]);
        Some(client)
    }

    pub fn microphone(&self, machine: &Machine) -> Option<Command> {
        let mut writer = self.client(machine, "pacat")?;
        writer.args(["--playback", "-d", &self.name(Device::Microphone)]);
        raw(&mut writer);
        Some(writer)
    }

    pub fn speaker(&self, machine: &Machine) -> Option<Command> {
        let mut reader = self.client(machine, "parec")?;
        reader.args(["-d", &self.monitor(Device::Speaker)]);
        raw(&mut reader);
        Some(reader)
    }

    fn name(&self, device: Device) -> String {
        let suffix = match device {
            Device::Speaker => "speaker",
            Device::Microphone => "mic",
        };
        format!("{}-{suffix}", self.session)
    }

    /// The source that gives what is played on `device`.
    fn monitor(&self, device: Device) -> String {
        format!("{}.monitor", self.name(device))
    }
}

impl Device {
    /// As the sound settings of the machine show it.
    fn description(self) -> &'static str {
        match self {
            Device::Speaker => "Room speaker",
            Device::Microphone => "Room microphone",
        }
    }

    /// How PipeWire ranks it among the devices to use by default: under any
    /// real one, which has hundreds. A machine that has none takes the speaker:
    /// what it plays must not reach Claude.
    fn priority(self) -> u8 {
        match self {
            Device::Speaker => 1,
            Device::Microphone => 0,
        }
    }
}

/// Raw sound as Room carries it, 20 ms at a time.
fn raw(client: &mut Command) {
    client.args(["--raw", "--format=s16le", "--channels=1", "--rate=48000"]);
    client.arg("--latency-msec=20");
}

fn private_socket(folder: &Path) -> PathBuf {
    folder.join("pulse")
}

fn address_of(socket: &Path) -> String {
    format!("unix:{}", socket.display())
}

/// What `command` writes, within `limit`; else why it failed.
pub(super) fn run(mut command: Command, limit: Duration) -> Result<String, String> {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    // Read meanwhile: a full pipe would hold it.
    fn read(stream: Option<impl Read + Send + 'static>) -> impl FnOnce() -> String {
        let reader = std::thread::spawn(move || {
            let mut text = Vec::new();
            if let Some(mut stream) = stream {
                let _ = stream.read_to_end(&mut text);
            }
            String::from_utf8_lossy(&text).into_owned()
        });
        move || reader.join().unwrap_or_default()
    }
    let (output, errors) = (read(child.stdout.take()), read(child.stderr.take()));
    let limit = Instant::now() + limit;
    let status = loop {
        match child.try_wait().map_err(|e| e.to_string())? {
            Some(status) => break status,
            None if Instant::now() > limit => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("no answer in time".into());
            }
            None => std::thread::sleep(Duration::from_millis(2)),
        }
    };
    if status.success() {
        Ok(output())
    } else {
        Err(errors().trim().trim_end_matches('.').to_string())
    }
}
