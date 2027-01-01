//! The update that makes a node a Run (ACD-723, ADR-0014): the Terminals leave
//! every drawing once, the rest of it untouched; an agent of before is ended,
//! keeps its name, configuration and prompt, and relaunches anew.

mod common;

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use common::{element, start, Client, FakeHost};
use pdo_extension_kit::axum::http::StatusCode;
use pdo_extension_kit::serde_json::{json, Value};
use pdo_extension_kit::{HostedConfig, HostedKind, HostedSession, HostedState};
use rusqlite::{params, Connection};

/// The migrations of the version before.
const BEFORE: [&str; 3] = [
    include_str!("../migrations/0001_canvases.sql"),
    include_str!("../migrations/0002_renders.sql"),
    include_str!("../migrations/0003_nodes.sql"),
];

fn node_element(id: &str, node: &str, version: i64) -> Value {
    let mut element = element(id, "embeddable", version, 7, "a1");
    element["link"] = json!(format!("pdo-canvas-node:{node}"));
    element
}

/// The database a version before left in `folder`: two Canvases, « Board »
/// (active) and « Old » (in the Trash), each with a rectangle, a Terminal and
/// an agent.
fn database_of_before(folder: &Path) {
    let db = Connection::open(folder.join("canvas.db")).unwrap();
    for migration in BEFORE {
        db.execute_batch(migration).unwrap();
    }
    db.execute_batch("PRAGMA user_version = 3;").unwrap();
    let at = "2026-12-01T10:00:00Z";
    for (canvas, name, trashed) in [("board", "Board", None), ("old", "Old", Some(at))] {
        db.execute(
            "INSERT INTO canvases VALUES (?1, ?2, NULL, NULL, 12, ?3, 'ada', ?3, ?4, NULL)",
            params![canvas, name, at, trashed],
        )
        .unwrap();
        for (kind, name) in [("terminal", "Ops"), ("agent", "Infra")] {
            db.execute(
                "INSERT INTO nodes VALUES (?1, ?2, ?3, ?4, NULL, 'claude', 'opus', NULL, \
                 'Check the drift', ?5, 'ada', ?5)",
                params![format!("{canvas}-{kind}"), canvas, kind, name, at],
            )
            .unwrap();
        }
        let mut arrow = element("arrow", "arrow", 5, 3, "a3");
        arrow["startBinding"] = json!({ "elementId": "t1", "focus": 0.123456789012345, "gap": 1 });
        let mut deleted = element("gone", "ellipse", 4, 2, "a4");
        deleted["isDeleted"] = json!(true);
        for (position, e) in [
            element("r1", "rectangle", 3, 1, "a0"),
            node_element("t1", &format!("{canvas}-terminal"), 6),
            node_element("a1", &format!("{canvas}-agent"), 2),
            arrow,
            deleted,
        ]
        .into_iter()
        .enumerate()
        {
            db.execute(
                "INSERT INTO elements VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    canvas,
                    e["id"].as_str(),
                    e["version"].as_i64(),
                    e["versionNonce"].as_i64(),
                    e["index"].as_str(),
                    e["isDeleted"].as_bool(),
                    e.to_string(),
                    position as i64
                ],
            )
            .unwrap();
        }
    }
}

/// The session `key` a core of before recorded: no Run.
fn session_of_before(key: &str, kind: HostedKind, state: HostedState) -> HostedSession {
    let id = format!("pdo-hosted-{key}");
    let mut session = HostedSession::new(id, "canvas", key, kind, "/home/ada/code");
    session.state = state;
    session.config = HostedConfig::default()
        .with_model("sonnet")
        .with_prompt("Watch the CI");
    session
}

/// The scene of `canvas`, deleted Elements included, by id.
async fn scene(api: &Client, canvas: &str) -> (i64, Value) {
    let uri = format!("/ext/canvas/v1/canvases/{canvas}/scene?deleted=true");
    let (status, scene) = api.get(&uri).await;
    assert_eq!(status, StatusCode::OK, "{scene}");
    let by_id: Value = scene["elements"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| (e["id"].as_str().unwrap().to_string(), e.clone()))
        .collect::<pdo_extension_kit::serde_json::Map<_, _>>()
        .into();
    (scene["scene_version"].as_i64().unwrap(), by_id)
}

