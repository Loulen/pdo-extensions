//! A node is the Run of a session (ACD-723, ADR-0014), at the HTTP seam:
//! where it works when the Host refuses the folders of its machine (a copy of
//! a repository of the Projet, an empty folder), with no path shown; how it
//! waits for a place, is set aside and resumed.

mod common;

use std::sync::Arc;

use common::{client, start, user, Client, FakeHost, Role, PATH_REFUSED};
use pdo_extension_kit::axum::http::StatusCode;
use pdo_extension_kit::serde_json::{json, Value};
use pdo_extension_kit::{Extension, HostedFolder, HostedState};

async fn pose(api: &Client, canvas: &str, form: Value) -> String {
    let (status, node) = api
        .post(&format!("/ext/canvas/v1/canvases/{canvas}/nodes"), form)
        .await;
    assert_eq!(status, StatusCode::CREATED, "{node}");
    format!("/ext/canvas/v1/nodes/{}", node["id"].as_str().unwrap())
}

async fn started(api: &Client, node: &str, form: Value) -> Value {
    let (status, view) = api.post(&format!("{node}/start"), form).await;
    assert_eq!(status, StatusCode::OK, "{view}");
    view
}

fn key(view: &Value) -> String {
    view["id"].as_str().unwrap().to_string()
}

/// A Canvas of `prj-1`, whose repository is `/code/app`, on a Host that
/// refuses the folders of its machine.
async fn under_a_floor(folder: &std::path::Path) -> (Client, Arc<FakeHost>, String) {
    let (api, host) = client(folder);
    host.refuse_paths(true);
    host.repository("prj-1", "/code/app");
    let canvas = api.canvas("Sprint board", Some("prj-1")).await;
    (api, host, canvas)
}

#[tokio::test]
async fn a_node_works_in_its_own_copy_of_the_repository_chosen() {
    let folder = tempfile::tempdir().unwrap();
    let (api, host, canvas) = under_a_floor(folder.path()).await;

    // The Canvas says so to the form, and no folder is for anyone to choose.
    let (_, view) = api.get(&format!("/ext/canvas/v1/canvases/{canvas}")).await;
    assert_eq!(view["machine_folder_refused"], PATH_REFUSED);
    assert_eq!(view["rights"]["choose_folder"], false);
    assert_eq!(view["rights"]["refusals"]["choose_folder"], PATH_REFUSED);

    let node = pose(&api, &canvas, json!({})).await;
    let view = started(
        &api,
        &node,
        json!({ "repository": "/code/app", "branch": "origin/release", "prompt": "Spec it" }),
    )
    .await;
    assert_eq!(
        host.opened().pop().unwrap().1.folder,
        HostedFolder::copy_of("/code/app", Some("origin/release".into()))
    );
    assert_eq!(
        view["place"],
        json!({ "kind": "copy", "repository": "/code/app", "branch": "origin/release" })
    );
    // Its folder is on a Runner: no path of it is given.
    assert_eq!(view["session"]["cwd"], Value::Null);

    // Where it works is fixed once started.
    let (status, _) = api.patch(&node, json!({ "branch": "main" })).await;
    assert_eq!(status, StatusCode::CONFLICT);
}

#[tokio::test]
async fn by_default_a_node_copies_the_primary_repository_or_has_an_empty_folder() {
    let folder = tempfile::tempdir().unwrap();
    let (api, host, canvas) = under_a_floor(folder.path()).await;
    let loose = api.canvas("Scratchpad", None).await;
    let bare = api.canvas("Bare", Some("prj-bare")).await;
    let copy = json!({ "kind": "copy", "repository": null, "branch": null });
    let empty = json!({ "kind": "empty" });
    for (canvas, form, place) in [
        (&canvas, json!({}), &copy),
        (&canvas, json!({ "no_repository": true }), &empty),
        // No Projet, then a Projet without repository.
        (&loose, json!({}), &empty),
        (&bare, json!({}), &empty),
    ] {
        let node = pose(&api, canvas, json!({})).await;
        let view = started(&api, &node, form).await;
        assert_eq!(view["state"], "running");
        assert_eq!(&view["place"], place, "{view}");
        assert!(host.session(&key(&view)).unwrap().pilot_guard.is_none());
    }
}

