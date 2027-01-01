//! The counter of the « Canvas » icon at the HTTP seam (CAN-7, design of
//! CAN-1, decision 12): the active nodes the caller started, in the accent
//! colour while one of them waits for someone; without an identity
//! extension, every active node.

mod common;

use std::sync::Arc;

use common::{start, user, Client, FakeHost};
use pdo_extension_kit::axum::http::StatusCode;
use pdo_extension_kit::serde_json::{self, json, Value};
use pdo_extension_kit::{Extension, HostedState};

async fn started(api: &Client, canvas: &str) -> String {
    let (status, node) = api
        .post(
            &format!("/ext/canvas/v1/canvases/{canvas}/nodes"),
            json!({}),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{node}");
    let id = node["id"].as_str().unwrap().to_string();
    let (status, node) = api
        .post(&format!("/ext/canvas/v1/nodes/{id}/start"), json!({}))
        .await;
    assert_eq!(status, StatusCode::OK, "{node}");
    id
}

async fn counter(api: &Client) -> Value {
    let (status, counter) = api.get("/ext/canvas/v1/counter").await;
    assert_eq!(status, StatusCode::OK, "{counter}");
    counter
}

#[tokio::test]
async fn the_icon_counts_the_active_nodes_the_caller_started() {
    let folder = tempfile::tempdir().unwrap();
    let host = Arc::new(FakeHost::default());
    let (extension, router) = start(folder.path(), host.clone());
    let api = Client::new(router);
    let ada = api.as_actor(user("ada"));
    let bob = api.as_actor(user("bob"));
    let canvas = ada.canvas("Cockpit", None).await;

    assert_eq!(counter(&ada).await["count"], 0);
    let first = started(&ada, &canvas).await;
    let second = started(&ada, &canvas).await;
    let theirs = started(&bob, &canvas).await;
    // Posed, not started: no session, no count.
    ada.post(
        &format!("/ext/canvas/v1/canvases/{canvas}/nodes"),
        json!({ "kind": "agent" }),
    )
    .await;

    assert_eq!(
        counter(&ada).await,
        json!({ "count": 2, "accent": false, "detail": "2 active nodes you started" })
    );
    assert_eq!(counter(&bob).await["count"], 1);

    // One of hers waits for someone: the accent; another's waiting does not.
    extension.on_event(&host.set_state(&theirs, HostedState::AwaitingUser, None));
    assert_eq!(counter(&ada).await["accent"], false);
    extension.on_event(&host.set_state(&first, HostedState::AwaitingUser, Some("Apply?")));
    assert_eq!(
        counter(&ada).await,
        json!({
            "count": 2,
            "accent": true,
            "detail": "2 active nodes you started, 1 awaiting you",
        })
    );

    // An ended node no longer counts.
    extension.on_event(&host.set_state(&second, HostedState::Ended, None));
    extension.on_event(&host.set_state(&first, HostedState::Ended, None));
    assert_eq!(
        counter(&ada).await,
        json!({ "count": 0, "accent": false, "detail": "No active node you started" })
    );
}

#[tokio::test]
async fn without_an_identity_extension_the_icon_counts_every_active_node() {
    let folder = tempfile::tempdir().unwrap();
    let host = Arc::new(FakeHost::default());
    let (extension, router) = start(folder.path(), host.clone());
    // No identity extension: the core names no caller (the local operator).
    let api = Client::new(router);
    let canvas = api.canvas("Cockpit", None).await;
    let other = api.canvas("Elsewhere", None).await;
    let one = started(&api, &canvas).await;
    started(&api, &other).await;
    started(&api, &other).await;

    extension.on_event(&host.set_state(&one, HostedState::AwaitingUser, None));
    assert_eq!(
        counter(&api).await,
        json!({ "count": 3, "accent": true, "detail": "3 active nodes, 1 awaiting someone" })
    );
}

#[test]
fn the_page_declares_where_its_counter_is_read() {
    let ui = pdo_ext_canvas::Canvas::new()
        .ui()
        .expect("canvas has a page");
    let page = serde_json::to_value(&ui.contributions[0]).unwrap();
    assert_eq!(page["location"], "topbar/end");
    assert_eq!(page["counter"], "/ext/canvas/v1/counter");
}
