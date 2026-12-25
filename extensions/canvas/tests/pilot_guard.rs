//! The Garde de pilotage of the Nodes de canvas (ACD-592): a node that takes
//! `canvas/machine` (a Terminal, a node in a folder of one's choice) opens its
//! Session hébergée guarded by that named action, so the core lets only who
//! may open it drive its terminal. Canvas's own gestures on such a node
//! (terminate, end it with its Element or its Canvas, delete its Element,
//! rename or configure it, send to it) take the same check. A core that drops the guard is refused; a
//! session opened unguarded before is reopened guarded at its relaunch.

mod common;

use common::{client, user, Client, FakeHost, Role};
use pdo_extension_kit::axum::http::{Method, StatusCode};
use pdo_extension_kit::serde_json::{json, Value};
use pdo_extension_kit::{HostedState, Operation, ResourceKind, Verb};
use std::sync::Arc;

const PROJECT: &str = "prj-1";

fn guard(verb: &str) -> Operation {
    Operation::new(
        ResourceKind::extension("canvas", "machine"),
        Verb::Action(verb.to_string()),
    )
    .in_projects(vec![PROJECT.to_string()])
}

struct Team {
    max: Client,
    dana: Client,
    host: Arc<FakeHost>,
    canvas: String,
    _folder: tempfile::TempDir,
}

/// A Canvas of `prj-1` (with a repository), Max its Maintainer, Dana its
/// Developer.
async fn team() -> Team {
    let folder = tempfile::tempdir().unwrap();
    let (api, host) = client(folder.path());
    host.repository(PROJECT, "/code/app");
    let canvas = api.canvas("Cockpit", Some(PROJECT)).await;
    let max = user("max");
    host.member(&max, PROJECT, Role::Maintainer);
    let dana = user("dana");
    host.member(&dana, PROJECT, Role::Developer);
    Team {
        max: api.as_actor(max),
        dana: api.as_actor(dana),
        host,
        canvas,
        _folder: folder,
    }
}

async fn pose(api: &Client, canvas: &str, body: Value) -> String {
    let (status, node) = api
        .post(&format!("/ext/canvas/v1/canvases/{canvas}/nodes"), body)
        .await;
    assert_eq!(status, StatusCode::CREATED, "{node}");
    node["id"].as_str().unwrap().to_string()
}

async fn start(api: &Client, node: &str) -> (StatusCode, Value) {
    api.post(&format!("/ext/canvas/v1/nodes/{node}/start"), json!({}))
        .await
}

/// Posed and started by `api`.
async fn started(api: &Client, canvas: &str, body: Value) -> String {
    let node = pose(api, canvas, body).await;
    let (status, view) = start(api, &node).await;
    assert_eq!(status, StatusCode::OK, "{view}");
    node
}

#[tokio::test]
async fn a_terminal_opens_guarded_by_open_terminal() {
    let t = team().await;
    let shell = started(&t.max, &t.canvas, json!({ "kind": "terminal" })).await;
    let (_, open) = t.host.opened().pop().unwrap();
    assert_eq!(open.pilot_guard, Some(guard("open_terminal")));
    assert_eq!(
        t.host.session(&shell).unwrap().pilot_guard,
        Some(guard("open_terminal"))
    );
    // In a folder of one's choice too: one guard, open_terminal.
    started(
        &t.max,
        &t.canvas,
        json!({ "kind": "terminal", "folder": "/srv" }),
    )
    .await;
    let (_, open) = t.host.opened().pop().unwrap();
    assert_eq!(open.pilot_guard, Some(guard("open_terminal")));
}

#[tokio::test]
async fn the_home_fallback_opens_guarded_too() {
    let folder = tempfile::tempdir().unwrap();
    let (api, host) = client(folder.path());
    // No repository: the core refuses the Projet's folder, the node starts
    // in the home.
    let canvas = api.canvas("Bare", Some(PROJECT)).await;
    started(&api, &canvas, json!({ "kind": "terminal" })).await;
    let opened = host.opened();
    assert_eq!(opened.len(), 2, "the repository, then the home");
    for (_, open) in opened {
        assert_eq!(open.pilot_guard, Some(guard("open_terminal")));
    }
}