#[tokio::test]
async fn a_folder_of_the_machine_is_refused_with_the_hosts_reason_and_none_is_shown() {
    let folder = tempfile::tempdir().unwrap();
    let (api, host) = client(folder.path());
    host.repository("prj-1", "/code/app");
    let canvas = api.canvas("Sprint board", Some("prj-1")).await;
    let chosen = pose(&api, &canvas, json!({ "folder": "/srv/secret" })).await;
    let running = pose(&api, &canvas, json!({ "folder": "/srv/secret" })).await;
    started(&api, &running, json!({})).await;

    host.refuse_paths(true);
    let nodes = format!("/ext/canvas/v1/canvases/{canvas}/nodes");
    let idle = pose(&api, &canvas, json!({})).await;
    for (status, refused) in [
        api.post(&nodes, json!({ "folder": "/srv" })).await,
        api.patch(&idle, json!({ "folder": "/srv" })).await,
        api.post(&format!("{idle}/start"), json!({ "folder": "/srv" }))
            .await,
    ] {
        assert_eq!(status, StatusCode::CONFLICT, "{refused}");
        assert_eq!(refused["message"], PATH_REFUSED);
    }
    // What was chosen before is no longer shown, posed or running.
    let (_, list) = api.get(&nodes).await;
    for shown in ["/srv", "/code/app"] {
        assert!(!list.to_string().contains(shown), "{shown} in {list}");
    }
    // The one posed starts in the new frame.
    let view = started(&api, &chosen, json!({})).await;
    assert_eq!(view["place"]["kind"], "copy");
}

