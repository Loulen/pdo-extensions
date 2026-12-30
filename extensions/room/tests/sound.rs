//! The sound of the Rooms, by the API of the page and the variables the
//! sessions receive.
//!
//! The tests of the last part hear real sound, on a real PulseAudio: they take
//! `pulseaudio`, `libasound2-plugins` and `alsa-utils`, and are skipped without
//! them, except in CI. `ROOM_TEST_PIPEWIRE=1` adds the PipeWire of the machine:
//! run it in a container rather than on your desktop.

mod common;

use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixListener;
use std::path::Path;
use std::time::{Duration, Instant};

use common::{bare, ready, ready_on, user, Pdo, REFUSED};
use pdo_ext_room::sound::machine::Machine;
use pdo_ext_room::sound::{Sound, Sounds};
use pdo_extension_kit::axum::http::StatusCode;
use pdo_extension_kit::serde_json::{json, Value};
use pdo_extension_kit::{
    Extension, HostedSessionForgotten, HostedState, ResourceKind, SessionKind, SessionLaunch,
    SessionRef, Verb,
};

/// Asks `what` until it answers something, for ten seconds.
fn until<T>(why: &str, mut what: impl FnMut() -> Option<T>) -> T {
    let limit = Instant::now() + Duration::from_secs(10);
    loop {
        if let Some(found) = what() {
            return found;
        }
        assert!(Instant::now() < limit, "{why}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn id_of(room: &Value) -> String {
    room["id"].as_str().unwrap().to_string()
}

/// Opens a Room; its id, and its sound once it is known.
async fn open(pdo: &Pdo, name: &str) -> (String, Value) {
    let (status, room) = pdo.open(&user("ana"), name, "p1").await;
    assert_eq!(status, StatusCode::CREATED, "{room}");
    let id = id_of(&room);
    let sound = check(pdo, &id).await;
    (id, sound)
}

/// « Check again »: the sound of the Room.
async fn check(pdo: &Pdo, id: &str) -> Value {
    let (status, room) = pdo
        .post(&user("ana"), &format!("/v1/rooms/{id}/sound"))
        .await;
    assert_eq!(status, StatusCode::OK, "{room}");
    room["sound"].clone()
}

fn install(folder: &Path, file: &str) {
    let file = folder.join(file);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, "").unwrap();
}

const PLUGIN: &str = "x86_64-linux-gnu/alsa-lib/libasound_module_pcm_pulse.so";

#[tokio::test]
async fn only_the_session_of_a_room_is_given_a_sound() {
    let pdo = ready();
    let (id, _) = open(&pdo, "One").await;
    let variables = pdo.host.variables(&id);
    let names: Vec<_> = variables.keys().map(String::as_str).collect();
    assert_eq!(
        names,
        [
            "ALSA_CONFIG_PATH",
            "PULSE_SERVER",
            "PULSE_SINK",
            "PULSE_SOURCE"
        ]
    );
    let alsa = Path::new(&variables["ALSA_CONFIG_PATH"]);
    let default = alsa.with_file_name("default.conf");
    assert!(common::text(alsa).contains(default.to_str().unwrap()));
    assert!(common::text(&default).contains("type pulse"));
    // No other user of the machine reaches it.
    let folder = pdo.sound_folder(&id);
    for folder in [&folder, folder.parent().unwrap()] {
        let mode = std::fs::metadata(folder).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o700, "{}", folder.display());
    }

    for other in [
        SessionRef::new("s1", SessionKind::Hosted).hosted_by("canvas", "k"),
        SessionRef::new("s2", SessionKind::Node).in_run("r1"),
        SessionRef::new("s3", SessionKind::SupportAgent),
    ] {
        let given = pdo.room.session_env(&SessionLaunch::new(other));
        assert!(given.is_empty(), "{given:?}");
    }
}

