//! The Appel of a Room, by its WebSocket and the API of the page. The sound
//! server is a fake one: `pacat` writes what Claude hears in a file, `parec`
//! reads what it says in a pipe, `pactl` says whether it records.

#![cfg(target_os = "linux")]

mod common;

use std::io::Write;
use std::net::SocketAddr;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixListener;
use std::path::Path;
use std::time::Duration;

use common::{action, bare, ready, ready_on, socket, user, Pdo, Socket, REFUSED};
use futures_util::{SinkExt, StreamExt};
use pdo_ext_room::sound::machine::Machine;
use pdo_extension_kit::axum::http::StatusCode;
use pdo_extension_kit::serde_json::{self, json, Value};
use pdo_extension_kit::{Extension, HostedState, ResourceKind, Verb};
use tokio_tungstenite::tungstenite::Message;

const FRAME_BYTES: usize = 1920;

/// Where the page is open; the Public URL of the fake core is another address.
const LOCALHOST: &str = "http://localhost:5272";

fn frame(value: i16) -> Vec<u8> {
    value.to_le_bytes().repeat(FRAME_BYTES / 2)
}

/// A machine whose sound programs are scripts.
struct FakeSound {
    folder: tempfile::TempDir,
    _server: UnixListener,
}

impl FakeSound {
    fn new() -> Self {
        let folder = tempfile::tempdir().unwrap();
        let at = folder.path().display();
        for (name, script) in [
            (
                "pactl",
                format!(
                    r#"cd {at}; shift 2
case "$1 $3" in
"list sinks") cat sinks ;;
"list sources") sed "s/$/.monitor/" sinks ;;
"list ") for by in $(cat records); do
  sed -n "s/^\([0-9]*\)\t.*-mic$/Source Output #7\n\tSource: \1\n\t\tapplication.process.id = \"$by\"/p" sinks
done ;;
"load-module "*) printf "%s\t%s\n" $(($(wc -l < sinks) + 40)) "${{3#sink_name=}}" >> sinks ;;
esac; exit 0"#
                ),
            ),
            ("pacat", format!("exec tee -a {at}/heard > /dev/null")),
            ("parec", format!("exec cat {at}/said")),
        ] {
            let file = folder.path().join("bin").join(name);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(&file, format!("#!/bin/sh\n{script}\n")).unwrap();
            std::fs::set_permissions(&file, PermissionsExt::from_mode(0o755)).unwrap();
        }
        let plugin = folder.path().join("lib/alsa-lib");
        std::fs::create_dir_all(&plugin).unwrap();
        std::fs::write(plugin.join("libasound_module_pcm_pulse.so"), "").unwrap();
        for file in ["sinks", "heard", "records"] {
            std::fs::write(folder.path().join(file), "").unwrap();
        }
        let mut pipe = std::process::Command::new("mkfifo");
        assert!(pipe
            .arg(folder.path().join("said"))
            .status()
            .unwrap()
            .success());
        let server = UnixListener::bind(folder.path().join("native")).unwrap();
        Self {
            folder,
            _server: server,
        }
    }

    fn machine(&self) -> Machine {
        Machine {
            programs: vec![self.folder.path().join("bin")],
            libraries: vec![self.folder.path().join("lib")],
            server: self.folder.path().join("native"),
            ..bare()
        }
    }

    /// Whether a program carries the sound of the Room: it runs on `file`.
    fn carries(&self, file: &str) -> bool {
        let file = self.folder.path().join(file).display().to_string();
        let processes = std::fs::read_dir("/proc").unwrap().flatten();
        let mut lines = processes.filter_map(|p| std::fs::read(p.path().join("cmdline")).ok());
        lines.any(|line| line.split(|b| *b == 0).any(|a| a == file.as_bytes()))
    }

    fn claude_heard(&self) -> Vec<u8> {
        std::fs::read(self.folder.path().join("heard")).unwrap()
    }

    /// Claude says `value`, for as long as somebody listens to its speaker.
    fn claude_says(&self, value: i16) {
        let pipe = self.folder.path().join("said");
        std::thread::spawn(move || {
            let mut pipe = std::fs::OpenOptions::new().write(true).open(pipe).unwrap();
            while pipe.write_all(&frame(value)).is_ok() {
                std::thread::sleep(Duration::from_millis(20));
            }
        });
    }
}

