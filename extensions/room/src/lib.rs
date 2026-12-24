//! `room`, the « Room » extension: talk with a Claude Code session of a Projet
//! from the browser. Its words are in `CONTEXT.md`.
//!
//! - `session`: the Rooms, Sessions hébergées of the core;
//! - `harness`: the Harnais vocal and « Add it »;
//! - `prompt`: what Claude reads first;
//! - `claude_config`: what Room reads of Claude Code's configuration;
//! - `http`: the API and the page, `ui/`.

pub mod claude_config;
pub mod error;
pub mod harness;
pub mod http;
pub mod prompt;
pub mod session;

use std::path::Path;
use std::sync::Arc;

use pdo_extension_kit::axum::Router;
use pdo_extension_kit::serde_json::Value;
use pdo_extension_kit::{
    extension, Extension, ExtensionContext, HostedSessionChanged, HostedSessionForgotten, Manifest,
    UiContribution, UiContributions, UiLocation,
};

use session::{Change, Rooms};

/// The id of the extension: its routes are under `/ext/room`.
pub const ID: &str = "room";
/// The name people read.
pub const NAME: &str = "Room";

/// The major of React the page is built against (`ui/package.json`).
const REACT_MAJOR: u32 = 19;

#[derive(Default)]
pub struct Room {
    rooms: http::Started,
}

/// The home folder of the PDO that gave `data_dir`,
/// `<home>/.pdo/extensions/room`: where its harness file is.
fn home_of(data_dir: &Path) -> &Path {
    data_dir.ancestors().nth(3).unwrap_or(data_dir)
}

#[extension]
impl Extension for Room {
    fn manifest(&self) -> Manifest {
        Manifest::new(ID, NAME, env!("CARGO_PKG_VERSION"))
    }

    fn start(&self, context: &ExtensionContext) {
        let rooms = Rooms::new(context.host.clone(), home_of(&context.data_dir));
        let _ = self.rooms.set(Arc::new(rooms));
    }

    fn on_event(&self, event: &Value) {
        let session = HostedSessionChanged::from_event(event)
            .map(|changed| changed.session)
            .or_else(|| HostedSessionForgotten::from_event(event).map(|gone| gone.session));
        if let (Some(rooms), Some(session)) = (self.rooms.get(), session) {
            if session.extension == ID {
                rooms.announce(Change::Room(Box::new(session)));
            }
        }
    }

    fn routes(&self) -> Option<Router> {
        Some(http::router(self.rooms.clone()))
    }

    fn ui(&self) -> Option<UiContributions> {
        let page = UiContribution::page(UiLocation::TopbarEnd, ID, NAME, "RoomPage")
            .with_icon(format!("/ext/{ID}{}", http::ICON_PATH));
        Some(
            UiContributions::bundle(format!("/ext/{ID}{}", http::BUNDLE_PATH), REACT_MAJOR)
                .contribute(page)
                .importing_ui_module(),
        )
    }
}