#[tokio::test]
async fn a_machine_without_sound_names_the_packages_it_lacks() {
    let files = tempfile::tempdir().unwrap();
    let pdo = ready_on(Machine {
        programs: vec![files.path().join("bin")],
        libraries: vec![files.path().join("lib")],
        ..bare()
    });
    let (id, sound) = open(&pdo, "One").await;
    assert_eq!(
        sound,
        json!({
            "state": "missing",
            "packages": ["pulseaudio", "libasound2-plugins"],
            "command": "sudo apt install pulseaudio libasound2-plugins",
        })
    );
    // Installed under a live Room, one is no longer asked for.
    install(&files.path().join("lib"), PLUGIN);
    let sound = check(&pdo, &id).await;
    assert_eq!(sound["packages"], json!(["pulseaudio"]));
    // There, but not working: why is said.
    for program in ["pulseaudio", "pactl", "pacat", "parec"] {
        install(&files.path().join("bin"), program);
    }
    let sound = check(&pdo, &id).await;
    assert_eq!(sound["state"], "failed", "{sound}");
    assert!(sound["reason"].as_str().unwrap().ends_with('.'), "{sound}");
}

#[tokio::test]
async fn a_pc_with_pipewire_is_not_asked_for_pulseaudio() {
    let files = tempfile::tempdir().unwrap();
    let server = files.path().join("native");
    let _pipewire = UnixListener::bind(&server).unwrap();
    let pdo = ready_on(Machine {
        server: server.clone(),
        ..bare()
    });
    let (id, sound) = open(&pdo, "One").await;
    assert_eq!(
        sound["packages"],
        json!(["pulseaudio-utils", "libasound2-plugins"])
    );
    let address = &pdo.host.variables(&id)["PULSE_SERVER"];
    assert_eq!(*address, format!("unix:{}", server.display()));
}

#[tokio::test]
async fn off_linux_a_room_has_no_sound() {
    let pdo = ready_on(Machine {
        linux: false,
        ..bare()
    });
    let (id, sound) = open(&pdo, "One").await;
    assert_eq!(sound, json!({ "state": "unsupported" }));
    assert!(pdo.host.variables(&id).is_empty());
}

#[tokio::test]
async fn a_room_launched_without_a_sound_says_so_until_it_is_relaunched() {
    let pdo = ready();
    pdo.host.without_the_extension();
    let (id, sound) = open(&pdo, "One").await;
    assert_eq!(sound, json!({ "state": "not_given" }));
    let pdo = pdo.restart(bare());
    assert_eq!(check(&pdo, &id).await["state"], "not_given");
    pdo.host.set_state("One", HostedState::Ended);
    let relaunch = format!("/v1/rooms/{id}/relaunch");
    pdo.post(&user("ana"), &relaunch).await;
    assert_eq!(check(&pdo, &id).await["state"], "missing");
}

#[tokio::test]
async fn the_sound_of_a_room_ends_with_its_session() {
    let pdo = ready();
    for forgotten in [false, true] {
        let name = format!("Forgotten: {forgotten}");
        let (id, _) = open(&pdo, &name).await;
        let folder = pdo.sound_folder(&id);
        assert!(folder.is_dir());
        let mut event = pdo.host.set_state(&name, HostedState::Ended);
        if forgotten {
            let session = pdo.host.hosted_session_of(&name);
            event = HostedSessionForgotten::new(session).to_event();
        }
        pdo.room.on_event(&event);
        until("its folder is removed", || (!folder.exists()).then_some(()));
        assert_eq!(check(&pdo, &id).await, Value::Null);
    }
}

#[tokio::test]
async fn an_end_told_late_leaves_the_sound_of_the_session_launched_again() {
    let pdo = ready();
    let (id, _) = open(&pdo, "One").await;
    let mut late = pdo.host.set_state("One", HostedState::Ended);
    late["session"]["updated_at"] = json!("2026-01-01T00:00:00.000Z");
    pdo.post(&user("ana"), &format!("/v1/rooms/{id}/relaunch"))
        .await;
    pdo.room.on_event(&late);
    std::thread::sleep(Duration::from_millis(300));
    assert!(pdo.sound_folder(&id).is_dir());
    assert_eq!(check(&pdo, &id).await["state"], "missing");
}

#[tokio::test]
async fn who_may_not_read_a_room_does_not_check_its_sound() {
    let pdo = ready();
    let (id, _) = open(&pdo, "One").await;
    let bob = user("bob");
    pdo.host
        .forbid(&bob, ResourceKind::Session, Verb::Read, None);
    let (status, error) = pdo.post(&bob, &format!("/v1/rooms/{id}/sound")).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert!(!error.to_string().contains(REFUSED));
}

