//! The Harnais vocal and « Add it », by the API the page uses.

mod common;

use common::{pdo, text, user, REFUSED};
use pdo_extension_kit::axum::http::{Method, StatusCode};
use pdo_extension_kit::serde_json::{json, Value};
use pdo_extension_kit::{ResourceKind, Verb};

const HARNESS: &str = "/v1/harness";

#[tokio::test]
async fn a_room_does_not_open_until_the_harness_is_added() {
    let pdo = pdo();
    let ana = user("ana");
    let (_, harness) = pdo.get(&ana, HARNESS).await;
    assert_eq!(harness["state"], "missing");
    assert!(harness["path"]
        .as_str()
        .unwrap()
        .ends_with("/.pdo/harnesses/descriptors.yaml"));
    let (status, error) = pdo.open(&ana, "One", "p1").await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(error["error"], "harness_missing");

    let (status, harness) = pdo.post(&ana, HARNESS).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(harness["state"], "declared");
    assert!(text(&pdo.harness_file()).contains("claude-voice:"));
    // The core tells who changed the instance's settings.
    let applied = pdo.host.applied_operations();
    assert_eq!(applied.len(), 1);
    assert_eq!(applied[0].resource, ResourceKind::InstanceSettings);

    let (_, harness) = pdo.get(&ana, HARNESS).await;
    assert_eq!(harness["state"], "declared");
    let (status, _) = pdo.open(&ana, "One", "p1").await;
    assert_eq!(status, StatusCode::CREATED);
}

#[tokio::test]
async fn a_file_it_cannot_change_safely_stays_and_the_block_is_shown() {
    let pdo = pdo();
    let ana = user("ana");
    let mine = "harnesses: { pi: { binary: pi } } # mine\n";
    std::fs::create_dir_all(pdo.harness_file().parent().unwrap()).unwrap();
    std::fs::write(pdo.harness_file(), mine).unwrap();
    let (status, harness) = pdo.post(&ana, HARNESS).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(harness["state"], "by_hand");
    let block = harness["block"].as_str().unwrap();
    assert!(block.starts_with("harnesses:"));
    assert!(block.contains(r#"--allowedTools "Bash(pdo ext room show:*)""#));
    assert_eq!(text(&pdo.harness_file()), mine);
    assert!(pdo.host.applied_operations().is_empty());

    // Copied by hand, it is seen without a restart.
    std::fs::write(pdo.harness_file(), block).unwrap();
    let (_, harness) = pdo.get(&ana, HARNESS).await;
    assert_eq!(harness["state"], "declared");
}

#[tokio::test]
async fn adding_it_takes_the_right_to_change_the_settings() {
    let pdo = pdo();
    let bob = user("bob");
    pdo.host
        .forbid(&bob, ResourceKind::InstanceSettings, Verb::Update, None);
    let (_, harness) = pdo.get(&bob, HARNESS).await;
    assert_eq!(harness["refusal"], REFUSED);
    let (status, error) = pdo.call(&bob, Method::POST, HARNESS, Some(json!({}))).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(error["sentence"], REFUSED);
    assert!(!pdo.harness_file().exists());
    let (_, harness) = pdo.get(&user("ana"), HARNESS).await;
    assert_eq!(harness["refusal"], Value::Null);
}

#[tokio::test]
async fn a_relaunch_needs_the_harness_too() {
    let pdo = common::ready();
    let ana = user("ana");
    let (_, room) = pdo.open(&ana, "One", "p1").await;
    let path = format!("/v1/rooms/{}", room["id"].as_str().unwrap());
    pdo.post(&ana, &format!("{path}/terminate")).await;
    std::fs::remove_file(pdo.harness_file()).unwrap();
    let (status, error) = pdo.post(&ana, &format!("{path}/relaunch")).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(error["error"], "harness_missing");
}