/// Waits for `what`, which the start of the extension does in the background.
async fn eventually(what: impl Fn() -> bool) {
    for _ in 0..200 {
        if what() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("not done in time");
}

#[tokio::test]
async fn the_terminals_leave_every_drawing_once_and_nothing_else_changes() {
    let folder = tempfile::tempdir().unwrap();
    database_of_before(folder.path());
    let before = Connection::open(folder.path().join("canvas.db")).unwrap();
    let data = |canvas: &str, id: &str| -> Value {
        let text: String = before
            .query_row(
                "SELECT data FROM elements WHERE canvas_id = ?1 AND id = ?2",
                [canvas, id],
                |r| r.get(0),
            )
            .unwrap();
        pdo_extension_kit::serde_json::from_str(&text).unwrap()
    };
    let kept: Vec<(&str, &str, Value)> = ["board", "old"]
        .into_iter()
        .flat_map(|c| ["r1", "a1", "arrow", "gone"].map(|e| (c, e)))
        .map(|(c, e)| (c, e, data(c, e)))
        .collect();
    drop(before);

    let host = Arc::new(FakeHost::default());
    // Twice: the second start has nothing left to do.
    for _ in 0..2 {
        let (_, router) = start(folder.path(), host.clone());
        let api = Client::new(router);
        for canvas in ["board", "old"] {
            let (version, elements) = scene(&api, canvas).await;
            assert_eq!(version, 13, "one version, for a browser to follow");
            let terminal = &elements["t1"];
            assert_eq!(terminal["isDeleted"], true, "{terminal}");
            assert_eq!(terminal["version"], 7);
            for (_, id, element) in kept.iter().filter(|(c, _, _)| *c == canvas) {
                assert_eq!(&elements[*id], element);
            }
            let uri = format!("/ext/canvas/v1/canvases/{canvas}");
            let (_, view) = api.get(&uri).await;
            assert_eq!(view["updated_at"], "2026-12-01T10:00:00Z");
            let (_, nodes) = api.get(&format!("{uri}/nodes")).await;
            let names: Vec<_> = nodes
                .as_array()
                .unwrap()
                .iter()
                .map(|n| &n["name"])
                .collect();
            assert_eq!(names, ["Infra"]);
        }
    }

    // Restored, the Canvas of the Trash has none either.
    let (_, router) = start(folder.path(), host);
    let api = Client::new(router);
    let (status, _) = api
        .post("/ext/canvas/v1/canvases/old/restore", json!({}))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(scene(&api, "old").await.1["t1"]["isDeleted"], true);
}

#[tokio::test]
async fn no_browser_brings_a_removed_terminal_back() {
    let folder = tempfile::tempdir().unwrap();
    database_of_before(folder.path());
    let (_, router) = start(folder.path(), Arc::new(FakeHost::default()));
    let api = Client::new(router);
    let uri = "/ext/canvas/v1/canvases/board/scene";
    // The copy an open browser moved, or an undo; then a paste of it.
    for (id, version) in [("t1", 30), ("pasted", 1)] {
        let moved = node_element(id, "board-terminal", version);
        let drawn = format!("drawn-with-{id}");
        let rectangle = element(&drawn, "rectangle", 1, 1, "a9");
        let (status, saved) = api
            .post(uri, json!({ "elements": [moved, rectangle] }))
            .await;
        assert_eq!(status, StatusCode::OK, "{saved}");
        let stale = &saved["stale"][0];
        assert_eq!(
            (&stale["id"], &stale["isDeleted"], &stale["version"]),
            (&json!(id), &json!(true), &json!(version + 1)),
            "{saved}"
        );
        let (_, elements) = scene(&api, "board").await;
        assert_eq!(elements[id]["isDeleted"], true);
        assert_eq!(elements[&drawn]["isDeleted"], false, "the rest is saved");
    }
}

#[tokio::test]
async fn an_agent_of_before_is_ended_and_relaunches_anew_in_the_new_frame() {
    let folder = tempfile::tempdir().unwrap();
    database_of_before(folder.path());
    let host = Arc::new(FakeHost::default());
    host.refuse_paths(true);
    let (agent, shell) = (HostedKind::Agent, HostedKind::Shell);
    for (key, kind, state) in [
        ("board-agent", agent, HostedState::Running),
        ("old-agent", agent, HostedState::Ended),
        ("board-terminal", shell, HostedState::Running),
        ("old-terminal", shell, HostedState::Ended),
        // Of a Canvas purged since.
        ("purged", agent, HostedState::Ended),
    ] {
        host.hold(session_of_before(key, kind, state));
    }
    let (_, router) = start(folder.path(), host.clone());
    let api = Client::new(router);
    eventually(|| host.forgotten().len() == 3).await;
    let mut forgotten = host.forgotten();
    forgotten.sort();
    assert_eq!(forgotten, ["board-terminal", "old-terminal", "purged"]);

    let uri = "/ext/canvas/v1/nodes/board-agent";
    let (_, stopped) = api.get(uri).await;
    assert_eq!(stopped["state"], "ended");
    assert_eq!(stopped["session"]["stopped_by_update"], true);
    assert_eq!(stopped["session"]["outdated"], true);
    assert_eq!(stopped["name"], "Infra");
    assert!(!stopped.to_string().contains("/home/ada"), "{stopped}");
    // One someone had ended before was not stopped by the update.
    let (_, ended) = api.get("/ext/canvas/v1/nodes/old-agent").await;
    assert_eq!(ended["session"]["stopped_by_update"], false);
    assert_eq!(ended["session"]["outdated"], true);

    let (status, anew) = api.post(&format!("{uri}/relaunch"), json!({})).await;
    assert_eq!(status, StatusCode::OK, "{anew}");
    assert_eq!(anew["state"], "running");
    assert_eq!(anew["name"], "Infra");
    assert_eq!(anew["config"]["model"], "sonnet");
    assert_eq!(anew["config"]["prompt"], "Watch the CI");
    assert_eq!(anew["place"]["kind"], "empty");
    assert!(anew["session"]["run_id"].is_string());
    assert_eq!(anew["session"]["stopped_by_update"], false);
    let (_, open) = host.opened().pop().unwrap();
    assert_eq!(open.config.prompt.as_deref(), Some("Watch the CI"));
}