/// The core does not answer an extension that starts.
#[cfg(target_os = "linux")]
#[test]
fn a_session_keeps_its_sound_while_it_runs_whatever_the_core_says() {
    let folder = tempfile::tempdir().unwrap();
    let sounds = || Sounds::new(bare(), folder.path().into(), |_| {});
    let id = format!("pdo-hosted-running-{}", std::process::id());
    let gone = format!("{id}-gone");
    let first = sounds();
    first.give(&id);
    first.give(&gone);
    let mut session = std::process::Command::new("sleep")
        .arg("30")
        .env("PDO_SESSION_ID", &id)
        .spawn()
        .unwrap();
    // Empty for an instant after the launch.
    let environment = format!("/proc/{}/environ", session.id());
    until("its environment is there", || {
        std::fs::read(&environment).ok().filter(|e| !e.is_empty())
    });
    let second = sounds();
    second.restore();
    until("the other's is removed", || {
        (!folder.path().join(&gone).exists()).then_some(())
    });
    let kept = second.state(&id);
    session.kill().unwrap();
    session.wait().unwrap();
    assert_ne!(kept, Sound::NotGiven);
    assert!(folder.path().join(&id).is_dir());
}

/// What is heard, on real sound servers.
#[cfg(target_os = "linux")]
mod heard {
    use super::*;

    use std::collections::BTreeMap;
    use std::io::Read;
    use std::path::PathBuf;
    use std::process::{Child, Command, Stdio};
    use std::sync::Arc;

    const RATE: usize = 48_000;
    /// What Claude says, and what a person says.
    const CLAUDE: f64 = 440.0;
    const PERSON: f64 = 880.0;

    /// This machine without its user's sound server; `None`, said, when it
    /// lacks a package. CI has them all.
    fn quiet_machine() -> Option<Machine> {
        let machine = Machine {
            server: "/nowhere/pulse/native".into(),
            ..Machine::here()
        };
        let has = |name: &str| machine.programs.iter().any(|p| p.join(name).is_file());
        let folder = tempfile::tempdir().unwrap();
        let sounds = Sounds::new(machine.clone(), folder.path().into(), |_| {});
        sounds.give("probe");
        sounds.look("probe");
        let sound = sounds.state("probe");
        sounds.remove("probe", None);
        if matches!(sound, Sound::Missing { .. }) || !has("aplay") {
            assert!(std::env::var_os("CI").is_none(), "{sound:?}");
            eprintln!("SKIPPED: it takes pulseaudio, libasound2-plugins and alsa-utils");
            return None;
        }
        assert_eq!(sound, Sound::Ready);
        Some(machine)
    }

    fn samples(frequency: f64, seconds: usize) -> Vec<u8> {
        let wave = |i| (i as f64 * frequency * std::f64::consts::TAU / RATE as f64).sin();
        (0..seconds * RATE)
            .flat_map(|i| ((wave(i) * 10_000.0) as i16).to_le_bytes())
            .collect()
    }

    /// How loud `frequency` is in `sound`.
    fn level(sound: &[u8], frequency: f64) -> f64 {
        let (mut re, mut im) = (0.0, 0.0);
        let count = sound.len() / 2;
        for (i, sample) in sound.as_chunks().0.iter().enumerate() {
            let value = f64::from(i16::from_le_bytes(*sample));
            let angle = i as f64 * frequency * std::f64::consts::TAU / RATE as f64;
            re += value * angle.cos();
            im += value * angle.sin();
        }
        2.0 * re.hypot(im) / count as f64
    }

    /// Ends with the test.
    struct Running(Child);
    impl Drop for Running {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    fn play(mut command: Command, file: &Path) -> Running {
        let file = std::fs::File::open(file).unwrap();
        Running(command.stdin(file).spawn().unwrap())
    }

    /// Half a second of what `command` records, once it has settled.
    fn record(mut command: Command) -> std::thread::JoinHandle<Vec<u8>> {
        let mut recorder = Running(command.stdout(Stdio::piped()).spawn().unwrap());
        std::thread::spawn(move || {
            let mut sound = vec![0; RATE * 2];
            let mut output = recorder.0.stdout.take().unwrap();
            output.read_exact(&mut sound).unwrap();
            sound.split_off(RATE)
        })
    }

    /// Claude Code in a session given `variables`: it plays and records on
    /// ALSA's default device.
    fn claude(program: &str, variables: &BTreeMap<String, String>) -> Command {
        let mut command = Command::new(program);
        command
            .envs(variables)
            .args(["-q", "-t", "raw", "-f", "S16_LE", "-c", "1", "-r", "48000"]);
        command
    }