#[tokio::test]
async fn a_chosen_folder_agent_opens_guarded_by_choose_folder() {
    let t = team().await;
    started(
        &t.max,
        &t.canvas,
        json!({ "kind": "agent", "folder": "/srv" }),
    )
    .await;
    let (_, open) = t.host.opened().pop().unwrap();
    assert_eq!(open.pilot_guard, Some(guard("choose_folder")));
}

#[tokio::test]
async fn a_default_folder_agent_opens_without_guard() {
    let t = team().await;
    let agent = started(&t.dana, &t.canvas, json!({ "kind": "agent" })).await;
    let (_, open) = t.host.opened().pop().unwrap();
    assert_eq!(open.pilot_guard, None);
    // Dana drives it as before: terminate, relaunch.
    let uri = format!("/ext/canvas/v1/nodes/{agent}");
    let (status, _) = t.dana.post(&format!("{uri}/terminate"), json!({})).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = t.dana.post(&format!("{uri}/relaunch"), json!({})).await;
    assert_eq!(status, StatusCode::OK);
    assert!(t.host.forgotten().is_empty());
}

#[tokio::test]
async fn a_core_that_drops_the_guard_is_refused_and_the_session_ended() {
    let t = team().await;
    t.host.drop_pilot_guard(true);
    let shell = pose(&t.max, &t.canvas, json!({ "kind": "terminal" })).await;
    let (status, refused) = start(&t.max, &shell).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{refused}");
    assert!(
        refused["message"].as_str().unwrap().contains("update PDO"),
        "{refused}"
    );
    let session = t.host.session(&shell).unwrap();
    assert_eq!(session.state, HostedState::Ended, "no live session left");

    // A default-folder Agent asks no guard: it opens on such a core.
    let agent = pose(&t.dana, &t.canvas, json!({ "kind": "agent" })).await;
    let (status, _) = start(&t.dana, &agent).await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn a_developer_cannot_terminate_a_maintainers_terminal() {
    let t = team().await;
    let shell = started(&t.max, &t.canvas, json!({ "kind": "terminal" })).await;
    let uri = format!("/ext/canvas/v1/nodes/{shell}/terminate");
    let (status, refused) = t.dana.post(&uri, json!({})).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
    assert_eq!(refused["error"], "operation_refused");
    assert_eq!(t.host.session(&shell).unwrap().state, HostedState::Running);
    let (status, _) = t.max.post(&uri, json!({})).await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn trashing_a_canvas_with_a_maintainers_terminal_is_refused_to_a_developer() {
    let t = team().await;
    let shell = started(&t.max, &t.canvas, json!({ "kind": "terminal" })).await;
    // Dana's own Agent is not ended either: all or nothing.
    let agent = started(&t.dana, &t.canvas, json!({ "kind": "agent" })).await;
    let (status, refused) = t
        .dana
        .post(
            &format!("/ext/canvas/v1/canvases/{}/trash", t.canvas),
            json!({}),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
    assert_eq!(t.host.session(&shell).unwrap().state, HostedState::Running);
    assert_eq!(t.host.session(&agent).unwrap().state, HostedState::Running);
    let (_, canvas) = t
        .max
        .get(&format!("/ext/canvas/v1/canvases/{}", t.canvas))
        .await;
    assert_eq!(canvas["trashed_at"], Value::Null);
}

fn node_element(id: &str, node: &str, version: i64, deleted: bool) -> Value {
    let mut element = common::element(id, "embeddable", version, 1, "a0");
    element["link"] = json!(format!("pdo-canvas-node:{node}"));
    element["isDeleted"] = json!(deleted);
    element
}

#[tokio::test]
async fn a_developer_cannot_delete_the_element_of_a_guarded_node() {
    let t = team().await;
    let shell = started(&t.max, &t.canvas, json!({ "kind": "terminal" })).await;
    // Not started yet, it is the Maintainer's all the same.
    let idle = pose(&t.max, &t.canvas, json!({ "kind": "terminal" })).await;
    let scene = format!("/ext/canvas/v1/canvases/{}/scene", t.canvas);
    let (status, _) = t
        .max
        .post(
            &scene,
            json!({ "elements": [
                node_element("e1", &shell, 1, false),
                node_element("e2", &idle, 1, false),
                common::element("r1", "rectangle", 1, 1, "a2"),
            ] }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    for (element, node) in [("e1", &shell), ("e2", &idle)] {
        let (status, refused) = t
            .dana
            .post(
                &scene,
                json!({ "elements": [
                    node_element(element, node, 2, true),
                    common::element("r1", "rectangle", 2, 1, "a2"),
                ] }),
            )
            .await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
        assert_eq!(refused["error"], "operation_refused");
    }
    // Nor by turning it into something else: the scene's copy says which node it shows.
    let mut rectangle = common::element("e1", "rectangle", 9, 1, "a0");
    rectangle["isDeleted"] = json!(true);
    let mut relinked = node_element("e1", &shell, 9, false);
    relinked["link"] = json!("");
    for forged in [rectangle, relinked] {
        let (status, refused) = t.dana.post(&scene, json!({ "elements": [forged] })).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
    }
    // The whole save is refused: nothing of it is kept.
    let (_, kept) = t.max.get(&scene).await;
    let elements = kept["elements"].as_array().unwrap();
    assert_eq!(elements.len(), 3, "{kept}");
    assert!(elements.iter().all(|e| e["version"] == 1), "{kept}");
    assert_eq!(t.host.session(&shell).unwrap().state, HostedState::Running);
    // Max deletes them.
    let (status, saved) = t
        .max
        .post(
            &scene,
            json!({ "elements": [
                node_element("e1", &shell, 2, true),
                node_element("e2", &idle, 2, true),
            ] }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(t.host.session(&shell).unwrap().state, HostedState::Ended);
}

#[tokio::test]
async fn a_developer_cannot_put_an_element_of_a_guarded_node_on_the_scene() {
    let t = team().await;
    let shell = started(&t.max, &t.canvas, json!({ "kind": "terminal" })).await;
    let scene = format!("/ext/canvas/v1/canvases/{}/scene", t.canvas);
    let (status, _) = t
        .max
        .post(
            &scene,
            json!({ "elements": [
                node_element("e1", &shell, 1, false),
                common::element("r1", "rectangle", 1, 1, "a2"),
            ] }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    // A second Element showing it, or a rectangle turned into one.
    let mut turned = node_element("r1", &shell, 2, false);
    turned["index"] = json!("a2");
    for added in [node_element("e2", &shell, 1, false), turned] {
        let (status, refused) = t.dana.post(&scene, json!({ "elements": [added] })).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
        assert_eq!(refused["error"], "operation_refused");
    }
    let (_, kept) = t.max.get(&scene).await;
    let elements = kept["elements"].as_array().unwrap();
    assert_eq!(elements.len(), 2, "{kept}");
    assert!(elements.iter().all(|e| e["version"] == 1), "{kept}");
    // Moving the Element it has, or sending back a copy the scene beats, stays allowed.
    let mut moved = node_element("e1", &shell, 2, false);
    moved["x"] = json!(500);
    let (status, saved) = t.dana.post(&scene, json!({ "elements": [moved] })).await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    let (status, saved) = t
        .dana
        .post(
            &scene,
            json!({ "elements": [node_element("e1", &shell, 1, true)] }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    // Max adds one.
    let (status, saved) = t
        .max
        .post(
            &scene,
            json!({ "elements": [node_element("e2", &shell, 1, false)] }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{saved}");
}

#[tokio::test]
async fn a_developers_save_putting_a_guarded_node_on_the_scene_keeps_nothing() {
    let t = team().await;
    let shell = started(&t.max, &t.canvas, json!({ "kind": "terminal" })).await;
    let scene = format!("/ext/canvas/v1/canvases/{}/scene", t.canvas);
    let (status, refused) = t
        .dana
        .post(
            &scene,
            json!({ "elements": [
                common::element("r1", "rectangle", 1, 1, "a1"),
                node_element("e1", &shell, 1, false),
            ] }),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
    let (_, kept) = t.max.get(&scene).await;
    assert_eq!(kept["elements"], json!([]), "{kept}");
}

#[tokio::test]
async fn a_developer_never_brings_back_the_deleted_element_of_a_guarded_node() {
    let t = team().await;
    let shell = started(&t.max, &t.canvas, json!({ "kind": "terminal" })).await;
    let scene = format!("/ext/canvas/v1/canvases/{}/scene", t.canvas);
    for element in [
        node_element("e1", &shell, 1, false),
        node_element("e1", &shell, 2, true),
    ] {
        let (status, _) = t.max.post(&scene, json!({ "elements": [element] })).await;
        assert_eq!(status, StatusCode::OK);
    }
    // Dana's browser moved it meanwhile, or brings back one deleted long
    // ago: her save goes through, the Element is deleted again a version
    // above her copy, and she takes that copy to converge (no browser stuck
    // on a refusal).
    for version in [3, 40] {
        let mut moved = node_element("e1", &shell, version, false);
        moved["x"] = json!(500);
        let rectangle = common::element("r1", "rectangle", version, 1, "a1");
        let (status, saved) = t
            .dana
            .post(&scene, json!({ "elements": [moved, rectangle] }))
            .await;
        assert_eq!(status, StatusCode::OK, "{saved}");
        let stale = saved["stale"].as_array().unwrap();
        assert_eq!(stale.len(), 1, "{saved}");
        let again = &stale[0];
        assert_eq!(
            (&again["id"], &again["isDeleted"], &again["version"]),
            (&json!("e1"), &json!(true), &json!(version + 1)),
        );
        let (_, stored) = t.max.get(&format!("{scene}?deleted=true")).await;
        let e1 = stored["elements"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["id"] == "e1")
            .unwrap()
            .clone();
        assert_eq!(&e1, again);
    }
    // The same Element twice in one save: one copy, above both.
    let (status, saved) = t
        .dana
        .post(
            &scene,
            json!({ "elements": [node_element("e1", &shell, 50, false), node_element("e1", &shell, 60, false)] }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(saved["stale"].as_array().unwrap().len(), 1, "{saved}");
    assert_eq!(saved["stale"][0]["version"], json!(61));
    // Along with a change of the node an Element shows, the save is refused.
    let (status, refused) = t
        .dana
        .post(
            &scene,
            json!({ "elements": [
                node_element("e1", &shell, 70, false),
                node_element("e2", &shell, 1, false),
            ] }),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
    // Who may open it brings it back.
    let (status, saved) = t
        .max
        .post(
            &scene,
            json!({ "elements": [node_element("e1", &shell, 80, false)] }),
        )
        .await;
    assert_eq!(
        (status, &saved["applied"], &saved["stale"]),
        (StatusCode::OK, &json!(1), &json!([])),
        "{saved}"
    );
    // Bringing it back with another node is refused outright.
    let other = pose(&t.max, &t.canvas, json!({ "kind": "terminal" })).await;
    let (status, _) = t
        .max
        .post(
            &scene,
            json!({ "elements": [node_element("e3", &other, 1, true)] }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, refused) = t
        .dana
        .post(
            &scene,
            json!({ "elements": [node_element("e3", &shell, 2, false)] }),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
    // A version past what a browser counts is brought down to it, and no one
    // freezes the Element there: the deleted copy stays held for the
    // Developer, and the Maintainer still brings it back.
    let (status, _) = t
        .max
        .post(
            &scene,
            json!({ "elements": [node_element("e1", &shell, 90, true)] }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let max_safe = (1_i64 << 53) - 1;
    for (n, sent) in [i64::MAX, max_safe].into_iter().enumerate() {
        let (status, saved) = t
            .dana
            .post(
                &scene,
                json!({ "elements": [node_element("e1", &shell, sent, false)] }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{saved}");
        // The first brings the deleted copy to the ceiling; the second
        // finds it there already, unchanged.
        if n == 0 {
            assert_eq!(
                (
                    &saved["stale"][0]["version"],
                    &saved["stale"][0]["isDeleted"]
                ),
                (&json!(max_safe), &json!(true)),
                "{saved}"
            );
        }
    }
    let (status, saved) = t
        .max
        .post(
            &scene,
            json!({ "elements": [node_element("e1", &shell, i64::MAX, false)] }),
        )
        .await;
    assert_eq!(
        (status, &saved["applied"], &saved["stale"]),
        (StatusCode::OK, &json!(1), &json!([])),
        "{saved}"
    );
    // At the ceiling, the Maintainer still moves and deletes it.
    let (status, saved) = t
        .max
        .post(
            &scene,
            json!({ "elements": [node_element("e1", &shell, i64::MAX, true)] }),
        )
        .await;
    assert_eq!(
        (status, &saved["applied"]),
        (StatusCode::OK, &json!(1)),
        "{saved}"
    );
}

#[tokio::test]
async fn a_developer_adds_an_element_of_a_default_folder_agent() {
    let t = team().await;
    let agent = pose(&t.max, &t.canvas, json!({ "kind": "agent" })).await;
    let scene = format!("/ext/canvas/v1/canvases/{}/scene", t.canvas);
    let (status, saved) = t
        .dana
        .post(
            &scene,
            json!({ "elements": [node_element("e1", &agent, 1, false)] }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{saved}");
}

#[tokio::test]
async fn a_developer_deletes_the_element_of_a_default_folder_agent() {
    let t = team().await;
    let agent = pose(&t.max, &t.canvas, json!({ "kind": "agent" })).await;
    let scene = format!("/ext/canvas/v1/canvases/{}/scene", t.canvas);
    let (status, _) = t
        .max
        .post(
            &scene,
            json!({ "elements": [node_element("e1", &agent, 1, false)] }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, saved) = t
        .dana
        .post(
            &scene,
            json!({ "elements": [node_element("e1", &agent, 2, true)] }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{saved}");
}

#[tokio::test]
async fn a_developer_cannot_configure_a_chosen_folder_agent() {
    let t = team().await;
    let agent = started(
        &t.max,
        &t.canvas,
        json!({ "kind": "agent", "folder": "/srv", "model": "sonnet" }),
    )
    .await;
    let uri = format!("/ext/canvas/v1/nodes/{agent}");
    let (status, refused) = t.dana.patch(&uri, json!({ "model": "opus" })).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
    assert_eq!(refused["error"], "operation_refused");
    let held = t.host.session(&agent).unwrap();
    assert_eq!(held.config.model.as_deref(), Some("sonnet"));
    // Max configures it.
    let (status, _) = t.max.patch(&uri, json!({ "model": "opus" })).await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn a_developer_cannot_rename_a_guarded_node() {
    let t = team().await;
    let shell = pose(
        &t.max,
        &t.canvas,
        json!({ "kind": "terminal", "name": "Ops" }),
    )
    .await;
    let uri = format!("/ext/canvas/v1/nodes/{shell}");
    let (status, refused) = t.dana.patch(&uri, json!({ "name": "hacked" })).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
    assert_eq!(refused["error"], "operation_refused");
    let (_, node) = t.max.get(&uri).await;
    assert_eq!(node["name"], "Ops");
    // Max renames it; Dana renames an Agent of the default folder.
    let (status, _) = t.max.patch(&uri, json!({ "name": "Shell" })).await;
    assert_eq!(status, StatusCode::OK);
    let agent = pose(&t.max, &t.canvas, json!({ "kind": "agent" })).await;
    let (status, renamed) = t
        .dana
        .patch(
            &format!("/ext/canvas/v1/nodes/{agent}"),
            json!({ "name": "Mine" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{renamed}");
}

/// The 8 bytes every PNG starts with, then a few more.
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR-selection";

#[tokio::test]
async fn send_targets_hide_guarded_nodes_from_who_fails_the_guard() {
    let t = team().await;
    let guarded = started(
        &t.max,
        &t.canvas,
        json!({ "kind": "agent", "folder": "/srv" }),
    )
    .await;
    let open = started(&t.dana, &t.canvas, json!({ "kind": "agent" })).await;
    let ids = |list: &Value| -> Vec<String> {
        list.as_array()
            .unwrap()
            .iter()
            .map(|n| n["id"].as_str().unwrap().to_string())
            .collect()
    };
    let (_, seen) = t.dana.get("/ext/canvas/v1/send-targets").await;
    assert_eq!(ids(&seen), std::slice::from_ref(&open));
    let (_, seen) = t.max.get("/ext/canvas/v1/send-targets").await;
    assert_eq!(ids(&seen), [guarded.clone(), open]);

    let (status, _, _) = t
        .dana
        .raw(
            Method::POST,
            &format!("/ext/canvas/v1/nodes/{guarded}/send?name=selection"),
            Some("image/png"),
            PNG.to_vec(),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert!(t.host.typed(&guarded).is_empty());
}

#[tokio::test]
async fn relaunching_an_unguarded_legacy_session_reopens_it_guarded() {
    let t = team().await;
    let shell = started(&t.max, &t.canvas, json!({ "kind": "terminal" })).await;
    let uri = format!("/ext/canvas/v1/nodes/{shell}");
    t.max.post(&format!("{uri}/terminate"), json!({})).await;
    // Opened by canvas before the guard: the core recorded none.
    t.host.unguard(&shell);
    let (status, relaunched) = t.max.post(&format!("{uri}/relaunch"), json!({})).await;
    assert_eq!(status, StatusCode::OK, "{relaunched}");
    assert_eq!(relaunched["state"], "running");
    assert_eq!(t.host.forgotten(), std::slice::from_ref(&shell));
    let session = t.host.session(&shell).unwrap();
    assert_eq!(session.pilot_guard, Some(guard("open_terminal")));
    assert_eq!(session.state, HostedState::Running);

    // Start on such an ended node reopens it guarded too.
    t.max.post(&format!("{uri}/terminate"), json!({})).await;
    t.host.unguard(&shell);
    let (status, _) = start(&t.max, &shell).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(t.host.forgotten().len(), 2);
    assert_eq!(
        t.host.session(&shell).unwrap().pilot_guard,
        Some(guard("open_terminal"))
    );
}

#[tokio::test]
async fn relaunching_a_guarded_session_keeps_it() {
    let t = team().await;
    let agent = started(
        &t.max,
        &t.canvas,
        json!({ "kind": "agent", "folder": "/srv" }),
    )
    .await;
    let uri = format!("/ext/canvas/v1/nodes/{agent}");
    t.max.post(&format!("{uri}/terminate"), json!({})).await;
    let opened = t.host.opened().len();
    let (status, _) = t.max.post(&format!("{uri}/relaunch"), json!({})).await;
    assert_eq!(status, StatusCode::OK);
    assert!(t.host.forgotten().is_empty(), "its conversation is kept");
    assert_eq!(t.host.opened().len(), opened);
}

#[tokio::test]
async fn relaunching_a_legacy_session_on_a_core_that_drops_the_guard_is_refused() {
    let t = team().await;
    let shell = started(&t.max, &t.canvas, json!({ "kind": "terminal" })).await;
    let uri = format!("/ext/canvas/v1/nodes/{shell}");
    t.max.post(&format!("{uri}/terminate"), json!({})).await;
    t.host.unguard(&shell);
    t.host.drop_pilot_guard(true);
    let (status, refused) = t.max.post(&format!("{uri}/relaunch"), json!({})).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{refused}");
    assert_eq!(t.host.session(&shell).unwrap().state, HostedState::Ended);
}

#[tokio::test]
async fn a_developer_neither_starts_nor_relaunches_a_guarded_node() {
    let t = team().await;
    let posed = pose(&t.max, &t.canvas, json!({ "kind": "terminal" })).await;
    let (status, _) = start(&t.dana, &posed).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let shell = started(
        &t.max,
        &t.canvas,
        json!({ "kind": "agent", "folder": "/srv" }),
    )
    .await;
    let uri = format!("/ext/canvas/v1/nodes/{shell}");
    t.max.post(&format!("{uri}/terminate"), json!({})).await;
    let (status, _) = t.dana.post(&format!("{uri}/relaunch"), json!({})).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = start(&t.dana, &shell).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(t.host.session(&shell).unwrap().state, HostedState::Ended);
}