#[tokio::test]
async fn where_a_folder_is_allowed_a_copy_is_still_a_choice() {
    let folder = tempfile::tempdir().unwrap();
    let (api, host) = client(folder.path());
    host.repository("prj-1", "/code/app");
    let canvas = api.canvas("Sprint board", Some("prj-1")).await;
    let (_, view) = api.get(&format!("/ext/canvas/v1/canvases/{canvas}")).await;
    assert_eq!(view["machine_folder_refused"], Value::Null);

    let node = pose(&api, &canvas, json!({ "folder": "/srv" })).await;
    // The last place chosen is kept.
    let (_, moved) = api.patch(&node, json!({ "branch": "release" })).await;
    assert_eq!(moved["folder"], Value::Null);
    assert_eq!(moved["place"]["kind"], "copy");
    let (_, back) = api.patch(&node, json!({ "folder": "/srv" })).await;
    assert_eq!(back["branch"], Value::Null);
    assert_eq!(back["place"], json!({ "kind": "folder", "path": "/srv" }));

    let (status, _) = api.patch(&node, json!({ "branch": "--exec=x" })).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn a_node_copied_to_another_project_takes_its_primary_repository() {
    let folder = tempfile::tempdir().unwrap();
    let (api, host, canvas) = under_a_floor(folder.path()).await;
    host.repository("prj-2", "/code/other");
    let form = json!({ "repository": "/code/app", "branch": "release" });
    let node = pose(&api, &canvas, form).await;
    let elsewhere = api.canvas("Other", Some("prj-2")).await;
    let copy = |canvas: String| {
        let (api, uri) = (api.clone(), format!("{node}/copy"));
        async move { api.post(&uri, json!({ "canvas_id": canvas })).await.1 }
    };
    assert_eq!(copy(canvas.clone()).await["branch"], "release");
    let moved = copy(elsewhere).await;
    assert_eq!(moved["repository"], Value::Null);
    assert_eq!(moved["branch"], Value::Null);
}

#[tokio::test]
async fn without_a_place_a_node_waits_says_why_and_may_be_cancelled() {
    let folder = tempfile::tempdir().unwrap();
    let host = Arc::new(FakeHost::default());
    let (extension, router) = start(folder.path(), host.clone());
    let api = Client::new(router);
    host.cap(1);
    let canvas = api.canvas("Sprint board", None).await;
    let first = pose(&api, &canvas, json!({})).await;
    started(&api, &first, json!({})).await;
    let second = pose(&api, &canvas, json!({})).await;
    let waiting = started(&api, &second, json!({})).await;
    assert_eq!(waiting["state"], "starting");
    assert_eq!(
        waiting["session"]["waiting"],
        json!({ "reason": "Every Runner that can carry it is full", "remedy": "Add a Runner" })
    );
    assert!(
        waiting["session"]["run_id"].is_string(),
        "its place in line"
    );

    // It starts by itself: the room of its Canvas learns it.
    host.clear();
    extension.on_event(&host.set_state(&key(&waiting), HostedState::Running, None));
    assert_eq!(host.published_names(), ["node_changed"]);
    let (_, running) = api.get(&second).await;
    assert_eq!(running["state"], "running");
    assert_eq!(running["session"]["waiting"], Value::Null);

    // Ended then relaunched with no place left, it waits again; cancelled, it
    // ends.
    api.post(&format!("{second}/terminate"), json!({})).await;
    let (status, again) = api.post(&format!("{second}/relaunch"), json!({})).await;
    assert_eq!(
        (status, again["state"].as_str()),
        (StatusCode::OK, Some("starting"))
    );
    let (_, cancelled) = api.post(&format!("{second}/terminate"), json!({})).await;
    assert_eq!(cancelled["state"], "ended");
}

#[tokio::test]
async fn a_node_set_aside_says_so_and_an_answer_resumes_it() {
    let folder = tempfile::tempdir().unwrap();
    let (api, host, canvas) = under_a_floor(folder.path()).await;
    let node = pose(&api, &canvas, json!({})).await;
    let resume = format!("{node}/resume");
    let (status, _) = api.post(&resume, json!({})).await;
    assert_eq!(status, StatusCode::CONFLICT, "nothing started");
    let view = started(&api, &node, json!({})).await;
    let (status, _) = api.post(&resume, json!({ "answer": "x" })).await;
    assert_eq!(status, StatusCode::CONFLICT, "not set aside");

    host.set_aside(&key(&view), "A place or a surface?");
    let (_, aside) = api.get(&node).await;
    assert_eq!(aside["state"], "awaiting_user");
    assert_eq!(aside["session"]["wait_message"], "A place or a surface?");
    assert_eq!(aside["session"]["set_aside"]["phase"], "set_aside");

    let ada = user("ada");
    host.member(&ada, "prj-1", Role::Developer);
    let (status, resumed) = api
        .as_actor(ada.clone())
        .post(&resume, json!({ "answer": " A surface \n" }))
        .await;
    assert_eq!(status, StatusCode::OK, "{resumed}");
    assert_eq!(resumed["state"], "running");
    assert_eq!(resumed["session"]["set_aside"], Value::Null);
    assert_eq!(
        host.resumed(&key(&view)),
        [(ada, Some("A surface".to_string()))]
    );

    // « Resume », without an answer; no Runner has a place: it waits.
    host.set_aside(&key(&view), "Which one?");
    host.cap(0);
    let (status, waiting) = api.post(&resume, json!({})).await;
    assert_eq!(status, StatusCode::OK, "{waiting}");
    assert_eq!(waiting["session"]["set_aside"]["phase"], "waiting");
    assert!(waiting["session"]["waiting"]["reason"].is_string());
    assert_eq!(host.resumed(&key(&view))[1].1, None);
}

#[tokio::test]
async fn who_may_not_draw_or_open_a_node_does_not_resume_it() {
    let folder = tempfile::tempdir().unwrap();
    let (api, host) = client(folder.path());
    let canvas = api.canvas("Sprint board", Some("prj-1")).await;
    let node = pose(&api, &canvas, json!({ "folder": "/srv" })).await;
    let view = started(&api, &node, json!({})).await;
    host.set_aside(&key(&view), "Apply?");
    for (name, role) in [("rita", Role::Reader), ("dana", Role::Developer)] {
        host.member(&user(name), "prj-1", role);
        let (status, _) = api
            .as_actor(user(name))
            .post(&format!("{node}/resume"), json!({ "answer": "yes" }))
            .await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{name}");
    }
    assert!(host.resumed(&key(&view)).is_empty());
}

#[tokio::test]
async fn relaunched_in_a_frame_no_longer_allowed_a_node_opens_anew_as_it_was_configured() {
    let folder = tempfile::tempdir().unwrap();
    let (api, host) = client(folder.path());
    host.repository("prj-1", "/code/app");
    let canvas = api.canvas("Sprint board", Some("prj-1")).await;
    let node = pose(&api, &canvas, json!({ "prompt": "Check the drift" })).await;
    let view = started(&api, &node, json!({})).await;
    api.post(&format!("{node}/terminate"), json!({})).await;
    let (_, same) = api.get(&node).await;
    assert_eq!(same["session"]["outdated"], false);

    host.refuse_paths(true);
    let (_, outdated) = api.get(&node).await;
    assert_eq!(outdated["session"]["outdated"], true);
    assert_eq!(outdated["session"]["stopped_by_update"], false);
    assert_eq!(outdated["place"]["kind"], "copy", "where it would work");
    let (status, anew) = api.post(&format!("{node}/relaunch"), json!({})).await;
    assert_eq!(status, StatusCode::OK, "{anew}");
    assert_eq!(anew["place"]["kind"], "copy");
    assert_eq!(anew["config"]["prompt"], "Check the drift");
    assert_eq!(host.forgotten(), [key(&view)]);

    // A copy is relaunched in place, its conversation kept.
    api.post(&format!("{node}/terminate"), json!({})).await;
    api.post(&format!("{node}/relaunch"), json!({})).await;
    assert_eq!(host.forgotten().len(), 1);
}