/// A PDO with the live Room « One » and its sound, served.
struct Scene {
    sound: FakeSound,
    pdo: Pdo,
    address: SocketAddr,
    room: String,
}

async fn scene() -> Scene {
    let sound = FakeSound::new();
    let pdo = ready_on(sound.machine());
    pdo.host.name(&user("ana"), "Ana Petit");
    let (_, room) = pdo.open(&user("ana"), "One", "p1").await;
    let room = room["id"].as_str().unwrap().to_string();
    let (_, checked) = pdo
        .post(&user("ana"), &format!("/v1/rooms/{room}/sound"))
        .await;
    assert_eq!(checked["sound"]["state"], "ready", "{checked}");
    let address = pdo.serve().await;
    Scene {
        sound,
        pdo,
        address,
        room,
    }
}

impl Scene {
    /// These processes record the microphone of the Room.
    fn recorded_by(&self, processes: &[u32]) {
        let list: Vec<_> = processes.iter().map(u32::to_string).collect();
        std::fs::write(self.sound.folder.path().join("records"), list.join(" ")).unwrap();
    }

    /// Claude Code is in its call, or no longer.
    fn claude_records(&self, records: bool) {
        let claude = self.pdo.host.claude(&self.room);
        self.recorded_by(&[claude][..usize::from(records)]);
    }

    /// What the page asks before it opens the socket: the key, or a refusal.
    async fn admission(&self, actor: &str) -> (StatusCode, Value) {
        let path = format!("/v1/rooms/{}/call", self.room);
        self.pdo.get(&user(actor), &path).await
    }

    /// The socket with `key`, from a page at `origin`: what the core relays of
    /// Chrome's request, which has no `Sec-Fetch-Site`, to an installed
    /// extension, which never reads the true `Host`.
    async fn open(
        &self,
        actor: &str,
        key: Option<&str>,
        origin: &str,
    ) -> Result<Socket, StatusCode> {
        let key = key.map(|key| format!("?key={key}")).unwrap_or_default();
        let path = format!("/v1/rooms/{}/call{key}", self.room);
        let headers = [("host", "extension"), ("origin", origin)];
        socket(self.address, actor, &path, &headers).await
    }

    /// As the page does, at an address that is not the Public URL.
    async fn call(&self, actor: &str) -> Socket {
        let (status, admission) = self.admission(actor).await;
        assert_eq!(status, StatusCode::OK, "{admission}");
        let key = admission["key"].as_str();
        self.open(actor, key, LOCALHOST).await.unwrap()
    }

    /// The Room, as `actor` reads it in the list.
    async fn listed(&self, actor: &str) -> Value {
        let (_, rooms) = self.pdo.get(&user(actor), "/v1/rooms").await;
        rooms[0].clone()
    }
}

/// The next text of `socket` that `wanted` takes, for ten seconds.
async fn told(socket: &mut Socket, wanted: impl Fn(&Value) -> bool) -> Value {
    let mut last = Value::Null;
    let search = async {
        loop {
            if let Message::Text(text) = socket.next().await.unwrap().unwrap() {
                last = serde_json::from_str(&text).unwrap();
                if wanted(&last) {
                    return;
                }
            }
        }
    };
    let found = tokio::time::timeout(Duration::from_secs(10), search).await;
    assert!(found.is_ok(), "the last one: {last}");
    last
}

async fn claude_is(socket: &mut Socket, state: &str) -> Value {
    told(socket, |message| message["call"]["claude"] == state).await
}

async fn ask(socket: &mut Socket, message: Value) {
    let message = Message::Text(message.to_string().into());
    socket.send(message).await.unwrap();
}

