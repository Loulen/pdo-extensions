//! The Rooms, by the API the page uses.

mod common;

use common::{action, call, ready, user, REFUSED};
use pdo_ext_room::Room;
use pdo_extension_kit::axum::http::{Method, StatusCode};
use pdo_extension_kit::axum::Router;
use pdo_extension_kit::serde_json::Value;
use pdo_extension_kit::{Extension, Host, HostedFolder, HostedState, ResourceKind, Verb};

#[tokio::test]
async fn a_room_is_a_hosted_session_on_the_voice_harness_in_the_repository_of_its_project() {
    let pdo = ready();
    let ana = user("ana");
    let (status, room) = pdo.open(&ana, "  Release   planning ", "p1").await;
    assert_eq!(status, StatusCode::CREATED, "{room}");
    assert_eq!(room["name"], "Release planning");
    assert_eq!(room["project_id"], "p1");
    assert_eq!(room["project_name"], "Project p1");
    assert_eq!(room["state"], "running");
    assert_eq!(room["mine"], true);
    let (_, seen) = pdo.get(&user("bob"), "/v1/rooms").await;
    assert_eq!(seen[0]["mine"], false);

    let session = pdo.host.hosted_session("Release planning").unwrap();
    assert_eq!(room["id"], session.id.as_str());
    assert_eq!(session.config.harness.as_deref(), Some("claude-voice"));
    assert_eq!(session.folder, HostedFolder::ProjectRepo);
    assert_eq!(session.project.as_deref(), Some("p1"));
    assert_eq!(session.started_by, Some(ana));
    let prompt = session.config.prompt.unwrap();
    assert!(prompt.contains(r#""Release planning", in the Project "Project p1""#));
    assert!(prompt.contains("Do not modify the code here"));
}

#[tokio::test]
async fn two_rooms_cannot_have_the_same_name() {
    let pdo = ready();
    let ana = user("ana");
    pdo.open(&ana, "Release planning", "p1").await;
    // In another Projet, and in another case, too.
    for name in ["Release planning", "release PLANNING", " Release planning "] {
        let (status, error) = pdo.open(&ana, name, "p2").await;
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(error["error"], "name_taken");
        assert_eq!(error["message"], "A room already has this name.");
    }
    assert_eq!(pdo.names(&ana).await, ["Release planning"]);
}

#[tokio::test]
async fn a_room_needs_a_name() {
    let pdo = ready();
    let (status, error) = pdo.open(&user("ana"), "   ", "p1").await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(error["error"], "invalid");
}

#[tokio::test]
async fn a_room_is_terminated_relaunched_then_deleted() {
    let pdo = ready();
    let ana = user("ana");
    let (_, room) = pdo.open(&ana, "Sandbox spike", "p1").await;
    let path = format!("/v1/rooms/{}", room["id"].as_str().unwrap());

    // Live, it is not deleted.
    let (status, _) = pdo.call(&ana, Method::DELETE, &path, None).await;
    assert_eq!(status, StatusCode::CONFLICT);

    let (status, ended) = pdo.post(&ana, &format!("{path}/terminate")).await;
    assert_eq!((status, &ended["state"]), (StatusCode::OK, &"ended".into()));
    assert_eq!(pdo.names(&ana).await, ["Sandbox spike"], "it stays listed");

    let (status, again) = pdo.post(&ana, &format!("{path}/relaunch")).await;
    assert_eq!(
        (status, &again["state"]),
        (StatusCode::OK, &"running".into())
    );
    assert_eq!(again["id"], room["id"], "the same session");

    pdo.post(&ana, &format!("{path}/terminate")).await;
    let (status, _) = pdo.call(&ana, Method::DELETE, &path, None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert!(pdo.names(&ana).await.is_empty());
    let (status, _) = pdo.post(&ana, &format!("{path}/relaunch")).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

/// Its relaunch would end at once, each time: Claude Code finds no conversation.
#[cfg(target_os = "linux")]
#[tokio::test]
async fn a_room_that_ended_on_the_first_question_is_opened_anew_when_relaunched() {
    let pdo = ready();
    let ana = user("ana");
    pdo.host.speechless(true);
    let (_, room) = pdo.open(&ana, "Sandbox spike", "p1").await;
    let before = pdo.host.hosted_session("Sandbox spike").unwrap();
    pdo.host.set_state("Sandbox spike", HostedState::Ended);

    pdo.host.speechless(false);
    let path = |room: &Value| format!("/v1/rooms/{}", room["id"].as_str().unwrap());
    let relaunch = format!("{}/relaunch", path(&room));
    let (status, anew) = pdo.post(&ana, &relaunch).await;
    assert_eq!(status, StatusCode::OK, "{anew}");
    assert_eq!(anew["state"], "running");
    assert_ne!(anew["id"], room["id"], "another session");
    assert_eq!(pdo.names(&ana).await, ["Sandbox spike"], "only one Room");
    let after = pdo.host.hosted_session("Sandbox spike").unwrap();
    assert_eq!(
        (after.config, after.folder, after.project),
        (before.config, before.folder, before.project),
        "the same Room otherwise"
    );

    // It has a conversation now: it goes on with it.
    pdo.host.set_state("Sandbox spike", HostedState::Ended);
    let (_, again) = pdo.post(&ana, &format!("{}/relaunch", path(&anew))).await;
    assert_eq!(again["id"], anew["id"]);
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn a_room_without_a_conversation_is_not_lost_when_i_may_not_open_it_anew() {
    let pdo = ready();
    let ana = user("ana");
    pdo.host.speechless(true);
    let (_, room) = pdo.open(&ana, "Sandbox spike", "p1").await;
    for verb in ["terminate", "forget", "open"] {
        let bob = user(&format!("bob, without {verb}"));
        pdo.host
            .forbid(&bob, ResourceKind::Session, action(verb), None);
        pdo.host.set_state("Sandbox spike", HostedState::Ended);
        let relaunch = format!("/v1/rooms/{}/relaunch", room["id"].as_str().unwrap());
        let (status, error) = pdo.post(&bob, &relaunch).await;
        assert_eq!(status, StatusCode::CONFLICT, "without {verb}");
        assert_eq!(error["error"], "no_conversation");
        let kept = pdo.host.hosted_session("Sandbox spike").unwrap();
        assert_eq!(room["id"], kept.id.as_str());
    }
}

#[tokio::test]
async fn the_newest_room_comes_first() {
    let pdo = ready();
    let ana = user("ana");
    for name in ["One", "Two", "Three"] {
        pdo.open(&ana, name, "p1").await;
    }
    assert_eq!(pdo.names(&ana).await, ["Three", "Two", "One"]);
}

#[tokio::test]
async fn without_the_right_to_open_the_gesture_is_refused_with_the_sentence_of_the_core() {
    let pdo = ready();
    let bob = user("bob");
    pdo.host
        .forbid(&bob, ResourceKind::Session, action("open"), Some("p1"));
    let (status, error) = pdo.open(&bob, "Mine", "p1").await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(error["error"], "operation_refused");
    assert_eq!(error["sentence"], REFUSED);
    // The page asks first, to grey the gesture.
    let (_, rights) = pdo.get(&bob, "/v1/rights?project=p1").await;
    assert_eq!(rights["open"], REFUSED);
    let (_, rights) = pdo.get(&bob, "/v1/rights?project=p2").await;
    assert_eq!(rights["open"], Value::Null);
}

#[tokio::test]
async fn each_gesture_refused_says_why() {
    let pdo = ready();
    let (ana, bob) = (user("ana"), user("bob"));
    let (_, room) = pdo.open(&ana, "Shared", "p1").await;
    let path = format!("/v1/rooms/{}", room["id"].as_str().unwrap());
    assert_eq!(room["refusals"]["terminate"], Value::Null);
    for verb in ["terminate", "relaunch", "forget"] {
        pdo.host
            .forbid(&bob, ResourceKind::Session, action(verb), None);
    }
    let (_, rooms) = pdo.get(&bob, "/v1/rooms").await;
    for gesture in ["terminate", "relaunch", "delete"] {
        assert_eq!(rooms[0]["refusals"][gesture], REFUSED, "{gesture}");
    }
    for (method, path) in [
        (Method::POST, format!("{path}/terminate")),
        (Method::POST, format!("{path}/relaunch")),
        (Method::DELETE, path),
    ] {
        let (status, error) = pdo.call(&bob, method, &path, None).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{path}");
        assert_eq!(error["sentence"], REFUSED);
    }
}

#[tokio::test]
async fn the_rooms_of_a_project_i_cannot_read_do_not_appear() {
    let pdo = ready();
    let (ana, bob) = (user("ana"), user("bob"));
    pdo.host
        .forbid(&bob, ResourceKind::Project, Verb::Read, Some("secret"));
    let (_, room) = pdo.open(&ana, "Hidden", "secret").await;
    pdo.open(&ana, "Shown", "p1").await;
    assert_eq!(pdo.names(&bob).await, ["Shown"]);
    let path = format!("/v1/rooms/{}/terminate", room["id"].as_str().unwrap());
    let (status, _) = pdo.post(&bob, &path).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    // Nor a session I cannot read.
    pdo.host
        .forbid(&bob, ResourceKind::Session, Verb::Read, None);
    assert!(pdo.names(&bob).await.is_empty());
}

#[tokio::test]
async fn a_full_cap_is_said_as_the_core_says_it() {
    let pdo = ready();
    pdo.host.fill_the_cap();
    let (status, error) = pdo.open(&user("ana"), "One", "p1").await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(error["error"], "core");
    assert_eq!(error["message"], "Session cap reached (1/1 live sessions).");
}

#[tokio::test]
async fn a_live_room_says_when_claude_asks_if_the_folder_is_trusted() {
    let pdo = ready();
    let ana = user("ana");
    pdo.trust(false);
    let (_, room) = pdo.open(&ana, "First", "p1").await;
    assert_eq!(room["first_question"], true);
    pdo.trust(true);
    let (_, rooms) = pdo.get(&ana, "/v1/rooms").await;
    assert_eq!(rooms[0]["first_question"], false);
    // A terminated Room asks nothing.
    pdo.trust(false);
    pdo.host.set_state("First", HostedState::Ended);
    let (_, rooms) = pdo.get(&ana, "/v1/rooms").await;
    assert_eq!(rooms[0]["first_question"], false);
}

#[tokio::test]
async fn before_it_starts_room_says_it_is_starting() {
    let router = Router::new().nest("/ext/room", Room::default().routes().unwrap());
    let (status, error) = call(&router, &user("ana"), Method::GET, "/v1/rooms", None).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(error["error"], "unavailable");
}
