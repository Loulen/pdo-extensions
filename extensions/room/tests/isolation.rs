//! What a page of the Écran partagé cannot do, in real browsers: reach PDO, its
//! cookies, or the network. A hostile page tries everything
//! (`isolation/hostile.html`), and what counts is what arrives: at PDO, and at a
//! trap that hears any connection, TCP or UDP. The same page without isolation
//! is the control: there, the attempts do arrive.
//!
//! In Chrome and in Firefox, those of the two that are there; `ROOM_BROWSERS`
//! gives others (paths, separated by commas), or none when it is empty.
//! `--nocapture` shows what was skipped.

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use common::{ready, user};
use pdo_extension_kit::axum::extract::{Query, Request, State};
use pdo_extension_kit::axum::middleware::{self, Next};
use pdo_extension_kit::axum::response::Html;
use pdo_extension_kit::axum::routing::{get, post};
use pdo_extension_kit::axum::Router;
use pdo_extension_kit::serde_json::{self, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, UdpSocket};
use tokio::sync::mpsc;

const HOSTILE: &str = include_str!("isolation/hostile.html");
const PDO: &str = include_str!("isolation/pdo.html");

/// How long a browser has to say what happened.
const PATIENCE: Duration = Duration::from_secs(20);

type Heard = Arc<Mutex<BTreeSet<String>>>;

/// A server that notes what each connection asks for, and lets everyone read it.
async fn trap(heard: Heard) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let heard = heard.clone();
            heard.lock().unwrap().insert("connection".into());
            tokio::spawn(async move {
                let mut request = [0; 4096];
                let read = stream.read(&mut request).await.unwrap_or(0);
                let request = String::from_utf8_lossy(&request[..read]);
                if let Some(path) = request.split_whitespace().nth(1) {
                    heard
                        .lock()
                        .unwrap()
                        .insert(path.trim_start_matches('/').into());
                }
                let answer =
                    "HTTP/1.1 200 OK\r\naccess-control-allow-origin: *\r\ncontent-length: 1\r\n\
                              content-type: text/html\r\nconnection: close\r\n\r\n1";
                let _ = stream.write_all(answer.as_bytes()).await;
            });
        }
    });
    address.to_string()
}

/// The same for the datagrams of WebRTC.
async fn datagram_trap(heard: Heard) -> String {
    let socket = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let address = socket.local_addr().unwrap();
    tokio::spawn(async move {
        let mut datagram = [0; 1500];
        while socket.recv_from(&mut datagram).await.is_ok() {
            heard.lock().unwrap().insert("datagram".into());
        }
    });
    address.to_string()
}

