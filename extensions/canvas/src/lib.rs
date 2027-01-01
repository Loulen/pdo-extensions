//! `canvas`, the « Canvas » extension: infinite Excalidraw canvases, listed by
//! Projet of the core, each in at most one (ADR-0011 and ADR-0014, docs/adr/).
//!
//! Hexagonal module layout, like the core (as in the PDO core):
//!
//! - `domain/`: pure, the rules (a Canvas's name and Projet, the Trash, the
//!   reconciliation of a scene Element by Element);
//! - `application/`: the port of the store and one use case per gesture, which
//!   builds its Operation `canvas/canvas` and submits it to the Host;
//! - `adapters/`: HTTP (`/ext/canvas/v1`), the CLI (`pdo ext canvas`, a relay of
//!   the API), SQLite, the UI bundle (Excalidraw), the folder of the images
//!   sent to nodes (`sends/`).
//!
//! The core calls `start` (which opens the database of the data folder and
//! keeps the core's Host), then `routes` and `ui`; `run_cli` at each
//! `pdo ext canvas …`.

pub mod adapters;
pub mod application;
pub mod domain;

use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use pdo_extension_kit::axum::extract::Request;
use pdo_extension_kit::axum::http::StatusCode;
use pdo_extension_kit::axum::response::IntoResponse;
use pdo_extension_kit::axum::routing::any;
use pdo_extension_kit::axum::{Json, Router};
use pdo_extension_kit::serde_json::json;
use pdo_extension_kit::{
    extension, CliInvocation, CliOutput, CliSpec, Extension, ExtensionContext,
    HostedSessionChanged, Manifest, NodeEnv, SessionLaunch, UiContribution, UiContributions,
    UiLocation,
};

use adapters::raster::Resvg;
use adapters::sends::SendFolder;
use adapters::sqlite::SqliteStore;
use adapters::{cli, http, ui};
use application::App;
use tower::ServiceExt;

/// The id of the extension: its routes `/ext/canvas/`, its data folder
/// `~/.pdo/extensions/canvas/`, the prefix of its Ressource (`canvas/canvas`).
pub const ID: &str = "canvas";

/// The folder of the data folder where `view` writes its images.
pub const VIEWS: &str = "views";

/// The name shown (the UI is in English).
pub const NAME: &str = "Canvas";

/// The request as the router of the API must see it. The catch-all route that
/// took it left the path it captured among the request's extensions, which
/// the `Path` extractors of the API would read as a parameter of their own: keep
/// only what the API reads, the caller's Actor, and the upgrade of a WebSocket.
fn fresh(request: Request) -> Request {
    let (mut parts, body) = request.into_parts();
    let mut kept = pdo_extension_kit::axum::http::Extensions::new();
    if let Some(actor) = parts.extensions.remove::<pdo_extension_kit::Actor>() {
        kept.insert(actor);
    }
    if let Some(upgrade) = parts.extensions.remove::<hyper::upgrade::OnUpgrade>() {
        kept.insert(upgrade);
    }
    parts.extensions = kept;
    Request::from_parts(parts, body)
}

/// What every route answers while `canvas` has no database.
fn unavailable() -> pdo_extension_kit::axum::response::Response {
    let body = json!({
        "error": "unavailable",
        "message": "canvas could not open its database: see the daemon's log",
    });
    (StatusCode::SERVICE_UNAVAILABLE, Json(body)).into_response()
}

/// How many times the sessions of before the update are asked to end, and the
/// time between two tries: the daemon may not hold its sessions yet.
const RETIRE_TRIES: usize = 5;
const RETIRE_EVERY: std::time::Duration = std::time::Duration::from_secs(10);

/// Settles the sessions opened before the nodes were Runs
/// ([`App::retire_old_sessions`]), in the background: the daemon does not wait
/// for it. What is refused is logged, and tried again at the next start.
fn retire_old_sessions(app: Arc<App>) {
    let Ok(runtime) = tokio::runtime::Handle::try_current() else {
        return;
    };
    runtime.spawn(async move {
        let mut refusals = Vec::new();
        for attempt in 0..RETIRE_TRIES {
            if attempt > 0 {
                tokio::time::sleep(RETIRE_EVERY).await;
            }
            refusals = app.retire_old_sessions().await;
            if refusals.is_empty() {
                return;
            }
        }
        for refusal in refusals {
            eprintln!("canvas: a session of before the update is not settled: {refusal}");
        }
    });
}

