//! The Nodes de canvas at the HTTP seam (CAN-5): posed not started, started
//! by the core as Sessions hébergées in the right folder, terminated,
//! relaunched, configured; the named action of `canvas/machine` for a folder
//! of one's choice; their state followed from the core's events; what their
//! session reads first. Where the machine's folders are refused, how a node
//! waits and is set aside: `session_runs.rs`.

mod common;

use std::sync::Arc;

use common::{client, start, user, Client, FakeHost, Role, HOME};
use pdo_extension_kit::axum::http::{Method, StatusCode};
use pdo_extension_kit::serde_json::{json, Value};
use pdo_extension_kit::{
    Actor, Extension, HostedFolder, HostedKind, HostedState, SessionKind, SessionLaunch, SessionRef,
};

async fn pose(api: &Client, canvas: &str, body: Value) -> Value {
    let (status, node) = api
        .post(&format!("/ext/canvas/v1/canvases/{canvas}/nodes"), body)
        .await;
    assert_eq!(status, StatusCode::CREATED, "{node}");
    node
}

fn id(node: &Value) -> String {
    node["id"].as_str().unwrap().to_string()
}

#[tokio::test]
async fn a_node_is_posed_not_started_and_numbered() {
    let folder = tempfile::tempdir().unwrap();
    let (api, _) = client(folder.path());
    let canvas = api.canvas("Cockpit", None).await;

    let first = pose(&api, &canvas, json!({ "kind": "agent" })).await;
    assert_eq!(first["name"], "Agent 1");
    assert_eq!(first["kind"], "agent");
    assert_eq!(first["state"], "not_started");
    assert_eq!(first["session"], Value::Null);
    assert_eq!(first["folder"], Value::Null);
    assert_eq!(first["link"], format!("pdo-canvas-node:{}", id(&first)));
    let second = pose(&api, &canvas, json!({ "kind": "agent", "model": "opus" })).await;
    assert_eq!(second["name"], "Agent 2");
    assert_eq!(second["config"]["model"], "opus");
    // The kind may be left out.
    let third = pose(&api, &canvas, json!({})).await;
    assert_eq!(third["name"], "Agent 3");

    let (status, list) = api
        .get(&format!("/ext/canvas/v1/canvases/{canvas}/nodes"))
        .await;
    assert_eq!(status, StatusCode::OK);
    let names: Vec<&str> = list
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["Agent 1", "Agent 2", "Agent 3"]);

    for (kind, why) in [
        ("robot", "no node kind"),
        ("terminal", "no longer opens a terminal"),
    ] {
        let (status, invalid) = api
            .post(
                &format!("/ext/canvas/v1/canvases/{canvas}/nodes"),
                json!({ "kind": kind }),
            )
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{invalid}");
        assert!(
            invalid["message"].as_str().unwrap().contains(why),
            "{invalid}"
        );
    }
    let (status, _) = api
        .post(
            "/ext/canvas/v1/canvases/nope/nodes",
            json!({ "kind": "agent" }),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn starting_opens_a_hosted_session_in_the_projects_repository() {
    let folder = tempfile::tempdir().unwrap();
    let (api, host) = client(folder.path());
    host.repository("prj-1", "/code/app");
    let canvas = api.canvas("Cockpit", Some("prj-1")).await;
    let node = pose(&api, &canvas, json!({ "kind": "agent" })).await;

    // The form is sent with Start: its name and configuration apply first.
    let (status, started) = api
        .post(
            &format!("/ext/canvas/v1/nodes/{}/start", id(&node)),
            json!({ "name": "Infra", "harness": "claude", "effort": "high", "prompt": "Check the drift" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{started}");
    assert_eq!(started["name"], "Infra");
    assert_eq!(started["state"], "running");
    assert_eq!(started["session"]["cwd"], "/code/app");
    assert!(started["session"]["id"]
        .as_str()
        .unwrap()
        .ends_with("-__session__-iter-1"));
    assert!(started["session"]["run_id"].is_string());
    assert_eq!(
        started["place"],
        json!({ "kind": "folder", "path": "/code/app" })
    );

    let (actor, open) = host.opened().pop().unwrap();
    assert_eq!(actor, Actor::LocalOperator);
    assert_eq!(open.key, id(&node));
    assert_eq!(open.kind, HostedKind::Agent);
    assert_eq!(open.folder, HostedFolder::Unset, "the core's default");
    // People know it by its node and its canvas.
    assert_eq!(open.title.as_deref(), Some("Infra"));
    let origin = open.origin.unwrap();
    assert_eq!(
        (origin.kind.as_str(), origin.name.as_deref()),
        ("Canvas", Some("Cockpit"))
    );
    assert_eq!(
        origin.link.as_deref(),
        Some(format!("#/ext/canvas/topbar/end/{canvas}").as_str())
    );
    assert_eq!(open.project.as_deref(), Some("prj-1"));
    assert_eq!(open.config.harness.as_deref(), Some("claude"));
    assert_eq!(open.config.effort.as_deref(), Some("high"));
    assert_eq!(open.config.prompt.as_deref(), Some("Check the drift"));

    // Started: it does not start twice, and its folder no longer changes.
    let (status, _) = api
        .post(
            &format!("/ext/canvas/v1/nodes/{}/start", id(&node)),
            json!({}),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (status, _) = api
        .patch(
            &format!("/ext/canvas/v1/nodes/{}", id(&node)),
            json!({ "folder": "/tmp" }),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
}

#[tokio::test]
async fn without_a_repository_a_node_starts_in_the_home() {
    let folder = tempfile::tempdir().unwrap();
    let (api, host) = client(folder.path());
    let loose = api.canvas("Scratchpad", None).await;
    let bare = api.canvas("Bare", Some("prj-bare")).await;
    for canvas in [loose, bare] {
        let node = pose(&api, &canvas, json!({})).await;
        let (status, started) = api
            .post(
                &format!("/ext/canvas/v1/nodes/{}/start", id(&node)),
                json!({}),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{started}");
        assert_eq!(started["session"]["cwd"], HOME);
        assert_eq!(host.opened().last().unwrap().1.kind, HostedKind::Agent);
    }
}

#[tokio::test]
async fn terminated_a_node_stays_and_relaunches_on_its_new_configuration() {
    let folder = tempfile::tempdir().unwrap();
    let (api, host) = client(folder.path());
    let canvas = api.canvas("Cockpit", None).await;
    let node = pose(&api, &canvas, json!({ "kind": "agent", "model": "sonnet" })).await;
    let uri = format!("/ext/canvas/v1/nodes/{}", id(&node));
    let (status, _) = api.post(&format!("{uri}/relaunch"), json!({})).await;
    assert_eq!(
        status,
        StatusCode::CONFLICT,
        "nothing to relaunch before a start"
    );
    let (status, _) = api.post(&format!("{uri}/terminate"), json!({})).await;
    assert_eq!(
        status,
        StatusCode::CONFLICT,
        "nothing to terminate before a start"
    );
    api.post(&format!("{uri}/start"), json!({})).await;

    // Configured while it runs: the core holds it for the next relaunch.
    let (status, changed) = api
        .patch(&uri, json!({ "model": "opus", "effort": "max" }))
        .await;
    assert_eq!(status, StatusCode::OK, "{changed}");
    assert_eq!(changed["config"]["model"], "opus");
    assert_eq!(changed["config"]["effort"], "max");
    let held = host.session(&id(&node)).unwrap();
    assert_eq!(held.config.model.as_deref(), Some("opus"));
    assert_eq!(held.state, HostedState::Running);

    let (status, ended) = api.post(&format!("{uri}/terminate"), json!({})).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(ended["state"], "ended");
    assert_eq!(ended["session"]["end_reason"], "terminated");
    let (_, list) = api
        .get(&format!("/ext/canvas/v1/canvases/{canvas}/nodes"))
        .await;
    assert_eq!(list.as_array().unwrap().len(), 1, "an ended node stays");

    let bob = user("bob");
    let (status, relaunched) = api
        .as_actor(bob.clone())
        .post(&format!("{uri}/relaunch"), json!({}))
        .await;
    assert_eq!(status, StatusCode::OK, "{relaunched}");
    assert_eq!(relaunched["state"], "running");
    assert_eq!(host.session(&id(&node)).unwrap().started_by, Some(bob));
    // Start on an ended node relaunches it too.
    api.post(&format!("{uri}/terminate"), json!({})).await;
    let (status, again) = api.post(&format!("{uri}/start"), json!({})).await;
    assert_eq!(
        (status, again["state"].as_str()),
        (StatusCode::OK, Some("running"))
    );
}

#[tokio::test]
async fn a_developer_starts_agents_in_the_default_folder_only() {
    let folder = tempfile::tempdir().unwrap();
    let (api, host) = client(folder.path());
    host.repository("prj-1", "/code/app");
    let canvas = api.canvas("Cockpit", Some("prj-1")).await;
    let dev = user("dana");
    host.member(&dev, "prj-1", Role::Developer);
    let maintainer = user("max");
    host.member(&maintainer, "prj-1", Role::Maintainer);
    let dev_api = api.as_actor(dev);
    let max_api = api.as_actor(maintainer);

    let (_, seen) = dev_api
        .get(&format!("/ext/canvas/v1/canvases/{canvas}"))
        .await;
    assert_eq!(seen["rights"]["write"], true);
    assert_eq!(seen["rights"]["choose_folder"], false);
    let (_, seen) = max_api
        .get(&format!("/ext/canvas/v1/canvases/{canvas}"))
        .await;
    assert_eq!(seen["rights"]["choose_folder"], true);

    let nodes = format!("/ext/canvas/v1/canvases/{canvas}/nodes");
    let (status, refused) = dev_api.post(&nodes, json!({ "folder": "/etc" })).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
    assert_eq!(refused["error"], "operation_refused");
    // A Developer's agent, in the default folder.
    let agent = pose(&dev_api, &canvas, json!({ "kind": "agent" })).await;
    let (status, started) = dev_api
        .post(
            &format!("/ext/canvas/v1/nodes/{}/start", id(&agent)),
            json!({}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{started}");
    assert_eq!(started["session"]["cwd"], "/code/app");
    // Nor at Start: the form's folder is refused, nothing opens.
    let other = pose(&dev_api, &canvas, json!({ "kind": "agent" })).await;
    let opened = host.opened().len();
    let (status, _) = dev_api
        .post(
            &format!("/ext/canvas/v1/nodes/{}/start", id(&other)),
            json!({ "folder": "/etc" }),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(host.opened().len(), opened);

    // A Maintainer's node in a folder of their choice; a Developer may
    // neither start nor relaunch it.
    let ops = pose(&max_api, &canvas, json!({ "folder": "/srv" })).await;
    let (status, _) = dev_api
        .post(
            &format!("/ext/canvas/v1/nodes/{}/start", id(&ops)),
            json!({}),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, started) = max_api
        .post(
            &format!("/ext/canvas/v1/nodes/{}/start", id(&ops)),
            json!({}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{started}");
    assert_eq!(started["session"]["cwd"], "/srv");
    max_api
        .post(
            &format!("/ext/canvas/v1/nodes/{}/terminate", id(&ops)),
            json!({}),
        )
        .await;
    let (status, _) = dev_api
        .post(
            &format!("/ext/canvas/v1/nodes/{}/relaunch", id(&ops)),
            json!({}),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn a_reader_sees_the_nodes_and_touches_none() {
    let folder = tempfile::tempdir().unwrap();
    let (api, host) = client(folder.path());
    let canvas = api.canvas("Cockpit", Some("prj-1")).await;
    let node = pose(&api, &canvas, json!({ "kind": "agent" })).await;
    let reader = user("rita");
    host.member(&reader, "prj-1", Role::Reader);
    let reader = api.as_actor(reader);
    let (status, list) = reader
        .get(&format!("/ext/canvas/v1/canvases/{canvas}/nodes"))
        .await;
    assert_eq!(
        (status, list.as_array().unwrap().len()),
        (StatusCode::OK, 1)
    );
    for (status, _) in [
        reader
            .post(
                &format!("/ext/canvas/v1/canvases/{canvas}/nodes"),
                json!({}),
            )
            .await,
        reader
            .post(
                &format!("/ext/canvas/v1/nodes/{}/start", id(&node)),
                json!({}),
            )
            .await,
        reader
            .patch(
                &format!("/ext/canvas/v1/nodes/{}", id(&node)),
                json!({ "name": "x" }),
            )
            .await,
    ] {
        assert_eq!(status, StatusCode::FORBIDDEN);
    }
    let outsider = user("olga");
    host.member(&outsider, "prj-2", Role::Maintainer);
    let (status, _) = api
        .as_actor(outsider)
        .get(&format!("/ext/canvas/v1/nodes/{}", id(&node)))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn the_state_of_a_node_follows_its_session_and_the_lists_count_them() {
    let folder = tempfile::tempdir().unwrap();
    let host = Arc::new(FakeHost::default());
    let (extension, router) = start(folder.path(), host.clone());
    let api = Client::new(router);
    let canvas = api.canvas("Cockpit", None).await;
    let node = pose(&api, &canvas, json!({ "kind": "agent" })).await;
    api.post(
        &format!("/ext/canvas/v1/nodes/{}/start", id(&node)),
        json!({}),
    )
    .await;
    host.clear();

    let event = host.set_state(
        &id(&node),
        HostedState::AwaitingUser,
        Some("Apply the plan?"),
    );
    extension.on_event(&event);
    let (_, seen) = api
        .get(&format!("/ext/canvas/v1/nodes/{}", id(&node)))
        .await;
    assert_eq!(seen["state"], "awaiting_user");
    assert_eq!(seen["session"]["wait_message"], "Apply the plan?");
    assert_eq!(host.published_names(), ["node_changed"]);
    let published = &host.published()[0];
    assert_eq!(published["payload"]["node"]["state"], "awaiting_user");

    let (_, list) = api.get("/ext/canvas/v1/canvases").await;
    assert_eq!(list[0]["nodes"], json!({ "active": 1, "awaiting": 1 }));

    // Another extension's session, or a key no node has: nothing.
    host.clear();
    let mut foreign = event.clone();
    foreign["session"]["extension"] = json!("other");
    extension.on_event(&foreign);
    extension.on_event(&json!({ "type": "something_else" }));
    assert!(host.published().is_empty());

    let event = host.set_state(&id(&node), HostedState::Ended, None);
    extension.on_event(&event);
    let (_, list) = api.get("/ext/canvas/v1/canvases").await;
    assert_eq!(list[0]["nodes"], json!({ "active": 0, "awaiting": 0 }));
}

#[tokio::test]
async fn a_restarted_daemon_keeps_its_nodes_and_ends_none() {
    let folder = tempfile::tempdir().unwrap();
    let host = Arc::new(FakeHost::default());
    let (_, router) = start(folder.path(), host.clone());
    let api = Client::new(router);
    let canvas = api.canvas("Cockpit", None).await;
    let node = pose(&api, &canvas, json!({ "kind": "agent", "name": "Infra" })).await;
    api.post(
        &format!("/ext/canvas/v1/nodes/{}/start", id(&node)),
        json!({}),
    )
    .await;

    // The same data folder and the same core: the node is there, running.
    let (_, router) = start(folder.path(), host.clone());
    let again = Client::new(router);
    let (_, seen) = again
        .get(&format!("/ext/canvas/v1/nodes/{}", id(&node)))
        .await;
    assert_eq!(seen["name"], "Infra");
    assert_eq!(seen["state"], "running");
    assert_eq!(
        host.session(&id(&node)).unwrap().state,
        HostedState::Running
    );
}

#[tokio::test]
async fn a_nodes_session_knows_its_canvas_and_reads_how_to_see_it() {
    let folder = tempfile::tempdir().unwrap();
    let host = Arc::new(FakeHost::default());
    let (extension, router) = start(folder.path(), host.clone());
    let api = Client::new(router);
    host.project("prj-1", "Infra");
    let canvas = api.canvas("Cockpit", Some("prj-1")).await;
    let node = pose(
        &api,
        &canvas,
        json!({ "kind": "agent", "name": "Infra agent" }),
    )
    .await;

    let launch = |extension_id: &str, key: &str| {
        SessionLaunch::new(
            SessionRef::new("pdo-hosted-1", SessionKind::Hosted).hosted_by(extension_id, key),
        )
    };
    let env = extension.session_env(&launch("canvas", &id(&node)));
    assert_eq!(env.get("PDO_CANVAS_NODE"), Some(&id(&node)));
    assert_eq!(env.get("PDO_CANVAS_ID"), Some(&canvas));
    let preamble = extension
        .session_preamble(&launch("canvas", &id(&node)))
        .unwrap();
    assert!(preamble.contains("« Infra agent »"), "{preamble}");
    assert!(preamble.contains("« Infra »"), "{preamble}");
    assert!(preamble.contains(&format!("id `{canvas}`")), "{preamble}");

    assert!(extension
        .session_env(&launch("other", &id(&node)))
        .is_empty());
    assert!(extension
        .session_preamble(&launch("canvas", "nope"))
        .is_none());
    let run = SessionLaunch::new(SessionRef::new("pdo-r-n", SessionKind::Node));
    assert!(extension.session_preamble(&run).is_none());
}

#[tokio::test]
async fn the_agent_of_a_node_finds_its_own() {
    let folder = tempfile::tempdir().unwrap();
    let (api, host) = client(folder.path());
    let canvas = api.canvas("Cockpit", None).await;
    let node = pose(&api, &canvas, json!({ "kind": "agent" })).await;
    let (_, started) = api
        .post(
            &format!("/ext/canvas/v1/nodes/{}/start", id(&node)),
            json!({}),
        )
        .await;
    let session = started["session"]["id"].as_str().unwrap();
    let _ = host;

    let run = started["session"]["run_id"].as_str().unwrap();

    // The core names it by its Run; an identity extension, `<user>@<session>`.
    for agent in [
        Actor::Agent {
            run_id: run.into(),
            node_id: "__session__".into(),
        },
        Actor::Identified {
            namespace: "iam".into(),
            id: format!("u-1@{session}"),
        },
    ] {
        let (status, mine) = api.as_actor(agent).get("/ext/canvas/v1/caller/node").await;
        assert_eq!(status, StatusCode::OK, "{mine}");
        assert_eq!(mine["id"], id(&node));
        assert_eq!(mine["canvas_id"], canvas);
    }
    let (status, _) = api.get("/ext/canvas/v1/caller/node").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_refused_start_changes_nothing_and_a_trashed_canvas_still_ends_its_nodes() {
    let folder = tempfile::tempdir().unwrap();
    let (api, host) = client(folder.path());
    let canvas = api.canvas("Cockpit", Some("prj-1")).await;
    let dev = user("dana");
    host.member(&dev, "prj-1", Role::Developer);
    let dev = api.as_actor(dev);

    // A Developer's Start with a folder of their choice: refused, the form not kept.
    let node = pose(&dev, &canvas, json!({ "kind": "agent" })).await;
    let uri = format!("/ext/canvas/v1/nodes/{}", id(&node));
    let (status, _) = dev
        .post(
            &format!("{uri}/start"),
            json!({ "name": "Renamed", "folder": "/etc" }),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (_, kept) = dev.get(&uri).await;
    assert_eq!(
        (kept["name"].as_str(), &kept["folder"]),
        (Some("Agent 1"), &Value::Null)
    );

    // A Maintainer's node in a chosen folder: a Developer may not rename it
    // (its Garde de pilotage), even sending its folder back unchanged; its
    // Maintainer may.
    let maintained = pose(&api, &canvas, json!({ "kind": "agent", "folder": "/srv" })).await;
    let maintained_uri = format!("/ext/canvas/v1/nodes/{}", id(&maintained));
    let (status, refused) = dev
        .patch(&maintained_uri, json!({ "name": "Ops", "folder": "/srv" }))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
    let (status, renamed) = api
        .patch(&maintained_uri, json!({ "name": "Ops", "folder": "/srv" }))
        .await;
    assert_eq!(status, StatusCode::OK, "{renamed}");

    // In the Trash, a running node is still terminated.
    api.post(&format!("{uri}/start"), json!({})).await;
    api.post(
        &format!("/ext/canvas/v1/canvases/{canvas}/trash"),
        json!({}),
    )
    .await;
    let (status, ended) = api.post(&format!("{uri}/terminate"), json!({})).await;
    assert_eq!(status, StatusCode::OK, "{ended}");
    assert_eq!(ended["state"], "ended");
}

/// The Element that shows `node` in a scene, at `version`.
fn node_element(id: &str, node: &Value, version: i64, deleted: bool) -> Value {
    let mut element = common::element(id, "embeddable", version, 1, "a0");
    element["link"] = node["link"].clone();
    element["isDeleted"] = json!(deleted);
    element
}

async fn save(api: &Client, canvas: &str, elements: Vec<Value>) {
    let (status, saved) = api
        .post(
            &format!("/ext/canvas/v1/canvases/{canvas}/scene"),
            json!({ "elements": elements }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{saved}");
}

async fn started(api: &Client, canvas: &str) -> Value {
    let node = pose(api, canvas, json!({})).await;
    let (status, node) = api
        .post(
            &format!("/ext/canvas/v1/nodes/{}/start", id(&node)),
            json!({}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{node}");
    node
}

#[tokio::test]
async fn deleting_the_element_of_a_node_ends_and_forgets_it_and_an_undo_brings_it_back_not_started()
{
    let folder = tempfile::tempdir().unwrap();
    let (api, host) = client(folder.path());
    let canvas = api.canvas("Cockpit", None).await;
    let node = started(&api, &canvas).await;
    let uri = format!("/ext/canvas/v1/nodes/{}", id(&node));
    api.patch(
        &uri,
        json!({ "name": "Infra", "prompt": "Check the drift" }),
    )
    .await;
    save(&api, &canvas, vec![node_element("e1", &node, 1, false)]).await;

    // A copy of its Element still shows it: the session goes on.
    save(&api, &canvas, vec![node_element("e2", &node, 1, false)]).await;
    save(&api, &canvas, vec![node_element("e2", &node, 2, true)]).await;
    let (_, kept) = api.get(&uri).await;
    assert_eq!(kept["state"], "running");

    // Its last Element deleted: its session is ended, and its record goes,
    // with the images sent to it.
    let png = b"\x89PNG\r\n\x1a\n".to_vec();
    api.send(Method::POST, &format!("{uri}/send"), None, png)
        .await;
    let sends = folder.path().join("sends").join(id(&node));
    assert!(sends.is_dir());
    host.clear();
    save(&api, &canvas, vec![node_element("e1", &node, 2, true)]).await;
    assert!(host.session(&id(&node)).is_none());
    assert_eq!(host.forgotten(), [id(&node)]);
    assert!(!sends.exists());
    assert!(host.published_names().contains(&"node_changed".to_string()));

    // Undone (Ctrl+Z): the Element is back, the node not started, as it was
    // configured; it starts anew.
    save(&api, &canvas, vec![node_element("e1", &node, 3, false)]).await;
    let (_, back) = api.get(&uri).await;
    assert_eq!(back["state"], "not_started");
    assert_eq!(back["name"], "Infra");
    assert_eq!(back["config"]["prompt"], "Check the drift");
    let (status, started) = api.post(&format!("{uri}/start"), json!({})).await;
    assert_eq!(status, StatusCode::OK, "{started}");
    assert_eq!(started["state"], "running");

    // An ended node, deleted: its record goes too.
    api.post(&format!("{uri}/terminate"), json!({})).await;
    save(&api, &canvas, vec![node_element("e1", &node, 4, true)]).await;
    assert!(host.session(&id(&node)).is_none());

    // A node not started, deleted: nothing to end.
    let idle = pose(&api, &canvas, json!({})).await;
    save(&api, &canvas, vec![node_element("e3", &idle, 1, false)]).await;
    save(&api, &canvas, vec![node_element("e3", &idle, 2, true)]).await;
    assert_eq!(host.forgotten().len(), 2);
}

#[tokio::test]
async fn purging_a_canvas_forgets_the_sessions_of_its_nodes() {
    let folder = tempfile::tempdir().unwrap();
    let (api, host) = client(folder.path());
    let canvas = api.canvas("Cockpit", None).await;
    let other = api.canvas("Other", None).await;
    let first = started(&api, &canvas).await;
    let second = started(&api, &canvas).await;
    pose(&api, &canvas, json!({})).await;
    let elsewhere = started(&api, &other).await;
    let uri = format!("/ext/canvas/v1/canvases/{canvas}");
    api.post(&format!("{uri}/trash"), json!({})).await;
    assert!(
        host.forgotten().is_empty(),
        "in the Trash, they may still come back"
    );

    // What the core will not forget keeps the Canvas.
    host.refuse_forgetting(true);
    let (status, refused) = api.delete(&uri).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
    assert_eq!(api.names("/ext/canvas/v1/trash").await, ["Cockpit"]);

    host.refuse_forgetting(false);
    let (status, _) = api.delete(&uri).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(host.forgotten(), [id(&first), id(&second)]);
    assert!(host.session(&id(&elsewhere)).is_some());
}

#[tokio::test]
async fn an_element_deleted_on_another_canvas_ends_no_node_of_this_one() {
    let folder = tempfile::tempdir().unwrap();
    let (api, _) = client(folder.path());
    let cockpit = api.canvas("Cockpit", None).await;
    let other = api.canvas("Other", None).await;
    let node = started(&api, &cockpit).await;
    save(&api, &other, vec![node_element("e1", &node, 1, false)]).await;
    save(&api, &other, vec![node_element("e1", &node, 2, true)]).await;
    let (_, kept) = api
        .get(&format!("/ext/canvas/v1/nodes/{}", id(&node)))
        .await;
    assert_eq!(kept["state"], "running");
}

#[tokio::test]
async fn trashing_a_canvas_terminates_its_active_nodes_and_restoring_brings_them_back_ended() {
    let folder = tempfile::tempdir().unwrap();
    let (api, _) = client(folder.path());
    let canvas = api.canvas("Cockpit", None).await;
    let agent = started(&api, &canvas).await;
    let second = started(&api, &canvas).await;
    let idle = pose(&api, &canvas, json!({ "kind": "agent" })).await;
    // A running node of another Canvas goes on.
    let other = api.canvas("Other", None).await;
    let elsewhere = started(&api, &other).await;

    let (status, trashed) = api
        .post(
            &format!("/ext/canvas/v1/canvases/{canvas}/trash"),
            json!({}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{trashed}");
    assert_eq!(trashed["nodes"]["active"], 0);
    let state = |node: Value| node["state"].as_str().unwrap().to_string();
    for node in [&agent, &second] {
        let (_, node) = api.get(&format!("/ext/canvas/v1/nodes/{}", id(node))).await;
        assert_eq!(state(node), "ended");
    }
    let (_, idle) = api
        .get(&format!("/ext/canvas/v1/nodes/{}", id(&idle)))
        .await;
    assert_eq!(state(idle), "not_started");
    let (_, elsewhere) = api
        .get(&format!("/ext/canvas/v1/nodes/{}", id(&elsewhere)))
        .await;
    assert_eq!(state(elsewhere), "running");

    let (status, _) = api
        .post(
            &format!("/ext/canvas/v1/canvases/{canvas}/restore"),
            json!({}),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (_, nodes) = api
        .get(&format!("/ext/canvas/v1/canvases/{canvas}/nodes"))
        .await;
    let states: Vec<&str> = nodes
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n["state"].as_str().unwrap())
        .collect();
    assert_eq!(states, ["ended", "ended", "not_started"]);
}

#[tokio::test]
async fn a_copy_is_a_new_node_not_started_of_the_same_configuration() {
    let folder = tempfile::tempdir().unwrap();
    let (api, host) = client(folder.path());
    let canvas = api.canvas("Cockpit", Some("prj-1")).await;
    let node = pose(
        &api,
        &canvas,
        json!({ "kind": "agent", "name": "Infra", "folder": "/srv/app", "harness": "claude",
                "model": "opus", "effort": "high", "prompt": "Check the drift" }),
    )
    .await;
    let (status, running) = api
        .post(
            &format!("/ext/canvas/v1/nodes/{}/start", id(&node)),
            json!({}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{running}");
    let opened = host.opened().len();

    // On another Canvas: a new node, not started, the same configuration.
    let other = api.canvas("Other", Some("prj-1")).await;
    let (status, copy) = api
        .post(
            &format!("/ext/canvas/v1/nodes/{}/copy", id(&node)),
            json!({ "canvas_id": other }),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{copy}");
    assert_ne!(copy["id"], node["id"]);
    assert_eq!(copy["canvas_id"], other.as_str());
    assert_eq!(copy["name"], "Infra (copy)");
    assert_eq!(copy["kind"], "agent");
    assert_eq!(copy["state"], "not_started");
    assert_eq!(copy["session"], Value::Null);
    assert_eq!(copy["folder"], "/srv/app");
    assert_eq!(copy["config"], running["config"]);
    assert_eq!(host.opened().len(), opened, "no session is opened");

    // On its own Canvas too.
    let (status, again) = api
        .post(
            &format!("/ext/canvas/v1/nodes/{}/copy", id(&copy)),
            json!({ "canvas_id": canvas }),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{again}");
    assert_eq!(again["name"], "Infra (copy) (copy)");

    // A Developer copies a node of the default folder, not one in a folder of
    // someone's choice.
    let dev = user("dana");
    host.member(&dev, "prj-1", Role::Developer);
    let dev = api.as_actor(dev);
    let plain = pose(&api, &canvas, json!({ "kind": "agent" })).await;
    let copy_of = |node: &Value| format!("/ext/canvas/v1/nodes/{}/copy", id(node));
    let (status, _) = dev
        .post(&copy_of(&plain), json!({ "canvas_id": canvas }))
        .await;
    assert_eq!(status, StatusCode::CREATED);
    let (status, _) = dev
        .post(&copy_of(&node), json!({ "canvas_id": canvas }))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let (status, _) = api
        .post(&copy_of(&plain), json!({ "canvas_id": "nope" }))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = api
        .post(
            "/ext/canvas/v1/nodes/nope/copy",
            json!({ "canvas_id": canvas }),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn only_deleting_a_shown_element_ends_a_node_not_changing_one_deleted_already() {
    let folder = tempfile::tempdir().unwrap();
    let (api, _) = client(folder.path());
    let canvas = api.canvas("Cockpit", None).await;
    let node = started(&api, &canvas).await;
    let uri = format!("/ext/canvas/v1/nodes/{}", id(&node));
    save(&api, &canvas, vec![node_element("e1", &node, 1, false)]).await;
    save(&api, &canvas, vec![node_element("e1", &node, 2, true)]).await;
    // Started again from the CLI, its Element still deleted: a later change
    // of that Element (an index fixed) ends nothing.
    let (status, _) = api.post(&format!("{uri}/start"), json!({})).await;
    assert_eq!(status, StatusCode::OK);
    save(&api, &canvas, vec![node_element("e1", &node, 3, true)]).await;
    let (_, kept) = api.get(&uri).await;
    assert_eq!(kept["state"], "running");
}

#[tokio::test]
async fn a_node_the_core_will_not_end_keeps_its_canvas_out_of_the_trash() {
    let folder = tempfile::tempdir().unwrap();
    let (api, host) = client(folder.path());
    let canvas = api.canvas("Cockpit", None).await;
    let node = started(&api, &canvas).await;
    host.refuse_termination(true);
    let (status, refused) = api
        .post(
            &format!("/ext/canvas/v1/canvases/{canvas}/trash"),
            json!({}),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
    let (_, kept) = api
        .get(&format!("/ext/canvas/v1/nodes/{}", id(&node)))
        .await;
    assert_eq!(kept["state"], "running");
    let (_, listed) = api.get(&format!("/ext/canvas/v1/canvases/{canvas}")).await;
    assert_eq!(listed["trashed_at"], Value::Null);
}