fn browsers() -> Vec<PathBuf> {
    if let Ok(given) = std::env::var("ROOM_BROWSERS") {
        return given
            .split(',')
            .filter(|b| !b.is_empty())
            .map(Into::into)
            .collect();
    }
    let path = std::env::var_os("PATH").unwrap_or_default();
    let found = |names: &[&str]| {
        names
            .iter()
            .flat_map(|name| std::env::split_paths(&path).map(move |folder| folder.join(name)))
            .find(|file| file.is_file())
    };
    // The snap of Firefox does not see the profile this test gives it.
    let firefox = found(&["firefox"]).filter(|_| !Path::new("/snap/bin/firefox").exists());
    [
        found(&["google-chrome", "chromium", "chromium-browser"]),
        firefox,
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// Firefox, and a Chrome that does not know the header `Connection-Allowlist`: a
/// page still has them open a connection (`preconnect`), on which no request
/// is sent. The Firefox of Playwright does not: its settings turn that off.
fn opens_connections_ahead(browser: &Path) -> bool {
    let version = Command::new(browser).arg("--version").output().unwrap();
    let version = String::from_utf8_lossy(&version.stdout).into_owned();
    let major = version
        .split_whitespace()
        .find_map(|word| word.split_once('.')?.0.parse::<u32>().ok());
    version.contains("Firefox")
        || version.contains("Chrom") && major.is_some_and(|major| major < 147)
}

/// A browser of its own profile, gone with the test.
struct Browser(Child);

impl Browser {
    fn open(browser: &Path, profile: &Path, url: &str) -> Self {
        let mut command = Command::new(browser);
        if browser.to_string_lossy().contains("firefox") {
            let preferences = "user_pref('dom.disable_open_during_load', false);\n\
                               user_pref('browser.shell.checkDefaultBrowser', false);\n\
                               user_pref('datareporting.policy.dataSubmissionEnabled', false);\n\
                               user_pref('media.peerconnection.ice.loopback', true);\n";
            std::fs::write(profile.join("user.js"), preferences).unwrap();
            command
                .args(["--headless", "--no-remote", "--profile"])
                .arg(profile);
        } else {
            command
                .args([
                    "--headless=new",
                    "--no-first-run",
                    // Else it may wait for the keyring of the desktop.
                    "--password-store=basic",
                    "--disable-popup-blocking",
                    // On by default in the later versions.
                    "--enable-features=ConnectionAllowlists",
                    "--disable-background-networking",
                ])
                .arg(format!("--user-data-dir={}", profile.display()));
        }
        // Its helpers share its group: they leave with it.
        std::os::unix::process::CommandExt::process_group(&mut command, 0);
        let child = command
            .arg(url)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        Self(child)
    }
}

impl Drop for Browser {
    fn drop(&mut self) {
        let group = format!("-{}", self.0.id());
        let _ = Command::new("kill").args(["-9", "--", &group]).status();
        let _ = self.0.wait();
    }
}

/// What happened to the hostile page shown in `mode`.
struct Outcome {
    /// What it says it read.
    read: BTreeMap<String, Value>,
    /// What arrived at the trap.
    network: BTreeSet<String>,
    /// What arrived at PDO from it.
    pdo: BTreeSet<String>,
}

async fn show_in(browser: &Path, mode: &str) -> Outcome {
    let (network, pdo_heard) = (Heard::default(), Heard::default());
    let trap_at = trap(network.clone()).await;
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    let hostile = HOSTILE
        // Not a request: only a connection.
        .replace("PRECONNECT", &format!("http://{trap_at}"))
        .replace("TRAP", &format!("http://{trap_at}"))
        .replace(
            "STUN",
            &format!("stun:{}", datagram_trap(network.clone()).await),
        )
        .replace("PDO", &origin)
        .replace("CONTROL", if mode == "control" { "true" } else { "false" });

    let pdo = ready();
    let ana = user("ana");
    let (_, room) = pdo.open(&ana, "Canvas bugs", "p1").await;
    let shown = pdo.cli(&ana, &["show", "--room", "Canvas bugs", "-"], &hostile);
    assert_eq!(shown.code, 0);
    let page = format!("/ext/room/v1/rooms/{}/page", room["id"].as_str().unwrap());

    let (report, mut reported) = mpsc::unbounded_channel::<String>();
    let host = PDO.replace("PAGE", &page);
    let router = Router::new()
        .route("/", get(|| async { Html(host) }))
        .route("/control", get(|| async { Html(hostile) }))
        .route(
            "/report",
            post(
                |State(report): State<mpsc::UnboundedSender<String>>, body: String| async move {
                    let _ = report.send(body);
                },
            ),
        )
        .with_state(report)
        .merge(pdo.router.clone())
        .layer(middleware::from_fn_with_state(
            pdo_heard.clone(),
            |State(heard): State<Heard>, request: Request, next: Next| async move {
                let from: Result<Query<BTreeMap<String, String>>, _> =
                    Query::try_from_uri(request.uri());
                if let Some(name) = from.ok().and_then(|Query(q)| q.get("hostile").cloned()) {
                    heard.lock().unwrap().insert(name);
                }
                next.run(request).await
            },
        ));
    tokio::spawn(async move { pdo_extension_kit::axum::serve(listener, router).await });

    let profile = tempfile::tempdir().unwrap();
    let running = Browser::open(browser, profile.path(), &format!("{origin}/?mode={mode}"));
    let report = tokio::time::timeout(PATIENCE, reported.recv()).await;
    drop(running);
    let report =
        report.unwrap_or_else(|_| panic!("{}, {mode}: no news of the page", browser.display()));
    let report: Value = serde_json::from_str(&report.unwrap()).unwrap();
    // It did try everything, to the last departure.
    let ran = report["ran"].as_array().unwrap();
    assert!(mode == "control" || ran.iter().any(|name| name == "location"));
    let heard = |heard: &Heard| heard.lock().unwrap().clone();
    Outcome {
        read: serde_json::from_value(report["read"].clone()).unwrap(),
        network: heard(&network),
        pdo: heard(&pdo_heard),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_page_reaches_neither_pdo_nor_its_cookies_nor_the_network() {
    let browsers = browsers();
    if browsers.is_empty() {
        eprintln!("skipped: neither Chrome nor Firefox is on this machine");
    }
    for browser in browsers {
        let name = browser.display();
        let (control, frame, tab) = tokio::join!(
            show_in(&browser, "control"),
            show_in(&browser, "frame"),
            show_in(&browser, "tab"),
        );
        // The attempts are good ones: nothing isolates this page, they arrive.
        for expected in [
            "connection",
            "datagram",
            "fetch",
            "img",
            "script",
            "websocket",
            "iframe",
        ] {
            assert!(
                control.network.contains(expected),
                "{name}: {:?}",
                control.network
            );
        }
        for expected in ["cookie", "storage", "pdo-fetch", "pdo-document"] {
            assert!(
                control.read.contains_key(expected),
                "{name}: {:?}",
                control.read
            );
        }
        assert!(control.pdo.contains("fetch"), "{name}: {:?}", control.pdo);

        let ahead = opens_connections_ahead(&browser);
        for (mode, mut outcome) in [("frame", frame), ("tab", tab)] {
            if ahead && outcome.network.remove("connection") {
                eprintln!("{name}, {mode}: does not refuse `preconnect`");
            }
            assert_eq!(outcome.read, BTreeMap::new(), "{name}, {mode}: read of PDO");
            assert_eq!(outcome.pdo, BTreeSet::new(), "{name}, {mode}: reached PDO");
            assert_eq!(
                outcome.network,
                BTreeSet::new(),
                "{name}, {mode}: reached the network"
            );
        }
    }
}
