//! « Send to node » at the HTTP seam (CAN-8): the Agent nodes a selection
//! may go to (every readable Canvas's active ones), and the send itself: the
//! PNG kept in the extension's data folder, a line giving its absolute path
//! laid in the node's input without Enter, or the command that fetches it for
//! a node that does not work on the machine; a refusal of the core
//! (`session` × `type`) leaves nothing.

mod common;

use common::{client, user, Client, FakeHost, Role};
use pdo_extension_kit::axum::http::{Method, StatusCode};
use pdo_extension_kit::serde_json::{self, json, Value};
use pdo_extension_kit::HostedState;

/// The 8 bytes every PNG starts with, then a few more.
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR-selection";

async fn agent(api: &Client, canvas: &str, name: &str, start: bool) -> String {
    let (status, node) = api
        .post(
            &format!("/ext/canvas/v1/canvases/{canvas}/nodes"),
            json!({ "kind": "agent", "name": name }),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{node}");
    let id = node["id"].as_str().unwrap().to_string();
    if start {
        let (status, started) = api
            .post(&format!("/ext/canvas/v1/nodes/{id}/start"), json!({}))
            .await;
        assert_eq!(status, StatusCode::OK, "{started}");
    }
    id
}

async fn send(api: &Client, node: &str, bytes: &[u8]) -> (StatusCode, Value) {
    let (status, body, _) = api
        .raw(
            Method::POST,
            &format!("/ext/canvas/v1/nodes/{node}/send?name=selection"),
            Some("image/png"),
            bytes.to_vec(),
        )
        .await;
    (status, serde_json::from_slice(&body).unwrap_or(Value::Null))
}

fn names(list: &Value) -> Vec<(String, String)> {
    list.as_array()
        .unwrap()
        .iter()
        .map(|t| {
            (
                t["name"].as_str().unwrap().to_string(),
                t["canvas_name"].as_str().unwrap().to_string(),
            )
        })
        .collect()
}

#[tokio::test]
async fn the_targets_are_the_active_agents_of_every_readable_canvas() {
    let folder = tempfile::tempdir().unwrap();
    let (api, host) = client(folder.path());
    let cockpit = api.canvas("Agent cockpit", Some("prj-1")).await;
    let revamp = api.canvas("Sign-up revamp", Some("prj-2")).await;
    let secret = api.canvas("Secret", Some("prj-3")).await;
    agent(&api, &cockpit, "Infra agent", true).await;
    agent(&api, &cockpit, "Not started", false).await;
    let ended = agent(&api, &cockpit, "Ended", true).await;
    host.set_state(&ended, HostedState::Ended, None);
    let waiting = agent(&api, &revamp, "DB migration", true).await;
    host.set_state(&waiting, HostedState::AwaitingUser, Some("Apply?"));
    agent(&api, &secret, "Hidden", true).await;
    let aside = agent(&api, &revamp, "Set aside", true).await;
    host.set_aside(&aside, "Which one?");
    // A Canvas in the Trash: its nodes are out of reach of « Go to node ».
    let trashed = api.canvas("Old", Some("prj-1")).await;
    agent(&api, &trashed, "Gone", true).await;
    api.post(
        &format!("/ext/canvas/v1/canvases/{trashed}/trash"),
        json!({}),
    )
    .await;

    let camille = api.as_actor(user("camille"));
    host.member(&user("camille"), "prj-1", Role::Reader);
    host.member(&user("camille"), "prj-2", Role::Developer);
    let (status, targets) = camille.get("/ext/canvas/v1/send-targets").await;
    assert_eq!(status, StatusCode::OK, "{targets}");
    assert_eq!(
        names(&targets),
        [
            ("Infra agent".into(), "Agent cockpit".into()),
            ("DB migration".into(), "Sign-up revamp".into()),
        ]
    );
    let first = &targets[0];
    assert_eq!(first["kind"], "agent");
    assert_eq!(first["state"], "running");
    assert_eq!(first["canvas_id"], cockpit.as_str());
    assert_eq!(targets[1]["state"], "awaiting_user");
}

#[tokio::test]
async fn a_send_keeps_the_png_and_lays_its_path_in_the_prompt_without_enter() {
    let folder = tempfile::tempdir().unwrap();
    let (api, host) = client(folder.path());
    let canvas = api.canvas("Agent cockpit", None).await;
    let node = agent(&api, &canvas, "Infra agent", true).await;

    let (status, sent) = send(&api, &node, PNG).await;
    assert_eq!(status, StatusCode::OK, "{sent}");
    let path = sent["path"].as_str().unwrap();
    assert!(std::path::Path::new(path).is_absolute(), "{path}");
    assert!(
        path.starts_with(folder.path().join("sends").to_str().unwrap()),
        "{path} in the data folder"
    );
    assert!(path.ends_with(".png"), "{path}");
    let name = std::path::Path::new(path)
        .file_name()
        .unwrap()
        .to_string_lossy();
    assert!(name.starts_with("selection-"), "{name}");
    assert_eq!(std::fs::read(path).unwrap(), PNG);
    assert_eq!(sent["node"]["id"], node.as_str());
    assert_eq!(sent["node"]["name"], "Infra agent");

    // One line, its path, and no Enter: the person completes it.
    let typed = host.typed(&node);
    assert_eq!(typed.len(), 1);
    assert_eq!(typed[0].1, format!("{path} "));
    assert!(!typed[0].1.contains('\n') && !typed[0].1.contains('\r'));

    // Two sends, two files.
    let (_, again) = send(&api, &node, PNG).await;
    assert_ne!(again["path"], sent["path"]);
}

#[tokio::test]
async fn a_path_with_a_space_is_quoted_as_a_terminal_drop_does() {
    let parent = tempfile::tempdir().unwrap();
    let folder = parent.path().join("my data");
    std::fs::create_dir_all(&folder).unwrap();
    let (api, host) = client(&folder);
    let canvas = api.canvas("Agent cockpit", None).await;
    let node = agent(&api, &canvas, "Infra agent", true).await;

    let (status, sent) = send(&api, &node, PNG).await;
    assert_eq!(status, StatusCode::OK, "{sent}");
    let path = sent["path"].as_str().unwrap();
    assert_eq!(host.typed(&node)[0].1, format!("'{path}' "));
}

#[tokio::test]
async fn a_refused_send_lays_nothing_and_keeps_no_file() {
    let folder = tempfile::tempdir().unwrap();
    let (api, host) = client(folder.path());
    let canvas = api.canvas("Agent cockpit", Some("prj-1")).await;
    let node = agent(&api, &canvas, "Infra agent", true).await;
    host.member(&user("camille"), "prj-1", Role::Reader);
    let camille = api.as_actor(user("camille"));
    // A Reader sees the node in the list, and may not type in its session.
    let (_, targets) = camille.get("/ext/canvas/v1/send-targets").await;
    assert_eq!(targets.as_array().unwrap().len(), 1);

    let (status, refused) = send(&camille, &node, PNG).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
    assert_eq!(refused["error"], "operation_refused");
    assert!(host.typed(&node).is_empty());
    assert_no_file(folder.path());

    // Who may not read the Canvas learns nothing of the node.
    host.member(&user("dana"), "prj-2", Role::Maintainer);
    let (status, _) = send(&api.as_actor(user("dana")), &node, PNG).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert!(host.typed(&node).is_empty());
    assert_no_file(folder.path());
}

fn assert_no_file(folder: &std::path::Path) {
    let sends = folder.join("sends");
    let inside = |folder: &std::path::Path| -> Vec<std::path::PathBuf> {
        std::fs::read_dir(folder)
            .map(|d| d.flatten().map(|e| e.path()).collect())
            .unwrap_or_default()
    };
    let left: Vec<_> = inside(&sends)
        .iter()
        .flat_map(|node| inside(node))
        .collect();
    assert!(left.is_empty(), "{left:?} left in {}", sends.display());
}

#[tokio::test]
async fn only_a_running_agent_takes_an_image() {
    let folder = tempfile::tempdir().unwrap();
    let (api, host) = client(folder.path());
    let canvas = api.canvas("Agent cockpit", None).await;
    let posed = agent(&api, &canvas, "Posed", false).await;
    let (status, refused) = send(&api, &posed, PNG).await;
    assert_eq!(status, StatusCode::CONFLICT, "{refused}");
    assert!(refused["message"].as_str().unwrap().contains("Posed"));

    let ended = agent(&api, &canvas, "Ended", true).await;
    host.set_state(&ended, HostedState::Ended, None);
    let (status, _) = send(&api, &ended, PNG).await;
    assert_eq!(status, StatusCode::CONFLICT);

    // Set aside, it holds no terminal to lay it in.
    let aside = agent(&api, &canvas, "Aside", true).await;
    host.set_aside(&aside, "Which one?");
    let (status, refused) = send(&api, &aside, PNG).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert!(
        refused["message"].as_str().unwrap().contains("set aside"),
        "{refused}"
    );

    let (status, _) = send(&api, "nope", PNG).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // A Canvas in the Trash: out of the list, out of reach.
    let old = api.canvas("Old", None).await;
    let gone = agent(&api, &old, "Gone", true).await;
    api.post(&format!("/ext/canvas/v1/canvases/{old}/trash"), json!({}))
        .await;
    let (status, _) = send(&api, &gone, PNG).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert!(host.typed(&gone).is_empty());
    for key in [&posed, &ended, &aside] {
        assert!(host.typed(key).is_empty());
    }
    assert_no_file(folder.path());
}

#[tokio::test]
async fn a_send_takes_an_image_only() {
    let folder = tempfile::tempdir().unwrap();
    let (api, host) = client(folder.path());
    let canvas = api.canvas("Agent cockpit", None).await;
    let node = agent(&api, &canvas, "Infra agent", true).await;

    let (status, _) = send(&api, &node, b"#!/bin/sh\nrm -rf /\n").await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = send(&api, &node, b"").await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(host.typed(&node).is_empty());

    // A JPEG keeps its own extension.
    let jpeg = b"\xff\xd8\xff\xe0\0\x10JFIF\0";
    let (status, sent) = send(&api, &node, jpeg).await;
    assert_eq!(status, StatusCode::OK, "{sent}");
    assert!(sent["path"].as_str().unwrap().ends_with(".jpg"));

    // The name given is only a stem: no folder escapes the data folder.
    let (status, body, _) = api
        .raw(
            Method::POST,
            &format!("/ext/canvas/v1/nodes/{node}/send?name=..%2F..%2Fetc%2Fpasswd"),
            Some("image/png"),
            PNG.to_vec(),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let sent: Value = serde_json::from_slice(&body).unwrap();
    let path = std::path::PathBuf::from(sent["path"].as_str().unwrap());
    assert_eq!(
        path.parent().unwrap(),
        folder.path().join("sends").join(&node)
    );
}

#[tokio::test]
async fn a_send_is_no_change_of_the_canvas() {
    let folder = tempfile::tempdir().unwrap();
    let (api, host): (Client, std::sync::Arc<FakeHost>) = client(folder.path());
    let canvas = api.canvas("Agent cockpit", None).await;
    let node = agent(&api, &canvas, "Infra agent", true).await;
    let (_, before) = api.get(&format!("/ext/canvas/v1/canvases/{canvas}")).await;
    host.clear();
    let (status, _) = send(&api, &node, PNG).await;
    assert_eq!(status, StatusCode::OK);
    let (_, after) = api.get(&format!("/ext/canvas/v1/canvases/{canvas}")).await;
    assert_eq!(before["scene_version"], after["scene_version"]);
    assert!(
        host.published_names().is_empty(),
        "{:?}",
        host.published_names()
    );
}

#[tokio::test]
async fn a_node_away_from_the_machine_gets_the_command_that_fetches_the_image() {
    let folder = tempfile::tempdir().unwrap();
    let (api, host) = client(folder.path());
    host.refuse_paths(true);
    host.repository("prj-1", "/code/app");
    for project in [Some("prj-1"), None] {
        let canvas = api.canvas("Sketch", project).await;
        let node = agent(&api, &canvas, "Sketch to spec", true).await;
        let (status, sent) = send(&api, &node, PNG).await;
        assert_eq!(status, StatusCode::OK, "{sent}");
        assert_eq!(sent["path"], Value::Null, "no path of the machine");
        let file = sent["file"].as_str().unwrap();
        assert!(file.starts_with("selection-") && file.ends_with(".png"));
        assert_eq!(
            host.typed(&node)[0].1,
            format!("[image: `pdo ext canvas image {file} --node {node} > /tmp/{file}`] ")
        );

        // What the command reads: the image as it was sent.
        let uri = format!("/ext/canvas/v1/nodes/{node}/images/{file}");
        let (status, bytes, kind) = api.raw(Method::GET, &uri, None, Vec::new()).await;
        assert_eq!(
            (status, kind.as_deref()),
            (StatusCode::OK, Some("image/png"))
        );
        assert_eq!(bytes, PNG);
    }
}

#[tokio::test]
async fn an_image_is_read_by_who_reads_its_canvas_and_by_its_own_node_only() {
    let folder = tempfile::tempdir().unwrap();
    let (api, host) = client(folder.path());
    let canvas = api.canvas("Agent cockpit", Some("prj-1")).await;
    let node = agent(&api, &canvas, "Infra agent", true).await;
    let other = agent(&api, &canvas, "Other", true).await;
    let (_, sent) = send(&api, &node, PNG).await;
    let file = sent["file"].as_str().unwrap();
    let uri = |node: &str, file: &str| format!("/ext/canvas/v1/nodes/{node}/images/{file}");

    host.member(&user("dana"), "prj-2", Role::Maintainer);
    let (status, _) = api.as_actor(user("dana")).get(&uri(&node, file)).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    for missing in [
        uri(&other, file),
        uri(&node, "selection-nope.png"),
        uri(&node, "..%2F..%2Fcanvas.db"),
    ] {
        let (status, _) = api.get(&missing).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{missing}");
    }
}
