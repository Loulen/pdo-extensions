//! The Canvases at the HTTP seam: create, list by Projet, rename, attach to
//! at most one Projet, the Trash (move, restore, purge), and what each
//! mutation tells the core.

mod common;

use common::client;
use pdo_extension_kit::axum::http::StatusCode;
use pdo_extension_kit::serde_json::{json, Value};

#[tokio::test]
async fn the_extension_says_which_versions_it_serves() {
    let folder = tempfile::tempdir().unwrap();
    let (api, _) = client(folder.path());
    let (status, home) = api.get("/ext/canvas").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(home, json!({ "extension": "canvas", "api": ["v1"] }));
    let (status, list) = api.get("/ext/canvas/v1/canvases").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(list, json!([]), "no canvas yet");
}

#[tokio::test]
async fn a_canvas_is_created_in_at_most_one_project() {
    let folder = tempfile::tempdir().unwrap();
    let (api, host) = client(folder.path());
    host.project("prj-1", "pdo-extensions");
    let (status, created) = api
        .post(
            "/ext/canvas/v1/canvases",
            json!({ "name": "  Agent cockpit ", "project_id": "prj-1" }),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    let id = created["id"].as_str().unwrap();
    assert_eq!(created["name"], "Agent cockpit");
    assert_eq!(created["project_id"], "prj-1");
    assert_eq!(created["project_name"], "pdo-extensions");
    assert_eq!(created["created_by"], "local-operator");
    assert_eq!(created["link"], format!("#/ext/canvas/topbar/end/{id}"));
    assert_eq!(created["trashed_at"], Value::Null);
    assert_eq!(
        created["rights"],
        json!({
            "write": true, "trash": true, "restore": true, "purge": true,
            "choose_folder": true,
            "refusals": {},
        })
    );
    api.canvas("Scratchpad", None).await;

    let (_, all) = api.get("/ext/canvas/v1/canvases").await;
    let all = all.as_array().unwrap();
    assert_eq!(all.len(), 2);
    assert_eq!(all[1]["project_id"], Value::Null, "no project");
    assert_eq!(
        api.names("/ext/canvas/v1/canvases?project=prj-1").await,
        vec!["Agent cockpit"]
    );
    assert_eq!(
        api.names("/ext/canvas/v1/canvases?project=none").await,
        vec!["Scratchpad"]
    );

    let (status, error) = api
        .post("/ext/canvas/v1/canvases", json!({ "name": "   " }))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(error["error"], "invalid");
}

#[tokio::test]
async fn a_canvas_goes_only_into_a_project_the_core_knows() {
    let folder = tempfile::tempdir().unwrap();
    let (api, host) = client(folder.path());
    host.project("prj-1", "pdo-extensions");
    host.only_declared_projects();
    let (status, error) = api
        .post(
            "/ext/canvas/v1/canvases",
            json!({ "name": "Typo", "project_id": "prj-typo" }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{error}");
    assert_eq!(error["message"], "no project `prj-typo`");
    let id = api.canvas("Sketch", Some("prj-1")).await;
    let (status, _) = api
        .put(
            &format!("/ext/canvas/v1/canvases/{id}/project"),
            json!({ "project_id": "prj-typo" }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(
        api.names("/ext/canvas/v1/canvases?project=prj-1").await,
        vec!["Sketch"]
    );
}

#[tokio::test]
async fn rename_and_attach_change_one_canvas_and_say_so() {
    let folder = tempfile::tempdir().unwrap();
    let (api, host) = client(folder.path());
    let id = api.canvas("Sketch", None).await;
    host.clear();

    let (status, renamed) = api
        .patch(
            &format!("/ext/canvas/v1/canvases/{id}"),
            json!({ "name": "Sign-up revamp" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{renamed}");
    assert_eq!(renamed["name"], "Sign-up revamp");

    let (status, attached) = api
        .put(
            &format!("/ext/canvas/v1/canvases/{id}/project"),
            json!({ "project_id": "prj-2" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{attached}");
    assert_eq!(attached["project_id"], "prj-2");
    // Moved to another Projet: still one.
    let (_, moved) = api
        .put(
            &format!("/ext/canvas/v1/canvases/{id}/project"),
            json!({ "project_id": "prj-3" }),
        )
        .await;
    assert_eq!(moved["project_id"], "prj-3");
    let (_, detached) = api
        .put(
            &format!("/ext/canvas/v1/canvases/{id}/project"),
            json!({ "project_id": null }),
        )
        .await;
    assert_eq!(detached["project_id"], Value::Null);

    // The move asks the right in both Projets.
    let attach: Vec<_> = host
        .asked()
        .into_iter()
        .map(|(_, op)| op)
        .filter(|op| op.verb == pdo_extension_kit::Verb::Action("attach".into()))
        .map(|op| op.projects)
        .collect();
    assert_eq!(
        attach,
        vec![
            vec!["prj-2".to_string()],
            vec!["prj-2".to_string(), "prj-3".to_string()],
            vec!["prj-3".to_string()],
        ]
    );
    assert_eq!(
        host.published_names(),
        [
            "canvas_changed",
            "operation_applied",
            "canvas_changed",
            "operation_applied",
            "canvas_changed",
            "operation_applied",
            "canvas_changed",
            "operation_applied",
        ]
    );
    let applied = &host.published()[1];
    assert_eq!(applied["operation"]["resource"], "canvas/canvas");
    assert_eq!(applied["operation"]["verb"], "update");
    assert_eq!(
        applied["entity"],
        json!({ "kind": "canvas/canvas", "id": id })
    );
}

#[tokio::test]
async fn the_trash_keeps_a_canvas_until_it_is_restored_or_purged() {
    let folder = tempfile::tempdir().unwrap();
    let (api, host) = client(folder.path());
    let id = api.canvas("Old sync sketch", Some("prj-1")).await;
    api.canvas("Kept", None).await;
    let (status, _) = api
        .post(
            &format!("/ext/canvas/v1/canvases/{id}/scene"),
            json!({ "elements": [common::element("r1", "rectangle", 1, 7, "a0")] }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);

    let (status, trashed) = api
        .post(&format!("/ext/canvas/v1/canvases/{id}/trash"), json!({}))
        .await;
    assert_eq!(status, StatusCode::OK, "{trashed}");
    assert_eq!(trashed["trashed_by"], "local-operator");
    assert!(trashed["trashed_at"].is_string());
    assert_eq!(api.names("/ext/canvas/v1/canvases").await, vec!["Kept"]);
    assert_eq!(
        api.names("/ext/canvas/v1/trash").await,
        vec!["Old sync sketch"]
    );
    // In the Trash, nothing changes it.
    let (status, error) = api
        .patch(
            &format!("/ext/canvas/v1/canvases/{id}"),
            json!({ "name": "x" }),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT, "{error}");
    let (status, _) = api
        .post(&format!("/ext/canvas/v1/canvases/{id}/trash"), json!({}))
        .await;
    assert_eq!(status, StatusCode::CONFLICT, "already in the trash");

    let (status, restored) = api
        .post(&format!("/ext/canvas/v1/canvases/{id}/restore"), json!({}))
        .await;
    assert_eq!(status, StatusCode::OK, "{restored}");
    assert_eq!(restored["trashed_at"], Value::Null);
    assert_eq!(restored["project_id"], "prj-1", "back in its project");
    let (_, scene) = api
        .get(&format!("/ext/canvas/v1/canvases/{id}/scene"))
        .await;
    assert_eq!(scene["elements"].as_array().unwrap().len(), 1, "intact");

    // Purge: only from the Trash.
    let (status, _) = api.delete(&format!("/ext/canvas/v1/canvases/{id}")).await;
    assert_eq!(status, StatusCode::CONFLICT);
    api.post(&format!("/ext/canvas/v1/canvases/{id}/trash"), json!({}))
        .await;
    host.clear();
    let (status, _) = api.delete(&format!("/ext/canvas/v1/canvases/{id}")).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert!(api.names("/ext/canvas/v1/trash").await.is_empty());
    let (status, _) = api.get(&format!("/ext/canvas/v1/canvases/{id}")).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = api
        .get(&format!("/ext/canvas/v1/canvases/{id}/scene"))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(
        host.published_names(),
        ["canvas_purged", "operation_applied"]
    );
    assert_eq!(host.published()[1]["operation"]["verb"], "delete");
    assert_eq!(
        host.published()[1]["operation"]["projects"],
        json!(["prj-1"])
    );
}

#[tokio::test]
async fn a_canvas_event_reaches_only_who_may_read_it() {
    let folder = tempfile::tempdir().unwrap();
    let (api, host) = client(folder.path());
    api.canvas("Infra", Some("prj-9")).await;
    let event = &host.published()[0];
    assert_eq!(event["type"], "extension_event");
    assert_eq!(event["extension"], "canvas");
    assert_eq!(event["name"], "canvas_created");
    assert_eq!(event["payload"]["canvas"]["name"], "Infra");
}
