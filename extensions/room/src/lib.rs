//! `room`, the « Room » extension: talk with a Claude Code session of a Projet
//! from the browser. Its words are in `CONTEXT.md`.
//!
//! - `session`: the Rooms, Sessions hébergées of the core;
//! - `harness`: the Harnais vocal and « Add it »;
//! - `screen`, `page`, `site`: the Écran partagé, the page Claude writes and the
//!   remote site it shows there; `show`, the command that puts them there;
//! - `prompt`: what Claude reads first;
//! - `sound`: the virtual microphone and speaker of each Room;
//! - `call`: the Appels, between the Participants and Claude;
//! - `claude_config`: what Room reads of Claude Code's files;
//! - `origin`: whether a WebSocket comes from another site;
//! - `processes`: the processes of the sessions and of the sound;
//! - `http`: the API and the page, `ui/`.

pub mod call;
pub mod claude_config;
pub mod error;
pub mod harness;
pub mod http;
mod origin;
pub mod page;
mod processes;
pub mod prompt;
pub mod screen;
pub mod session;
pub mod show;
pub mod site;
pub mod sound;

use std::path::Path;
use std::sync::Arc;

use pdo_extension_kit::axum::Router;
use pdo_extension_kit::serde_json::Value;
use pdo_extension_kit::{
    extension, CliInvocation, CliOutput, CliSpec, Extension, ExtensionContext,
    HostedSessionChanged, HostedSessionForgotten, Manifest, NodeEnv, SessionLaunch, UiContribution,
    UiContributions, UiLocation,
};

use session::{Change, Rooms};
use sound::machine::Machine;

/// The id of the extension: its routes are under `/ext/room`.
pub const ID: &str = "room";
/// The name people read.
pub const NAME: &str = "Room";

/// The major of React the page is built against (`ui/package.json`).
const REACT_MAJOR: u32 = 19;

pub struct Room {
    rooms: http::Started,
    machine: Machine,
    sites: site::Ask,
}

impl Default for Room {
    fn default() -> Self {
        Self::on(Machine::here(), site::over_the_network())
    }
}

impl Room {
    /// Room, its sound on `machine`, reading by `sites` what a remote site
    /// answers.
    pub fn on(machine: Machine, sites: site::Ask) -> Self {
        Self {
            rooms: http::Started::default(),
            machine,
            sites,
        }
    }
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
        let rooms = Rooms::new(
            context.host.clone(),
            home_of(&context.data_dir),
            &context.data_dir,
            self.machine.clone(),
            self.sites.clone(),
        );
        rooms.restore_sound();
        let _ = self.rooms.set(Arc::new(rooms));
    }

    /// A Room's session gets its sound; no other session does.
    fn session_env(&self, launch: &SessionLaunch) -> NodeEnv {
        match self.rooms.get() {
            Some(rooms) if launch.session.extension.as_deref() == Some(ID) => {
                rooms.give_sound(&launch.session.id)
            }
            _ => NodeEnv::new(),
        }
    }

    fn on_event(&self, event: &Value) {
        let changed = HostedSessionChanged::from_event(event).map(|changed| changed.session);
        let gone = HostedSessionForgotten::from_event(event).map(|gone| gone.session);
        let forgotten = gone.is_some();
        let (Some(rooms), Some(session)) = (self.rooms.get(), changed.or(gone)) else {
            return;
        };
        if session.extension == ID {
            if forgotten || !session.state.is_live() {
                rooms.ended(&session);
            }
            if forgotten {
                rooms.forget_screen(&session.id, &session.key);
            }
            rooms.announce(Change::Room(Box::new(session)));
        }
    }

    fn routes(&self) -> Option<Router> {
        Some(http::router(self.rooms.clone()))
    }

    fn cli(&self) -> Option<CliSpec> {
        Some(CliSpec::new(
            "Show something on the shared screen of a room: a page, a screen of PDO, a site",
        ))
    }

    fn run_cli(&self, invocation: &CliInvocation) -> CliOutput {
        show::run(self.rooms.get().map(Arc::as_ref), invocation)
    }

    fn ui(&self) -> Option<UiContributions> {
        let page = UiContribution::page(UiLocation::TopbarEnd, ID, NAME, "RoomPage")
            .with_icon(format!("/ext/{ID}{}", http::ICON_PATH));
        // It shows only during an Appel, on the other screens.
        let bar =
            UiContribution::decoration(UiLocation::AppBanner, "call-bar", "Call bar", "CallBar");
        Some(
            UiContributions::bundle(format!("/ext/{ID}{}", http::BUNDLE_PATH), REACT_MAJOR)
                .contribute(page)
                .contribute(bar)
                .importing_ui_module(),
        )
    }
}