    /// Two Rooms on `machine`: each hears what it should, and nothing else.
    fn two_rooms_are_apart(machine: &Machine) {
        let files = tempfile::tempdir().unwrap();
        let file = |name: &str, frequency| {
            let file = files.path().join(name);
            std::fs::write(&file, samples(frequency, 8)).unwrap();
            file
        };
        let (said, asked) = (file("claude", CLAUDE), file("person", PERSON));
        let sounds = Sounds::new(machine.clone(), files.path().join("sound"), |_| {});
        let ids = ["a", "b"].map(|r| format!("pdo-hosted-{}-{r}", std::process::id()));
        let [a, b] = ids.clone().map(|id| {
            let variables = sounds.give(&id);
            sounds.look(&id);
            assert_eq!(sounds.state(&id), Sound::Ready);
            variables
        });
        let _claude = play(claude("aplay", &a), &said);
        let _person = play(sounds.microphone(&ids[0]).unwrap(), &asked);
        std::thread::sleep(Duration::from_millis(500));
        let heard = [
            record(sounds.speaker(&ids[0]).unwrap()),
            record(claude("arecord", &a)),
            record(sounds.speaker(&ids[1]).unwrap()),
            record(claude("arecord", &b)),
        ]
        .map(|recorder| recorder.join().unwrap())
        .map(|sound| (level(&sound, CLAUDE), level(&sound, PERSON)));
        eprintln!("{heard:?}");
        let [speaker_a, claude_a, speaker_b, claude_b] = heard;
        for id in &ids {
            sounds.remove(id, None);
        }

        const LOUD: f64 = 5_000.0;
        const SILENT: f64 = 200.0;
        assert!(speaker_a.0 > LOUD, "Claude is heard in its Room");
        assert!(speaker_a.1 < SILENT, "a person is not in Claude's voice");
        assert!(claude_a.1 > LOUD, "Claude hears who speaks to it");
        assert!(claude_a.0 < SILENT, "Claude does not hear itself");
        for (claude, person) in [speaker_b, claude_b] {
            assert!(claude < SILENT && person < SILENT, "the other Room");
        }
    }

    /// ALSA reads the files of the machine after the one it is given, and one of
    /// them may set a default device: `pipewire-alsa` does, on a PC. Claude then
    /// heard that device, not its Room.
    #[test]
    fn the_default_device_of_a_session_is_its_room_whatever_the_machine_sets() {
        let Some(machine) = quiet_machine() else {
            return;
        };
        let home = tempfile::tempdir().unwrap();
        let own = "pcm.!default { type null hint { show on description \"Mine\" } }\n";
        std::fs::write(home.path().join(".asoundrc"), own).unwrap();
        let sounds = Sounds::new(machine, home.path().join("sound"), |_| {});
        let id = format!("pdo-hosted-{}-default", std::process::id());
        let mut devices = Command::new("aplay");
        devices.arg("-L").env("HOME", home.path());
        let of_the_machine = devices.env_remove("ALSA_CONFIG_PATH").output().unwrap();
        let of_the_room = devices.envs(sounds.give(&id)).output().unwrap();
        sounds.remove(&id, None);
        let default = |listed: std::process::Output| {
            let listed = String::from_utf8(listed.stdout).unwrap();
            let mut lines = listed.lines().skip_while(|line| *line != "default");
            lines.nth(1).map(|line| line.trim().to_string())
        };
        assert_ne!(default(of_the_machine), None, "the machine sets one");
        assert_eq!(default(of_the_room).as_deref(), Some("Room"));
    }

    /// The sound server of a person, and what `pactl` says of it.
    struct Desktop {
        _server: Option<Running>,
        machine: Machine,
        address: String,
    }