/// The « Canvas » extension.
#[derive(Default)]
pub struct Canvas {
    app: OnceLock<Arc<App>>,
    /// The router of the API, built by `start`. The router `routes` hands out
    /// is built *before* `start` when the extension is installed (the kit
    /// reads it for the handshake, the daemon starts the extension after), so
    /// it answers through this slot rather than owning the app.
    router: Arc<OnceLock<Router>>,
    /// Where `view` writes its images: `views/` in the data folder.
    views: OnceLock<PathBuf>,
}

impl Canvas {
    pub fn new() -> Self {
        Self::default()
    }
}

#[extension]
impl Extension for Canvas {
    /// The Manifest declares the Ressources of `canvas` to the core's
    /// catalogue: a Canvas, and what its nodes reach of the daemon's machine
    /// (`canvas/machine`: a folder of one's choice). An extension
    /// of rights sets rights on them without knowing `canvas`.
    fn manifest(&self) -> Manifest {
        Manifest::new(ID, NAME, env!("CARGO_PKG_VERSION"))
            .with_resource(application::declaration())
            .with_resource(application::nodes::machine_declaration())
    }

    /// A change of a Session hébergée: a node's state, live.
    fn on_event(&self, event: &pdo_extension_kit::serde_json::Value) {
        if let (Some(app), Some(changed)) =
            (self.app.get(), HostedSessionChanged::from_event(event))
        {
            app.hosted_session_changed(&changed.session);
        }
    }

    /// A node's session knows its node and its Canvas (`PDO_CANVAS_NODE`,
    /// `PDO_CANVAS_ID`).
    fn session_env(&self, launch: &SessionLaunch) -> NodeEnv {
        self.app
            .get()
            .map(|app| app.session_env(launch).into_iter().collect())
            .unwrap_or_default()
    }

    /// What a node's agent reads first: what it is, how it sees its Canvas.
    fn session_preamble(&self, launch: &SessionLaunch) -> Option<String> {
        self.app.get()?.session_preamble(launch)
    }

    fn start(&self, context: &ExtensionContext) {
        let _ = self.views.set(context.data_dir.join(VIEWS));
        match SqliteStore::open(&context.data_dir) {
            Ok(store) => {
                let app = Arc::new(App::new(
                    Arc::new(store),
                    context.host.clone(),
                    Arc::new(Resvg),
                    Arc::new(SendFolder::new(&context.data_dir)),
                ));
                let _ = self.router.set(http::router(app.clone()));
                retire_old_sessions(app.clone());
                let _ = self.app.set(app);
            }
            // Without a database, `canvas` answers 503 everywhere rather than
            // keep the daemon from starting.
            Err(error) => eprintln!(
                "canvas: cannot open the database of {}: {error}",
                context.data_dir.display()
            ),
        }
    }

    /// The API, `/v1/…`, the UI files and the icon. Every request goes to the
    /// router `start` built; before that, or when the database could not be
    /// opened, it answers 503.
    ///
    /// Two catch-all routes rather than a `fallback`: the kit puts its own
    /// fallback (« no route ») on the router it is handed, which would replace
    /// ours and make the installed extension serve nothing.
    fn routes(&self) -> Option<Router> {
        let started = self.router.clone();
        let relay = move |request: Request| {
            let started = started.clone();
            async move {
                match started.get() {
                    Some(router) => match router.clone().oneshot(fresh(request)).await {
                        Ok(response) => response,
                        Err(never) => match never {},
                    },
                    None => unavailable(),
                }
            }
        };
        Some(
            Router::new()
                .route("/", any(relay.clone()))
                .route("/{*path}", any(relay)),
        )
    }

    fn cli(&self) -> Option<CliSpec> {
        Some(CliSpec::new(
            "The canvases (Excalidraw), by project (`pdo ext canvas help`)",
        ))
    }

    fn run_cli(&self, invocation: &CliInvocation) -> CliOutput {
        match self.app.get() {
            Some(app) => cli::execute(
                http::router(app.clone()),
                invocation,
                self.views.get().map_or(std::path::Path::new(VIEWS), |p| p),
            ),
            None => CliOutput::failure(
                cli::FAILURE,
                "canvas: the database of canvas could not open: see the daemon's log\n",
            ),
        }
    }

    /// The « Canvas » icon of the top bar, its counter (the active nodes the
    /// Actor started), and its full-window page.
    fn ui(&self) -> Option<UiContributions> {
        Some(
            UiContributions::bundle(format!("/ext/{ID}{}", ui::BUNDLE_PATH), ui::REACT_MAJOR)
                .contribute(
                    UiContribution::page(UiLocation::TopbarEnd, "canvas", NAME, ui::PAGE_COMPONENT)
                        .with_icon(format!("/ext/{ID}{}", ui::ICON_PATH))
                        .with_counter(format!("/ext/{ID}{}", http::COUNTER_PATH)),
                )
                .importing_ui_module(),
        )
    }
}
