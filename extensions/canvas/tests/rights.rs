//! The rights of a Canvas at the HTTP seam, with the fake Host playing an
//! extension of rights: the Rôle in the Canvas's Projet, the Rôle d'instance
//! without one; Read opens read-only, Write draws and trashes, Delete purges.

mod common;

use common::{client, element, refused_in, user, Role, REFUSED_OUTSIDE};
use pdo_extension_kit::axum::http::{Method, StatusCode};
use pdo_extension_kit::serde_json::json;
use pdo_extension_kit::GENERIC_REFUSAL;

#[tokio::test]
async fn a_non_member_sees_none_of_the_canvases_of_a_project() {
    let folder = tempfile::tempdir().unwrap();
    let (api, host) = client(folder.path());
    let secret = api.canvas("Infra", Some("prj-infra")).await;
    api.canvas("Product", Some("prj-product")).await;
    api.canvas("Scratchpad", None).await;

    let bob = user("bob");
    host.member(&bob, "prj-product", Role::Developer);
    host.instance_role(&bob, Some(Role::Reader));
    let bob = api.as_actor(bob);
    assert_eq!(
        bob.names("/ext/canvas/v1/canvases").await,
        vec!["Product", "Scratchpad"]
    );
    let (status, refused) = bob.get(&format!("/ext/canvas/v1/canvases/{secret}")).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(refused["error"], "operation_refused");
    assert_eq!(
        refused["sentence"], GENERIC_REFUSAL,
        "the extension of rights gave no sentence: the core's stands in"
    );
    let (status, _) = bob
        .get(&format!("/ext/canvas/v1/canvases/{secret}/scene"))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // Without any role outside a Projet, the canvases of no Projet are hidden too.
    let carol = user("carol");
    host.member(&carol, "prj-product", Role::Reader);
    assert_eq!(
        api.as_actor(carol).names("/ext/canvas/v1/canvases").await,
        vec!["Product"]
    );
}

#[tokio::test]
async fn a_reader_opens_read_only() {
    let folder = tempfile::tempdir().unwrap();
    let (api, host) = client(folder.path());
    let id = api.canvas("Cockpit", Some("prj-1")).await;
    api.post(
        &format!("/ext/canvas/v1/canvases/{id}/scene"),
        json!({ "elements": [element("r1", "rectangle", 1, 1, "a0")] }),
    )
    .await;

    let reader = user("rita");
    host.member(&reader, "prj-1", Role::Reader);
    let reader = api.as_actor(reader);
    let (status, canvas) = reader.get(&format!("/ext/canvas/v1/canvases/{id}")).await;
    assert_eq!(status, StatusCode::OK);
    let sentence = refused_in("prj-1");
    assert_eq!(
        canvas["rights"],
        json!({
            "write": false, "trash": false, "restore": false, "purge": false,
            "choose_folder": false,
            "refusals": {
                "write": sentence, "trash": sentence, "restore": sentence, "purge": sentence,
                "choose_folder": sentence,
            },
        })
    );
    let (status, scene) = reader
        .get(&format!("/ext/canvas/v1/canvases/{id}/scene"))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(scene["elements"].as_array().unwrap().len(), 1);

    for (status, body) in [
        reader
            .post(
                &format!("/ext/canvas/v1/canvases/{id}/scene"),
                json!({ "elements": [element("r2", "ellipse", 1, 1, "a1")] }),
            )
            .await,
        reader
            .patch(
                &format!("/ext/canvas/v1/canvases/{id}"),
                json!({ "name": "x" }),
            )
            .await,
        reader
            .post(&format!("/ext/canvas/v1/canvases/{id}/trash"), json!({}))
            .await,
    ] {
        assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
        assert_eq!(body["sentence"], sentence, "a person reads the sentence");
        assert_eq!(
            body["reason"], "missing right in prj-1",
            "a program, the cause"
        );
    }
    let (status, _, _) = reader
        .raw(
            Method::PUT,
            &format!("/ext/canvas/v1/canvases/{id}/files/f1"),
            Some("image/png"),
            vec![1],
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (_, scene) = api
        .get(&format!("/ext/canvas/v1/canvases/{id}/scene"))
        .await;
    assert_eq!(scene["elements"].as_array().unwrap().len(), 1, "unchanged");

    // In the Trash, a Reader is refused before learning where the Canvas is.
    api.post(&format!("/ext/canvas/v1/canvases/{id}/trash"), json!({}))
        .await;
    let (status, refused) = reader
        .patch(
            &format!("/ext/canvas/v1/canvases/{id}"),
            json!({ "name": "x" }),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
}

#[tokio::test]
async fn purging_takes_the_right_to_delete() {
    let folder = tempfile::tempdir().unwrap();
    let (api, host) = client(folder.path());
    let id = api.canvas("Old", Some("prj-1")).await;
    let dev = user("dev");
    host.member(&dev, "prj-1", Role::Developer);
    let dev = api.as_actor(dev);

    // A Developer moves to the Trash and restores, never purges.
    let (status, trashed) = dev
        .post(&format!("/ext/canvas/v1/canvases/{id}/trash"), json!({}))
        .await;
    assert_eq!(status, StatusCode::OK, "{trashed}");
    assert_eq!(trashed["trashed_by"], "iam:dev");
    assert_eq!(trashed["rights"]["purge"], false);
    assert_eq!(
        trashed["rights"]["refusals"],
        json!({
            "purge": refused_in("prj-1"),
            "choose_folder": refused_in("prj-1"),
        }),
        "only the rights refused have a sentence"
    );
    let (status, refused) = dev.delete(&format!("/ext/canvas/v1/canvases/{id}")).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
    assert_eq!(dev.names("/ext/canvas/v1/trash").await, vec!["Old"]);

    let maintainer = user("max");
    host.member(&maintainer, "prj-1", Role::Maintainer);
    let (status, _) = api
        .as_actor(maintainer)
        .delete(&format!("/ext/canvas/v1/canvases/{id}"))
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
}

#[tokio::test]
async fn creating_and_moving_take_the_right_in_each_project() {
    let folder = tempfile::tempdir().unwrap();
    let (api, host) = client(folder.path());
    let dev = user("dev");
    host.member(&dev, "prj-1", Role::Developer);
    host.member(&dev, "prj-2", Role::Reader);
    let dev = api.as_actor(dev);

    let (status, rights) = dev.get("/ext/canvas/v1/rights?project=prj-1").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(rights, json!({ "create": true, "refusals": {} }));
    let (_, rights) = dev.get("/ext/canvas/v1/rights?project=prj-2").await;
    assert_eq!(
        rights,
        json!({ "create": false, "refusals": { "create": refused_in("prj-2") } })
    );
    let (_, rights) = dev.get("/ext/canvas/v1/rights").await;
    assert_eq!(
        rights,
        json!({ "create": false, "refusals": { "create": REFUSED_OUTSIDE } }),
        "no instance role"
    );

    let (status, _) = dev
        .post(
            "/ext/canvas/v1/canvases",
            json!({ "name": "Nope", "project_id": "prj-2" }),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let id = dev.canvas("Mine", Some("prj-1")).await;
    // Moving to a Projet where it only reads is refused: the Canvas stays.
    let (status, _) = dev
        .put(
            &format!("/ext/canvas/v1/canvases/{id}/project"),
            json!({ "project_id": "prj-2" }),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (_, canvas) = dev.get(&format!("/ext/canvas/v1/canvases/{id}")).await;
    assert_eq!(canvas["project_id"], "prj-1");
}