    impl Desktop {
        /// PulseAudio, with a sound card. As PipeWire, only its name differs.
        fn of(machine: Machine, folder: &Path, pipewire: bool) -> Self {
            let socket = folder.join("native");
            let server = Command::new("pulseaudio")
                .args(["-n", "--daemonize=no", "--use-pid-file=no"])
                .args(["--exit-idle-time=-1", "--disable-shm=yes"])
                .args(["--realtime=no", "--high-priority=no"])
                .args(["--log-target=stderr", "--log-level=error"])
                .args(["-L", "module-null-sink sink_name=laptop"])
                .arg("-L")
                .arg(format!(
                    "module-native-protocol-unix socket={} auth-anonymous=1",
                    socket.display()
                ))
                // As the private ones, without the session bus of the machine:
                // a single PulseAudio may have its name there, the next ones end.
                .env_clear()
                .env("PATH", "/usr/bin:/bin")
                .envs(["HOME", "PULSE_RUNTIME_PATH", "PULSE_STATE_PATH"].map(|n| (n, folder)))
                .spawn()
                .unwrap();
            let mut programs = machine.programs.clone();
            if pipewire {
                let real = programs.iter().map(|p| p.join("pactl"));
                let real = real.into_iter().find(|p| p.is_file()).unwrap();
                let bin = folder.join("bin");
                std::fs::create_dir(&bin).unwrap();
                let named = "s/^Server Name:.*/Server Name: PulseAudio (on PipeWire 1.0.5)/";
                let script = format!(
                    "#!/bin/sh\nsaid=$({} \"$@\") || exit $?\necho \"$said\" | sed '{named}'\n",
                    real.display()
                );
                std::fs::write(bin.join("pactl"), script).unwrap();
                let run = std::fs::Permissions::from_mode(0o755);
                std::fs::set_permissions(bin.join("pactl"), run).unwrap();
                programs.insert(0, bin);
            }
            let desktop = Self {
                _server: Some(Running(server)),
                address: format!("unix:{}", socket.display()),
                machine: Machine {
                    programs,
                    server: socket,
                    ..machine
                },
            };
            until("the desktop has sound", || {
                desktop.ask(&["info"]).contains("laptop").then_some(())
            });
            desktop
        }

        /// The PipeWire of this machine, when it is asked for.
        fn here() -> Option<Self> {
            std::env::var_os("ROOM_TEST_PIPEWIRE")?;
            let machine = Machine::here();
            Some(Self {
                _server: None,
                address: format!("unix:{}", machine.server.display()),
                machine,
            })
        }

        fn ask(&self, request: &[&str]) -> String {
            let mut pactl = Command::new("pactl");
            pactl.env("LC_ALL", "C").args(["-s", &self.address]);
            let answer = pactl.args(request).output().unwrap();
            String::from_utf8_lossy(&answer.stdout).into_owned()
        }

        fn defaults(&self) -> Vec<String> {
            let info = self.ask(&["info"]);
            let defaults = info
                .lines()
                .filter(|l| l.starts_with("Default S") && !l.contains("Sample"));
            defaults.map(str::to_string).collect()
        }

        /// The devices of the session `id`.
        fn devices(&self, id: &str) -> usize {
            let sinks = self.ask(&["list", "short", "sinks"]);
            sinks.lines().filter(|line| line.contains(id)).count()
        }
    }

    /// The private servers of the session `id`.
    fn servers(id: &str) -> Vec<PathBuf> {
        let folders = std::fs::read_dir("/proc").unwrap().flatten();
        let ours = |folder: &PathBuf| {
            let line = std::fs::read(folder.join("cmdline")).unwrap_or_default();
            let line = String::from_utf8_lossy(&line).into_owned();
            line.starts_with('/') && line.contains("pulseaudio") && line.contains(id)
        };
        folders.map(|entry| entry.path()).filter(ours).collect()
    }

    #[test]
    fn two_rooms_do_not_hear_each_other_without_a_sound_card() {
        if let Some(machine) = quiet_machine() {
            two_rooms_are_apart(&machine);
        }
    }

    #[test]
    fn on_pipewire_two_rooms_are_apart_and_the_defaults_of_the_person_stay() {
        let folder = tempfile::tempdir().unwrap();
        let made = quiet_machine().map(|m| Desktop::of(m, folder.path(), true));
        for desktop in made.into_iter().chain(Desktop::here()) {
            let before = desktop.defaults();
            assert_eq!(before.len(), 2, "{before:?}");
            let sounds = Sounds::new(desktop.machine.clone(), folder.path().join("s"), |_| {});
            let id = format!("pdo-hosted-{}-defaults", std::process::id());
            sounds.give(&id);
            sounds.look(&id);
            assert_eq!(sounds.state(&id), Sound::Ready);
            assert_eq!(desktop.devices(&id), 2);
            assert!(servers(&id).is_empty(), "no server of its own");
            // PipeWire chooses its defaults a moment later.
            std::thread::sleep(Duration::from_millis(500));
            if before[0].ends_with("auto_null") {
                // No device but PipeWire's stand-in: never Claude's ears.
                assert!(desktop.defaults()[0].ends_with("-speaker"));
            } else {
                assert_eq!(desktop.defaults(), before);
            }
            two_rooms_are_apart(&desktop.machine);
            sounds.remove(&id, None);
            assert_eq!(desktop.devices("pdo-hosted"), 0);
            assert_eq!(desktop.defaults(), before);
        }
    }

