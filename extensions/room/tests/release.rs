//! What `extension.json` says is what the code declares.

use pdo_ext_room::Room;
use pdo_extension_kit::serde_json::{self, json, Value};
use pdo_extension_kit::{Extension, CONTRACT_VERSION};

fn published() -> Value {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/extension.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

#[test]
fn the_description_names_the_extension_of_the_code() {
    let (published, manifest) = (published(), Room::default().manifest());
    assert_eq!(published["id"], manifest.id.as_str());
    assert_eq!(published["name"], manifest.name.as_str());
    assert_eq!(published["contract"], CONTRACT_VERSION.to_string());
    assert_eq!(published["publish"], false);
    let hooks: Vec<&str> = Room::default()
        .hooks()
        .unwrap()
        .to_vec()
        .into_iter()
        .map(|hook| hook.name())
        .collect();
    assert_eq!(published["hooks"], json!(hooks));
    let readme = published["readme"].as_str().unwrap();
    assert!(std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(readme)
        .is_file());
}

#[test]
fn the_page_is_the_room_of_the_top_bar_and_the_call_has_a_bar_on_every_screen() {
    let ui = serde_json::to_string(&Room::default().ui().unwrap()).unwrap();
    for part in [
        "/ext/room/room.js",
        "/ext/room/icon.svg",
        "topbar/end",
        "RoomPage",
        "app/banner",
        "CallBar",
    ] {
        assert!(ui.contains(part), "{part} in {ui}");
    }
}