/// Says `value` for `frames` frames, at the pace of a voice.
async fn say(socket: &mut Socket, value: i16, frames: usize) {
    for _ in 0..frames {
        let message = Message::Binary(frame(value).into());
        socket.send(message).await.unwrap();
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_participant_talks_to_claude_and_hears_it() {
    let scene = scene().await;
    let mut ana = scene.call("ana").await;
    let joined = told(&mut ana, |_| true).await;
    assert_eq!(joined["type"], "joined");
    let me = json!({
        "id": joined["me"],
        "actor": user("ana"),
        "name": "Ana Petit",
        "avatar_url": null,
        "muted": false,
        "talking": false,
    });
    assert_eq!(
        joined["call"],
        json!({ "claude": "joining", "participants": [me] })
    );

    ask(&mut ana, json!({ "type": "calling" })).await;
    scene.claude_records(true);
    claude_is(&mut ana, "listening").await;

    say(&mut ana, 4_000, 25).await;
    told(&mut ana, |m| {
        m["call"]["participants"][0]["talking"] == true
    })
    .await;
    told(&mut ana, |m| {
        m["call"]["participants"][0]["talking"] == false
    })
    .await;
    let heard = scene.sound.claude_heard();
    let said = heard.as_chunks().0.iter();
    let said = said.filter(|sample| **sample == 4_000_i16.to_le_bytes());
    // A machine under load may lose a little; nothing is heard twice.
    let frames = said.count() * 2 / FRAME_BYTES;
    assert!((20..=25).contains(&frames), "{frames}");

    scene.sound.claude_says(3_000);
    claude_is(&mut ana, "speaking").await;
    let sound = async {
        while let Some(Ok(message)) = ana.next().await {
            if message == Message::Binary(frame(3_000).into()) {
                return;
            }
        }
    };
    let heard = tokio::time::timeout(Duration::from_secs(5), sound).await;
    heard.expect("Claude is heard");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_page_hears_when_the_call_of_claude_ends_and_may_call_again() {
    let scene = scene().await;
    // Left open by who closed their tab: it is not to be called.
    scene.claude_records(true);
    let mut ana = scene.call("ana").await;
    let joined = told(&mut ana, |_| true).await;
    assert_eq!(joined["call"]["claude"], "listening");
    scene.claude_records(false);
    claude_is(&mut ana, "ended").await;

    ask(&mut ana, json!({ "type": "calling" })).await;
    claude_is(&mut ana, "joining").await;
    // A mixer that shows the level of the microphone is not Claude.
    scene.recorded_by(&[std::process::id()]);
    tokio::time::sleep(Duration::from_millis(1_500)).await;
    assert_eq!(scene.listed("ana").await["call"]["claude"], "joining");
    ask(&mut ana, json!({ "type": "not_called" })).await;
    claude_is(&mut ana, "ended").await;
    ask(&mut ana, json!({ "type": "calling" })).await;
    scene.claude_records(true);
    claude_is(&mut ana, "listening").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn one_person_at_a_time_and_the_others_see_who() {
    let scene = scene().await;
    let mut pages = socket(scene.address, "bob", "/v1/events", &[])
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(scene.listed("bob").await["call"], Value::Null);
    let mut ana = scene.call("ana").await;
    told(&mut ana, |m| m["type"] == "joined").await;

    let seen = told(&mut pages, |m| m["type"] == "call").await;
    assert_eq!(seen["room"], *scene.room);
    assert_eq!(seen["call"]["participants"][0]["name"], "Ana Petit");
    assert_eq!(scene.listed("bob").await["call"], seen["call"]);

    let refusal = |message: Value| message["message"].as_str().unwrap().to_string();
    let mut bob = scene.call("bob").await;
    let over = told(&mut bob, |m| m["type"] == "over").await;
    assert_eq!(
        refusal(over),
        "Ana Petit is in the call. For now, one person at a time."
    );
    let closed = bob.next().await;
    assert!(matches!(closed, Some(Ok(Message::Close(_)))), "{closed:?}");
    let mut again = scene.call("ana").await;
    let over = told(&mut again, |m| m["type"] == "over").await;
    assert!(refusal(over).starts_with("You are already in this call"));

    // The Close is answered: the browser counts no failure.
    ana.send(Message::Close(None)).await.unwrap();
    while !matches!(ana.next().await, Some(Ok(Message::Close(_)))) {}
    told(&mut pages, |m| {
        *m == json!({ "type": "call", "room": scene.room, "call": null })
    })
    .await;
    let mut bob = scene.call("bob").await;
    let joined = told(&mut bob, |m| m["type"] == "joined").await;
    assert_eq!(joined["call"]["participants"][0]["name"], "bob");
}

#[tokio::test(flavor = "multi_thread")]
async fn muted_nobody_hears_me() {
    let scene = scene().await;
    let mut ana = scene.call("ana").await;
    ask(&mut ana, json!({ "type": "mute", "muted": true })).await;
    let muted = |m: &Value| m["call"]["participants"][0]["muted"].clone();
    told(&mut ana, |m| muted(m) == true).await;
    say(&mut ana, 4_000, 15).await;
    assert_eq!(muted(&scene.listed("ana").await), true);
    ask(&mut ana, json!({ "type": "mute", "muted": false })).await;
    told(&mut ana, |m| muted(m) == false).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    let heard = scene.sound.claude_heard();
    assert!(!heard.is_empty() && heard.iter().all(|b| *b == 0));
}

#[tokio::test(flavor = "multi_thread")]
async fn only_a_page_of_pdo_takes_part() {
    let scene = scene().await;
    let evil = "https://evil.example";
    for key in [None, Some(""), Some("guessed")] {
        let refused = scene.open("ana", key, evil).await;
        assert_eq!(refused.err(), Some(StatusCode::FORBIDDEN), "{key:?}");
    }
    // What keeps the key from it: no other origin may read the answer.
    let path = format!("/v1/rooms/{}/call", scene.room);
    let answer = scene.pdo.raw(&user("ana"), &path).await;
    assert_eq!(answer.status(), StatusCode::OK);
    assert_eq!(answer.headers()["cache-control"], "no-store");
    assert!(!answer.headers().contains_key("access-control-allow-origin"));

    let mut ana = scene.call("ana").await;
    told(&mut ana, |m| m["type"] == "joined").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn without_the_right_no_sound_in_any_way() {
    let scene = scene().await;
    let host = &scene.pdo.host;
    let (_, admission) = scene.admission("rita").await;
    let key = admission["key"].as_str();
    let refused = |answer: Result<Socket, StatusCode>| answer.err().unwrap();

    assert_eq!(scene.listed("rita").await["refusals"]["call"], Value::Null);
    let take_control = || action("take_control");
    host.forbid(&user("rita"), ResourceKind::Session, take_control(), None);
    assert_eq!(scene.listed("rita").await["refusals"]["call"], REFUSED);
    assert_eq!(refused(scene.open("rita", key, LOCALHOST).await), 403);
    // The page reads why, as its browser does not say it of a socket.
    let (status, why) = scene.admission("rita").await;
    assert_eq!(
        (status, &why["sentence"]),
        (StatusCode::FORBIDDEN, &json!(REFUSED))
    );
    host.forbid(&user("bob"), ResourceKind::Session, Verb::Read, None);
    assert_eq!(refused(scene.open("bob", key, LOCALHOST).await), 404);

    // The right goes during the Appel.
    let mut ana = scene.call("ana").await;
    told(&mut ana, |m| m["type"] == "joined").await;
    host.forbid(&user("ana"), ResourceKind::Session, take_control(), None);
    let over = told(&mut ana, |m| m["type"] == "over").await;
    assert_eq!(over["message"], REFUSED);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_call_ends_with_the_room() {
    let scene = scene().await;
    let mut ana = scene.call("ana").await;
    told(&mut ana, |m| m["type"] == "joined").await;
    let ended = scene.pdo.host.set_state("One", HostedState::Ended);
    scene.pdo.room.on_event(&ended);
    let over = told(&mut ana, |m| m["type"] == "over").await;
    assert_eq!(over["message"], "This room was terminated.");
    assert_eq!(scene.listed("ana").await["call"], Value::Null);
    let (status, why) = scene.admission("ana").await;
    assert_eq!(
        (status, &why["message"]),
        (StatusCode::CONFLICT, &json!("This room is terminated."))
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn nothing_carries_sound_once_the_last_one_left() {
    let scene = scene().await;
    let carried = |wanted: bool| {
        let sound = &scene.sound;
        async move {
            let limit = std::time::Instant::now() + Duration::from_secs(5);
            while [sound.carries("heard"), sound.carries("said")] != [wanted; 2] {
                assert!(std::time::Instant::now() < limit, "carried: {}", !wanted);
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        }
    };
    let mut ana = scene.call("ana").await;
    told(&mut ana, |m| m["type"] == "joined").await;
    carried(true).await;
    drop(ana);
    carried(false).await;

    let mut ana = scene.call("ana").await;
    told(&mut ana, |m| m["type"] == "joined").await;
    carried(true).await;
    let ended = scene.pdo.host.set_state("One", HostedState::Ended);
    scene.pdo.room.on_event(&ended);
    carried(false).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_slow_page_loses_sound_rather_than_hear_it_late() {
    let scene = scene().await;
    let mut ana = scene.call("ana").await;
    told(&mut ana, |m| m["type"] == "joined").await;
    say(&mut ana, 0, 10).await;
    let heard = told(&mut ana, |m| m["type"] == "heard").await;
    assert_eq!(heard["frames"], 10);

    // A second of sound without a word from the page, and no more.
    scene.sound.claude_says(3_000);
    let frames = |ana: Socket| async move {
        let mut ana = ana;
        let mut frames = 0;
        let end = tokio::time::Instant::now() + Duration::from_millis(2_500);
        while let Ok(Some(Ok(message))) = tokio::time::timeout_at(end, ana.next()).await {
            frames += usize::from(matches!(message, Message::Binary(_)));
        }
        (ana, frames)
    };
    let (mut ana, first) = frames(ana).await;
    assert_eq!(first, 50);
    ask(&mut ana, json!({ "type": "heard", "frames": 50 })).await;
    let (_, next) = frames(ana).await;
    assert_eq!(next, 50);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_room_without_sound_has_no_call() {
    let pdo = ready();
    let (_, room) = pdo.open(&user("ana"), "One", "p1").await;
    let path = format!("/v1/rooms/{}/call", room["id"].as_str().unwrap());
    let (_, admission) = pdo.get(&user("ana"), &path).await;
    let path = format!("{path}?key={}", admission["key"].as_str().unwrap());
    let mut ana = socket(pdo.serve().await, "ana", &path, &[]).await.unwrap();
    let over = told(&mut ana, |m| m["type"] == "over").await;
    assert_eq!(over["message"], "This room has no sound for now.");
}

fn write(file: &Path, content: &Value) {
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, content.to_string()).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn the_page_knows_that_claude_waits_and_if_it_takes_spoken_requests() {
    let scene = scene().await;
    let home = scene.pdo.home();
    let process = scene.pdo.host.claude(&scene.room);
    let status = home.join(format!(".claude/sessions/{process}.json"));
    write(&status, &json!({ "status": "busy" }));
    let mut pages = socket(scene.address, "ana", "/v1/events", &[])
        .await
        .unwrap();
    let mut ana = scene.call("ana").await;
    scene.claude_records(true);
    claude_is(&mut ana, "listening").await;

    write(
        &status,
        &json!({ "status": "waiting", "waitingFor": "permission prompt" }),
    );
    claude_is(&mut ana, "waiting").await;
    told(&mut pages, |m| m["type"] == "rooms").await;
    assert_eq!(scene.listed("ana").await["waiting"], true);
    write(&status, &json!({ "status": "idle" }));
    claude_is(&mut ana, "listening").await;
    assert_eq!(scene.listed("ana").await["waiting"], false);

    // Only the setting of the session itself counts; absent, it is off.
    assert_eq!(scene.listed("ana").await["voice_requests"], "off");
    let config = home.join(".claude.json");
    write(&config, &json!({ "voiceRequestsWhileLocked": true }));
    let listed = async {
        while scene.listed("ana").await["voice_requests"] != "on" {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    };
    tokio::time::timeout(Duration::from_secs(5), listed)
        .await
        .unwrap();
    std::fs::remove_file(&config).unwrap();
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(scene.listed("ana").await["voice_requests"], "unknown");
}