    /// It would stop when idle, and take the devices with it.
    #[test]
    fn the_pulseaudio_of_the_user_is_left_alone() {
        let Some(machine) = quiet_machine() else {
            return;
        };
        let folder = tempfile::tempdir().unwrap();
        let desktop = Desktop::of(machine, folder.path(), false);
        let sounds: Arc<_> = Sounds::new(desktop.machine.clone(), folder.path().join("s"), |_| {});
        let id = format!("pdo-hosted-{}-own", std::process::id());
        let variables = sounds.give(&id);
        assert_ne!(variables["PULSE_SERVER"], desktop.address);
        sounds.look(&id);
        assert_eq!(sounds.state(&id), Sound::Ready);
        assert_eq!(desktop.devices(&id), 0);
        sounds.remove(&id, None);
        assert!(servers(&id).is_empty());
    }

    /// The sound of a Room on `machine`; `devices` counts what it has there.
    async fn it_comes_back_and_goes(machine: &Machine, devices: impl Fn(&str) -> usize) {
        let pdo = ready_on(machine.clone());
        let (kept, sound) = open(&pdo, "Kept").await;
        assert_eq!(sound, json!({ "state": "ready" }));
        let (ended, _) = open(&pdo, "Ended meanwhile").await;
        let had = devices(&kept);
        assert!(had > 0 && devices(&ended) == had);
        let before = servers(&kept);

        // PDO stops; meanwhile a Room ends, and nobody is told.
        pdo.host.set_state("Ended meanwhile", HostedState::Ended);
        let pdo = pdo.restart(machine.clone());
        until("the sound of the Room that ended is removed", || {
            (devices(&ended) == 0 && !pdo.sound_folder(&ended).exists()).then_some(())
        });
        assert_eq!(check(&pdo, &kept).await["state"], "ready");
        assert_eq!(devices(&kept), had);
        assert_eq!(servers(&kept), before, "it did not stop");

        // It stopped with the machine's sound: it is back at the same address.
        let address = pdo.host.variables(&kept)["PULSE_SERVER"].clone();
        for server in &before {
            let pid = server.file_name().unwrap();
            Command::new("kill").arg("-9").arg(pid).status().unwrap();
        }
        until("it is stopped", || servers(&kept).is_empty().then_some(()));
        let pdo = pdo.restart(machine.clone());
        assert_eq!(check(&pdo, &kept).await["state"], "ready");
        assert_eq!(devices(&kept), had);
        let mut pactl = Command::new("pactl");
        pactl.args(["-s", &address, "list", "short", "sinks"]);
        let sinks = pactl.output().unwrap().stdout;
        assert!(String::from_utf8_lossy(&sinks).contains(&pdo.host.variables(&kept)["PULSE_SINK"]));

        // Its session ends: nothing is left.
        let event = pdo.host.set_state("Kept", HostedState::Ended);
        pdo.room.on_event(&event);
        until("nothing is left", || {
            (devices(&kept) == 0 && !pdo.sound_folder(&kept).exists()).then_some(())
        });
    }

    #[tokio::test]
    async fn a_private_server_comes_back_when_pdo_restarts_and_ends_with_the_room() {
        if let Some(machine) = quiet_machine() {
            it_comes_back_and_goes(&machine, |id| servers(id).len()).await;
        }
    }

    #[tokio::test]
    async fn the_devices_on_pipewire_come_back_when_pdo_restarts_and_end_with_the_room() {
        let folder = tempfile::tempdir().unwrap();
        let made = quiet_machine().map(|m| Desktop::of(m, folder.path(), true));
        for desktop in made.into_iter().chain(Desktop::here()) {
            it_comes_back_and_goes(&desktop.machine, |id| desktop.devices(id)).await;
        }
    }
}
