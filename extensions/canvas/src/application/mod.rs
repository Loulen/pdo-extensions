//! The use cases of `canvas`, one per gesture: each builds its Operation on
//! the Ressource `canvas/canvas`, in the Projet of the Canvas (none: outside
//! any Projet, the Rôle d'instance decides), submits it to the core's Host
//! (ADR-0001 of the core), runs it, then publishes what happened and the
//! `OperationApplied`.
//!
//! Rights of a Canvas: Lecture opens it read-only, views and exports it;
//! Écriture creates, renames, attaches, draws (its image included), moves to
//! the Trash and restores; Suppression (`delete`) purges.
//!
//! Live (ADR-0011): who has a Canvas open joins its room ([`live`]); a save
//! relays the Elements it kept to the others there. Each announced change of
//! a Canvas also goes to the subscribers of [`App::subscribe`] (the page's
//! list follows it).
//!
//! Send (CAN-8): an image of a selection goes to an Agent node of any
//! readable Canvas ([`send`]).

pub mod live;
pub mod nodes;
mod ports;
pub mod send;

use std::sync::Arc;

use pdo_extension_kit::serde_json::{json, Value};
use pdo_extension_kit::{
    Actor, Authorization, Denied, EntityRef, ExtensionEvent, Host, Operation, OperationApplied,
    ResourceDeclaration, ResourceKind, Verb,
};
use serde::Serialize;
use tokio::sync::{broadcast, mpsc::UnboundedSender};

use crate::domain::canvas::{move_projects, valid_name, valid_project};
use crate::domain::export::excalidraw_file;
use crate::domain::image::{Frame, Rect, Render, SVG_MAX};
use crate::domain::node::{shown_by, Node};
use crate::domain::scene::{
    accepts_file, valid_file_id, DEFAULT_BACKGROUND, FILE_MAX, MAX_VERSION,
};
use crate::domain::{Canvas, CanvasState, Element, FileMeta, Invalid};
use live::{Identity, Live};

pub use nodes::{NewNode, NodeChange, NodeCounts, NodeState, NodeView};
pub use ports::{KeptImage, Raster, RasterError, SaveOutcome, Sends, Store, StoreError};
pub use send::{SendTarget, Sent};

/// The kind of the Ressource of a Canvas: `canvas/canvas`.
pub const KIND: &str = "canvas";

/// The verbs of `canvas/canvas`, reads included: what the catalogue lists.
pub const VERBS: &[&str] = &[
    "read", "create", "update", "attach", "trash", "restore", "delete",
];

/// The Ressource of a Canvas, as the core names it.
pub fn resource() -> ResourceKind {
    ResourceKind::extension(crate::ID, KIND)
}

/// Its declaration in the catalogue of the Ressources (API 0.8).
pub fn declaration() -> ResourceDeclaration {
    ResourceDeclaration::new(KIND, "Canvases", VERBS.iter().copied()).described(
        "The Excalidraw canvases: read opens one read-only, write draws, delete purges the trash",
    )
}

/// Why a use case did nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CanvasError {
    Invalid(String),
    NotFound(String),
    Conflict(String),
    /// The Host refused the Operation.
    Denied(Denied),
    /// The core holds no Session hébergée (or could not answer).
    Unavailable(String),
    Storage(String),
}

impl std::fmt::Display for CanvasError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CanvasError::Invalid(m)
            | CanvasError::NotFound(m)
            | CanvasError::Conflict(m)
            | CanvasError::Unavailable(m)
            | CanvasError::Storage(m) => f.write_str(m),
            CanvasError::Denied(denied) => write!(f, "{denied}"),
        }
    }
}

impl From<StoreError> for CanvasError {
    fn from(error: StoreError) -> Self {
        match error {
            StoreError::Conflict(m) => CanvasError::Conflict(m),
            StoreError::Storage(m) => CanvasError::Storage(m),
        }
    }
}

impl From<Invalid> for CanvasError {
    fn from(error: Invalid) -> Self {
        CanvasError::Invalid(error.0)
    }
}

/// What the caller may do to a Canvas, asked of the Host without doing it:
/// what the interface offers or greys (the daemon refuses anyway).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Rights {
    /// Draw, rename, attach: Écriture.
    pub write: bool,
    pub trash: bool,
    pub restore: bool,
    /// Delete for good: Suppression.
    pub purge: bool,
    /// Start a node out of the default folder: the Host lets a folder of the
    /// daemon's machine be chosen, and `canvas/machine` × `choose_folder`.
    pub choose_folder: bool,
    /// For each right refused, the sentence a person reads: what they cannot
    /// do and whom to ask, as the extension of rights says it (never a Role's
    /// name, nor the technical reason).
    pub refusals: Refusals,
}

/// The sentence of each right refused to the caller; a right allowed has
/// none (absent from the JSON).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Refusals {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub write: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trash: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub restore: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub purge: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub choose_folder: Option<String>,
}

impl From<Refusals> for Rights {
    fn from(refusals: Refusals) -> Self {
        Rights {
            write: refusals.write.is_none(),
            trash: refusals.trash.is_none(),
            restore: refusals.restore.is_none(),
            purge: refusals.purge.is_none(),
            choose_folder: refusals.choose_folder.is_none(),
            refusals,
        }
    }
}

/// A Canvas as the API shows it to one caller.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CanvasView {
    #[serde(flatten)]
    pub canvas: Canvas,
    /// The name of its Projet, as the core reads it; `None` without one, or
    /// for a Projet the core does not know.
    pub project_name: Option<String>,
    /// Its deep link: `#/ext/canvas/topbar/end/<id>`.
    pub link: String,
    pub rights: Rights,
    /// Why no node works in a folder of the daemon's machine now, as the Host
    /// says it: a node then works in a copy of a repository, or in an empty
    /// folder. `None` while one may.
    pub machine_folder_refused: Option<String>,
    /// Its nodes that hold a session, and those of them that wait for
    /// someone.
    pub nodes: NodeCounts,
}

/// The scene of a Canvas, as Excalidraw restores it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Scene {
    pub canvas_id: String,
    pub scene_version: i64,
    pub background: Option<String>,
    pub elements: Vec<Value>,
    pub files: Vec<FileMeta>,
    /// The version of the scene its Image shows; `None` without one: a
    /// browser that may draw sends one when it is behind.
    pub render_version: Option<i64>,
}

/// The image of a Canvas, as the API describes it (its SVG aside).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RenderInfo {
    pub canvas_id: String,
    /// The version of the scene the image shows.
    pub scene_version: i64,
    /// The version of the scene now: higher when no browser drew the last
    /// changes yet (`stale`).
    pub canvas_scene_version: i64,
    pub stale: bool,
    /// Where the image lies in the Canvas, in its coordinates.
    pub bounds: Rect,
    pub rendered_at: String,
    pub rendered_by: String,
}

impl RenderInfo {
    fn new(canvas: &Canvas, render: &Render) -> Self {
        Self {
            canvas_id: canvas.id.clone(),
            scene_version: render.scene_version,
            canvas_scene_version: canvas.scene_version,
            stale: render.scene_version < canvas.scene_version,
            bounds: render.bounds,
            rendered_at: render.rendered_at.clone(),
            rendered_by: render.rendered_by.clone(),
        }
    }
}

/// What a browser's image did: kept, or not (the daemon holds a later one).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct RenderOutcome {
    pub kept: bool,
    /// The version of the scene of the image held now.
    pub scene_version: i64,
}

/// A PNG of a Canvas, and what it shows.
#[derive(Debug, Clone, PartialEq)]
pub struct Picture {
    pub png: Vec<u8>,
    pub render: RenderInfo,
    /// The part of the Canvas shown: its bounds, or the zone asked.
    pub area: Rect,
    /// The pixels per unit of the Canvas.
    pub scale: f64,
    pub pixels: (u32, u32),
}

/// What `export` writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportFormat {
    Png,
    Svg,
    Excalidraw,
}

impl ExportFormat {
    pub fn parse(name: &str) -> Result<Self, CanvasError> {
        match name.trim().to_ascii_lowercase().as_str() {
            "png" => Ok(Self::Png),
            "svg" => Ok(Self::Svg),
            "excalidraw" => Ok(Self::Excalidraw),
            other => Err(CanvasError::Invalid(format!(
                "no export format `{other}`: png, svg or excalidraw"
            ))),
        }
    }

    /// The extension of its file, without the dot.
    pub fn extension(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Svg => "svg",
            Self::Excalidraw => "excalidraw",
        }
    }

    pub fn mime_type(self) -> &'static str {
        match self {
            Self::Png => "image/png",
            Self::Svg => "image/svg+xml",
            Self::Excalidraw => "application/vnd.excalidraw+json",
        }
    }
}

/// A Canvas exported: its bytes, and the name of its file.
#[derive(Debug, Clone, PartialEq)]
pub struct Export {
    pub format: ExportFormat,
    pub file_name: String,
    pub bytes: Vec<u8>,
}

/// The name of a file for `name`: what a file system takes of it.
pub fn file_name(name: &str, format: ExportFormat) -> String {
    let stem: String = name
        .chars()
        .map(|c| {
            if c.is_control() || "/\\:*?\"<>|".contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    let stem = stem.trim().trim_start_matches('.');
    let stem = if stem.is_empty() { "canvas" } else { stem };
    format!("{stem}.{}", format.extension())
}

/// A change of a Canvas, as its subscribers learn it: the event's `name`
/// (`canvas_created`, …) and the Canvas, with the Operation that guards it
/// (who may read the Canvas).
#[derive(Debug, Clone)]
pub struct Announcement {
    pub name: String,
    pub canvas_id: String,
    pub guard: Operation,
}

/// A live connection to a Canvas, once joined.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Joined {
    pub session: String,
    /// Why the caller only looks, as a person reads it: `None` when it may
    /// draw.
    pub read_only: Option<String>,
}

/// How many announcements a slow subscriber may miss before it is told to
/// read the lists again.
const ANNOUNCEMENTS: usize = 256;

/// Which Canvases a list holds.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ListFilter {
    /// The Trash, in place of the active Canvases.
    pub trash: bool,
    /// Only those of one Projet (`Some(Some(id))`) or of none (`Some(None)`).
    pub project: Option<Option<String>>,
}

/// The deep link of `path` in the page of `canvas`.
pub fn link(path: &str) -> String {
    format!("#/ext/{}/topbar/end/{path}", crate::ID)
}

/// How a stored Actor is written (« Created by »): `local-operator`,
/// `agent:<run>/<node>`, `trigger:<id>`, `<namespace>:<id>`.
pub fn actor_name(actor: &Actor) -> String {
    match actor {
        Actor::LocalOperator => "local-operator".to_string(),
        Actor::Agent { run_id, node_id } => format!("agent:{run_id}/{node_id}"),
        Actor::Trigger { trigger_id } => format!("trigger:{trigger_id}"),
        Actor::Identified { namespace, id } => format!("{namespace}:{id}"),
        // `Actor` is non-exhaustive: a kind added later keeps a name.
        other => other.kind().to_string(),
    }
}

fn now() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

fn operation(verb: Verb, target: Option<&str>, projects: Vec<String>) -> Operation {
    let operation = Operation::new(resource(), verb).in_projects(projects);
    match target {
        Some(id) => operation.on(id),
        None => operation,
    }
}

fn read(canvas: &Canvas) -> Operation {
    operation(Verb::Read, Some(&canvas.id), canvas.projects())
}

fn action(name: &str) -> Verb {
    Verb::Action(name.to_string())
}

/// Holds in `held` the Element `data` deleted, in place of the copy `sent` of
/// it: one version above that copy, never past the ceiling, where the deleted
/// copy wins all the same ([`Element::wins_over`]).
fn hold_deleted(
    held: &mut std::collections::HashMap<String, Element>,
    data: &Value,
    sent: &Element,
) -> Result<(), CanvasError> {
    let version = sent
        .version
        .max(held.get(&sent.id).map_or(0, |h| h.version))
        .saturating_add(1)
        .min(MAX_VERSION);
    let mut data = data.clone();
    data["version"] = json!(version);
    data["isDeleted"] = json!(true);
    let again = Element::from_json(data).map_err(|e| CanvasError::Invalid(e.0))?;
    held.insert(again.id.clone(), again);
    Ok(())
}

/// The use cases.
pub struct App {
    store: Arc<dyn Store>,
    host: Arc<dyn Host>,
    raster: Arc<dyn Raster>,
    sends: Arc<dyn Sends>,
    live: Live,
    announcements: broadcast::Sender<Announcement>,
}

impl App {
    pub fn new(
        store: Arc<dyn Store>,
        host: Arc<dyn Host>,
        raster: Arc<dyn Raster>,
        sends: Arc<dyn Sends>,
    ) -> Self {
        Self {
            store,
            host,
            raster,
            sends,
            live: Live::default(),
            announcements: broadcast::channel(ANNOUNCEMENTS).0,
        }
    }

    /// The rooms of the open Canvases.
    pub fn live(&self) -> &Live {
        &self.live
    }

    /// The changes of the Canvases from now on, each with its guard.
    pub fn subscribe(&self) -> broadcast::Receiver<Announcement> {
        self.announcements.subscribe()
    }

    /// Whether `actor` may read what `guard` guards.
    pub fn may(&self, actor: &Actor, guard: &Operation) -> bool {
        self.allowed(actor, guard)
    }

    fn authorize(&self, actor: &Actor, operation: &Operation) -> Result<(), CanvasError> {
        self.host
            .authorize(actor, operation)
            .into_result()
            .map_err(CanvasError::Denied)
    }

    /// Why `actor` may not take `operation`, as a person reads it (the
    /// sentence of the extension of rights, else the core's generic one);
    /// `None` when allowed.
    fn refusal(&self, actor: &Actor, operation: &Operation) -> Option<String> {
        self.host
            .authorize(actor, operation)
            .into_result()
            .err()
            .map(|denied| denied.sentence().to_string())
    }

    fn allowed(&self, actor: &Actor, operation: &Operation) -> bool {
        !matches!(
            self.host.authorize(actor, operation),
            Authorization::Deny { .. }
        )
    }

    /// Tell the core what happened to `canvas`, once it succeeded: the event
    /// `name` (to who may read it) and the `OperationApplied`.
    fn announce(&self, actor: &Actor, operation: Operation, canvas: &Canvas, name: &str) {
        self.host.publish(
            ExtensionEvent::new(name, json!({ "canvas": canvas })).guarded_by(read(canvas)),
        );
        self.host.applied(OperationApplied::new(
            actor.clone(),
            operation,
            Some(EntityRef::new(resource(), &canvas.id)),
        ));
        // No subscriber: nothing to tell.
        let _ = self.announcements.send(Announcement {
            name: name.to_string(),
            canvas_id: canvas.id.clone(),
            guard: read(canvas),
        });
    }

    /// The Canvas `id`, the Trash included; `NotFound` otherwise.
    fn find(&self, id: &str) -> Result<Canvas, CanvasError> {
        self.store
            .canvas(id)?
            .ok_or_else(|| CanvasError::NotFound(format!("no canvas `{id}`")))
    }

    /// The Canvas `id` once `actor` may read it.
    fn readable(&self, actor: &Actor, id: &str) -> Result<Canvas, CanvasError> {
        let canvas = self.find(id)?;
        self.authorize(actor, &read(&canvas))?;
        Ok(canvas)
    }

    fn rights(&self, actor: &Actor, canvas: &Canvas) -> Rights {
        let on = |verb: Verb| operation(verb, Some(&canvas.id), canvas.projects());
        Rights::from(Refusals {
            write: self.refusal(actor, &on(Verb::Update)),
            trash: self.refusal(actor, &on(action("trash"))),
            restore: self.refusal(actor, &on(action("restore"))),
            purge: self.refusal(actor, &on(Verb::Delete)),
            choose_folder: self.folder_refusal(actor, canvas),
        })
    }

    /// `canvas` as `actor` sees it.
    pub fn view(&self, actor: &Actor, canvas: Canvas) -> CanvasView {
        let counts = self.node_counts().unwrap_or_default();
        self.view_counted(actor, canvas, &counts)
    }

    /// `canvas` as `actor` sees it, its nodes counted in `counts`.
    fn view_counted(
        &self,
        actor: &Actor,
        canvas: Canvas,
        counts: &std::collections::HashMap<String, NodeCounts>,
    ) -> CanvasView {
        let project_name = canvas
            .project_id
            .as_deref()
            .and_then(|id| self.host.project_name(id));
        let rights = self.rights(actor, &canvas);
        let mut view = CanvasView {
            link: link(&canvas.id),
            project_name,
            rights,
            machine_folder_refused: self.host.hosted_path_refused(),
            canvas,
            nodes: NodeCounts::default(),
        };
        self.with_nodes(&mut view, counts);
        view
    }

    /// The Canvases `actor` may read: the active ones, or the Trash (the most
    /// recently trashed first).
    pub fn list(&self, actor: &Actor, filter: &ListFilter) -> Result<Vec<CanvasView>, CanvasError> {
        let state = if filter.trash {
            CanvasState::Trashed
        } else {
            CanvasState::Active
        };
        let mut canvases: Vec<Canvas> = self
            .store
            .canvases()?
            .into_iter()
            .filter(|c| c.state() == state)
            .filter(|c| match &filter.project {
                Some(project) => c.project_id == *project,
                None => true,
            })
            .filter(|c| self.allowed(actor, &read(c)))
            .collect();
        if filter.trash {
            canvases.sort_by(|a, b| b.trashed_at.cmp(&a.trashed_at));
        }
        let counts = self.node_counts()?;
        Ok(canvases
            .into_iter()
            .map(|c| self.view_counted(actor, c, &counts))
            .collect())
    }

    pub fn get(&self, actor: &Actor, id: &str) -> Result<CanvasView, CanvasError> {
        let canvas = self.readable(actor, id)?;
        Ok(self.view(actor, canvas))
    }

    /// Why `actor` may not create a Canvas in `project` (none: outside any
    /// Projet), as a person reads it; `None` when it may.
    pub fn create_refusal(&self, actor: &Actor, project: Option<&str>) -> Option<String> {
        let project = valid_project(project);
        self.refusal(
            actor,
            &operation(Verb::Create, None, project.into_iter().collect()),
        )
    }

    pub fn create(
        &self,
        actor: &Actor,
        name: &str,
        project: Option<&str>,
    ) -> Result<CanvasView, CanvasError> {
        let name = valid_name(name)?;
        let project_id = self.known_project(project)?;
        let op = operation(Verb::Create, None, project_id.iter().cloned().collect());
        self.authorize(actor, &op)?;
        let at = now();
        let canvas = Canvas {
            id: uuid::Uuid::new_v4().to_string(),
            name,
            project_id,
            background: None,
            scene_version: 0,
            created_at: at.clone(),
            created_by: actor_name(actor),
            updated_at: at,
            trashed_at: None,
            trashed_by: None,
        };
        self.store.insert(&canvas)?;
        self.announce(actor, op, &canvas, "canvas_created");
        Ok(self.view(actor, canvas))
    }

    /// `canvas`, active, for a change; `Conflict` in the Trash. Asked once
    /// the change is authorized: the state of a Canvas is told only to who
    /// may change it.
    fn active(canvas: &Canvas) -> Result<(), CanvasError> {
        if canvas.state() == CanvasState::Trashed {
            return Err(CanvasError::Conflict(format!(
                "canvas `{}` is in the trash: restore it first",
                canvas.name
            )));
        }
        Ok(())
    }

    /// The Projet `project` names, checked: one the core knows.
    fn known_project(&self, project: Option<&str>) -> Result<Option<String>, CanvasError> {
        let project = valid_project(project);
        if let Some(id) = &project {
            if self.host.project_name(id).is_none() {
                return Err(CanvasError::Invalid(format!("no project `{id}`")));
            }
        }
        Ok(project)
    }

    pub fn rename(&self, actor: &Actor, id: &str, name: &str) -> Result<CanvasView, CanvasError> {
        let name = valid_name(name)?;
        let mut canvas = self.find(id)?;
        let op = operation(Verb::Update, Some(id), canvas.projects());
        self.authorize(actor, &op)?;
        Self::active(&canvas)?;
        if canvas.name != name {
            canvas.name = name;
            canvas.updated_at = now();
            self.store.update(&canvas)?;
            self.announce(actor, op, &canvas, "canvas_changed");
        }
        Ok(self.view(actor, canvas))
    }

    /// Attaches the Canvas to `project`, or detaches it (`None`): a Canvas is
    /// in at most one Projet. Takes the right in the Projet it leaves and in
    /// the one it enters.
    pub fn attach(
        &self,
        actor: &Actor,
        id: &str,
        project: Option<&str>,
    ) -> Result<CanvasView, CanvasError> {
        let project_id = self.known_project(project)?;
        let mut canvas = self.find(id)?;
        let op = operation(
            action("attach"),
            Some(id),
            move_projects(canvas.project_id.as_deref(), project_id.as_deref()),
        );
        self.authorize(actor, &op)?;
        Self::active(&canvas)?;
        if canvas.project_id != project_id {
            canvas.project_id = project_id;
            canvas.updated_at = now();
            self.store.update(&canvas)?;
            self.announce(actor, op, &canvas, "canvas_changed");
        }
        Ok(self.view(actor, canvas))
    }

    /// Moves the Canvas to the Trash: out of the lists, kept whole. Its
    /// active nodes are terminated first (the page lists them before it
    /// asks); restored, they come back ended. A node the core refuses to end
    /// keeps the Canvas out of the Trash.
    pub async fn trash(&self, actor: &Actor, id: &str) -> Result<CanvasView, CanvasError> {
        let mut canvas = self.find(id)?;
        let op = operation(action("trash"), Some(id), canvas.projects());
        self.authorize(actor, &op)?;
        Self::active(&canvas)?;
        self.authorize_pilots(actor, &canvas)?;
        let nodes = self.store.nodes(Some(id))?;
        if let Some(refusal) = self
            .end_nodes(actor, &canvas, nodes)
            .await
            .into_iter()
            .next()
        {
            return Err(refusal);
        }
        let at = now();
        canvas.trashed_at = Some(at.clone());
        canvas.trashed_by = Some(actor_name(actor));
        canvas.updated_at = at;
        self.store.update(&canvas)?;
        self.live.close(id);
        self.announce(actor, op, &canvas, "canvas_trashed");
        Ok(self.view(actor, canvas))
    }

    /// Brings a Canvas back from the Trash, its scene intact.
    pub fn restore(&self, actor: &Actor, id: &str) -> Result<CanvasView, CanvasError> {
        let mut canvas = self.find(id)?;
        let op = operation(action("restore"), Some(id), canvas.projects());
        self.authorize(actor, &op)?;
        if canvas.state() != CanvasState::Trashed {
            return Err(CanvasError::Conflict(format!(
                "canvas `{}` is not in the trash",
                canvas.name
            )));
        }
        canvas.trashed_at = None;
        canvas.trashed_by = None;
        canvas.updated_at = now();
        self.store.update(&canvas)?;
        self.announce(actor, op, &canvas, "canvas_restored");
        Ok(self.view(actor, canvas))
    }

    /// Deletes a Canvas of the Trash for good, its scene and files with it:
    /// the Droit de suppression. The sessions of its nodes go with it, and the
    /// images sent to them; one the core refuses to end or forget keeps the
    /// Canvas in the Trash.
    pub async fn purge(&self, actor: &Actor, id: &str) -> Result<(), CanvasError> {
        let canvas = self.find(id)?;
        let op = operation(Verb::Delete, Some(id), canvas.projects());
        self.authorize(actor, &op)?;
        if canvas.state() != CanvasState::Trashed {
            return Err(CanvasError::Conflict(format!(
                "canvas `{}` is not in the trash: move it there first",
                canvas.name
            )));
        }
        self.authorize_pilots(actor, &canvas)?;
        for node in self.store.nodes(Some(id))? {
            self.forget_node(actor, node, &canvas).await?;
        }
        self.store.purge(id)?;
        self.live.close(id);
        self.announce(actor, op, &canvas, "canvas_purged");
        Ok(())
    }

    /// The scene of the Canvas `id`: its Elements in stacking order (the
    /// deleted ones with `include_deleted`), its background, its files.
    pub fn scene(
        &self,
        actor: &Actor,
        id: &str,
        include_deleted: bool,
    ) -> Result<Scene, CanvasError> {
        let canvas = self.readable(actor, id)?;
        let elements = self
            .store
            .elements(id, include_deleted)?
            .into_iter()
            .map(|e| e.data)
            .collect();
        Ok(Scene {
            canvas_id: canvas.id,
            scene_version: canvas.scene_version,
            background: canvas.background,
            elements,
            files: self.store.files(id)?,
            render_version: self.store.render_version(id)?,
        })
    }

    /// Saves Elements Excalidraw changed (deleted ones included), each kept
    /// only when it wins over the stored copy, and the background when given.
    /// `origin`: the live session of the sender, which the relay skips. A
    /// node whose Element left the scene (the browser asked first) has its
    /// session terminated and forgotten; its Element restored, it is back, not
    /// started. Deleting
    /// or adding the Element of a node `actor` may not open refuses the whole
    /// save; bringing back the deleted Element of a node `actor` may not
    /// open keeps it deleted, its stored copy answered as stale.
    pub async fn save_scene(
        &self,
        actor: &Actor,
        id: &str,
        elements: Vec<Value>,
        background: Option<String>,
        origin: Option<&str>,
    ) -> Result<SaveOutcome, CanvasError> {
        let canvas = self.find(id)?;
        let op = operation(Verb::Update, Some(id), canvas.projects());
        self.authorize(actor, &op)?;
        Self::active(&canvas)?;
        let incoming = elements
            .into_iter()
            .map(Element::from_sent)
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| CanvasError::Invalid(e.0))?;
        let background = background
            .map(|b| b.trim().to_string())
            .filter(|b| !b.is_empty() && b.len() <= 64);
        let held = self.authorize_shown(actor, &canvas, &incoming)?;
        let incoming: Vec<Element> = incoming
            .into_iter()
            .filter(|e| !held.contains_key(&e.id))
            .chain(held.values().cloned())
            .collect();
        let deleting = self.nodes_being_deleted(id, &incoming)?;
        let mut outcome = self.store.save_scene(id, incoming, background, &now())?;
        let kept: Vec<Element> = outcome
            .applied
            .iter()
            .filter(|e| held.contains_key(&e.id))
            .cloned()
            .collect();
        outcome.stale.extend(kept);
        if outcome.changed {
            self.scene_saved(actor, op, &canvas, &outcome, origin);
        }
        let removed = self.nodes_removed(id, &deleting, &outcome.applied)?;
        for id in removed {
            let Some(node) = self.canvas_node(&canvas, &id)? else {
                continue;
            };
            if let Err(refusal) = self.forget_node(actor, node, &canvas).await {
                eprintln!("canvas: a node whose element left the scene is kept: {refusal}");
            }
        }
        Ok(outcome)
    }

    /// The Elements of nodes a save marks deleted that the scene still shows
    /// (not deleted yet): only their deletion ends a session, not a later
    /// change of an Element deleted already.
    fn nodes_being_deleted(
        &self,
        id: &str,
        incoming: &[Element],
    ) -> Result<std::collections::HashSet<String>, CanvasError> {
        let deleting: std::collections::HashSet<&str> = incoming
            .iter()
            .filter(|e| e.deleted && shown_by(&e.data).is_some())
            .map(|e| e.id.as_str())
            .collect();
        if deleting.is_empty() {
            return Ok(Default::default());
        }
        Ok(self
            .store
            .elements(id, false)?
            .into_iter()
            .filter(|e| deleting.contains(e.id.as_str()))
            .map(|e| e.id)
            .collect())
    }

    /// Whether `actor` passes the Garde de pilotage of every node a save of
    /// `canvas` takes off the scene or puts on it: an Element whose kept copy
    /// shows another node than the stored one (as stored, whatever the save
    /// says it was): deleted, turned into anything else, or added. Who may
    /// not open a node neither takes it off the scene nor leaves copies of it
    /// there that only others may remove, so the whole save is refused rather
    /// than part of it kept. A copy the stored one beats changes nothing, and
    /// is not asked. A deleted Element that a copy brings back showing the
    /// same node (moved in a browser while another deleted it, or deleted
    /// long ago) stays deleted for who fails its guard: what it returns, by
    /// id, is the deleted copy to save in place of the one sent, a version
    /// above it so that it wins in every browser, the sender's included (the
    /// save answers it as stale), rather than a refusal its browser would
    /// stay stuck on. An Element that shows a Terminal the update removed is
    /// held the same way, whoever sends it.
    fn authorize_shown(
        &self,
        actor: &Actor,
        canvas: &Canvas,
        incoming: &[Element],
    ) -> Result<std::collections::HashMap<String, Element>, CanvasError> {
        let stored: std::collections::HashMap<String, Element> = self
            .store
            .elements(&canvas.id, true)?
            .into_iter()
            .map(|e| (e.id.clone(), e))
            .collect();
        let showing = |e: &Element| {
            (!e.deleted)
                .then(|| shown_by(&e.data))
                .flatten()
                .map(str::to_string)
        };
        let terminals = self.store.removed_terminals()?;
        let mut nodes = std::collections::BTreeSet::new();
        let mut restoring = Vec::new();
        let mut held: std::collections::HashMap<String, Element> = Default::default();
        for e in incoming {
            let before = stored.get(&e.id);
            if !e.wins_over(before) {
                continue;
            }
            let (was, is) = (before.and_then(showing), showing(e));
            if is.as_ref().is_some_and(|node| terminals.contains(node)) {
                hold_deleted(&mut held, &e.data, e)?;
                continue;
            }
            match (before, is) {
                (_, is) if was == is => {}
                (Some(b), Some(is)) if b.deleted && shown_by(&b.data) == Some(is.as_str()) => {
                    restoring.push((is, b, e));
                }
                (_, is) => nodes.extend(was.into_iter().chain(is)),
            }
        }
        for node in nodes {
            if let Some(node) = self.canvas_node(canvas, &node)? {
                self.authorize_pilot(actor, &node, canvas)?;
            }
        }
        for (node, deleted, sent) in restoring {
            let Some(node) = self.canvas_node(canvas, &node)? else {
                continue;
            };
            if self.may_pilot(actor, &node, canvas) {
                continue;
            }
            hold_deleted(&mut held, &deleted.data, sent)?;
        }
        Ok(held)
    }

    /// The node `id` of `canvas`, if it has one.
    fn canvas_node(&self, canvas: &Canvas, id: &str) -> Result<Option<Node>, CanvasError> {
        Ok(self.store.node(id)?.filter(|n| n.canvas_id == canvas.id))
    }

    /// The nodes whose Element (among `deleting`) a save deleted, and that
    /// no other Element of the scene still shows.
    fn nodes_removed(
        &self,
        id: &str,
        deleting: &std::collections::HashSet<String>,
        applied: &[Element],
    ) -> Result<Vec<String>, CanvasError> {
        let deleted: Vec<String> = applied
            .iter()
            .filter(|e| e.deleted && deleting.contains(&e.id))
            .filter_map(|e| shown_by(&e.data).map(str::to_string))
            .collect();
        if deleted.is_empty() {
            return Ok(deleted);
        }
        let shown: std::collections::HashSet<String> = self
            .store
            .elements(id, false)?
            .iter()
            .filter_map(|e| shown_by(&e.data).map(str::to_string))
            .collect();
        Ok(deleted.into_iter().filter(|n| !shown.contains(n)).collect())
    }

    /// A new version of the scene of `canvas` is saved: the one place that
    /// follows it. The core learns it (`scene_saved`, the
    /// `OperationApplied`), and the others present on the Canvas receive the
    /// Elements it kept.
    fn scene_saved(
        &self,
        actor: &Actor,
        op: Operation,
        canvas: &Canvas,
        outcome: &SaveOutcome,
        origin: Option<&str>,
    ) {
        self.host.publish(
            ExtensionEvent::new(
                "scene_saved",
                json!({ "canvas_id": canvas.id, "scene_version": outcome.scene_version }),
            )
            .guarded_by(read(canvas)),
        );
        self.host.applied(OperationApplied::new(
            actor.clone(),
            op,
            Some(EntityRef::new(resource(), &canvas.id)),
        ));
        let actor = actor_name(actor);
        self.live.relay(
            &canvas.id,
            origin.map(|session| (session, actor.as_str())),
            &json!({
                "type": "elements",
                "scene_version": outcome.scene_version,
                "elements": outcome.applied.iter().map(|e| &e.data).collect::<Vec<_>>(),
                "background": outcome.background,
            }),
        );
    }

    /// `actor` opens the Canvas `id` live, its messages sent on `out`: it may
    /// read it, and draws only with the Écriture. Joins the room of the
    /// Canvas; [`Live::leave`] when the connection ends.
    pub fn join(
        &self,
        actor: &Actor,
        id: &str,
        out: UnboundedSender<String>,
    ) -> Result<Joined, CanvasError> {
        let canvas = self.readable(actor, id)?;
        if canvas.state() == CanvasState::Trashed {
            return Err(CanvasError::Conflict(format!(
                "canvas `{}` is in the trash: restore it first",
                canvas.name
            )));
        }
        let read_only = self.refusal(actor, &operation(Verb::Update, Some(id), canvas.projects()));
        let display = self.host.display_name(actor);
        let identity = Identity {
            actor: actor_name(actor),
            name: display
                .as_ref()
                .map_or_else(|| actor_name(actor), |d| d.name.clone()),
            avatar_url: display.and_then(|d| d.avatar_url),
            read_only: read_only.is_some(),
        };
        let session = self.live.join(id, identity, out);
        Ok(Joined { session, read_only })
    }

    /// The scene of `id` for a live connection that knows its version
    /// `known` (none after a drop): `None` when it is up to date.
    pub fn catch_up(
        &self,
        actor: &Actor,
        id: &str,
        known: Option<i64>,
    ) -> Result<Option<Scene>, CanvasError> {
        let canvas = self.readable(actor, id)?;
        if known == Some(canvas.scene_version) {
            return Ok(None);
        }
        self.scene(actor, id, true).map(Some)
    }

    /// Stores the file `file_id` of an image of the Canvas: once, a file
    /// never changes under its id. Answers whether it was new.
    pub fn put_file(
        &self,
        actor: &Actor,
        id: &str,
        file_id: &str,
        mime_type: &str,
        bytes: &[u8],
    ) -> Result<bool, CanvasError> {
        if !valid_file_id(file_id) {
            return Err(CanvasError::Invalid(format!("`{file_id}` is no file id")));
        }
        if !accepts_file(mime_type) {
            return Err(CanvasError::Invalid(format!(
                "a canvas takes images, not `{mime_type}`"
            )));
        }
        if bytes.is_empty() || bytes.len() > FILE_MAX {
            return Err(CanvasError::Invalid(format!(
                "a file holds from 1 byte to {} MB",
                FILE_MAX / 1024 / 1024
            )));
        }
        let canvas = self.find(id)?;
        let op = operation(Verb::Update, Some(id), canvas.projects());
        self.authorize(actor, &op)?;
        Self::active(&canvas)?;
        let meta = FileMeta {
            id: file_id.to_string(),
            mime_type: mime_type
                .split(';')
                .next()
                .unwrap_or_default()
                .trim()
                .to_string(),
            created: chrono::Utc::now().timestamp_millis(),
        };
        let new = self.store.put_file(id, &meta, bytes)?;
        if new {
            self.host.applied(OperationApplied::new(
                actor.clone(),
                op,
                Some(EntityRef::new(resource(), id)),
            ));
        }
        Ok(new)
    }

    /// A file of the Canvas, and its bytes.
    pub fn file(
        &self,
        actor: &Actor,
        id: &str,
        file_id: &str,
    ) -> Result<(FileMeta, Vec<u8>), CanvasError> {
        self.readable(actor, id)?;
        self.store
            .file(id, file_id)?
            .ok_or_else(|| CanvasError::NotFound(format!("no file `{file_id}` in this canvas")))
    }

    /// Keeps the image a browser exported of the version `scene_version` of
    /// the scene, its top left corner at (`x`, `y`) in the Canvas: unless the
    /// daemon holds the image of a later version. Drawing it is drawing the
    /// Canvas: Écriture. Not a change of the scene: nothing is published.
    pub fn put_render(
        &self,
        actor: &Actor,
        id: &str,
        scene_version: i64,
        origin: (f64, f64),
        svg: String,
    ) -> Result<RenderOutcome, CanvasError> {
        let canvas = self.find(id)?;
        let op = operation(Verb::Update, Some(id), canvas.projects());
        self.authorize(actor, &op)?;
        Self::active(&canvas)?;
        if !(origin.0.is_finite() && origin.1.is_finite()) {
            return Err(CanvasError::Invalid("`x` and `y` are numbers".into()));
        }
        if svg.len() > SVG_MAX {
            return Err(CanvasError::Invalid(format!(
                "an image holds at most {} MB",
                SVG_MAX / 1024 / 1024
            )));
        }
        if !(0..=canvas.scene_version).contains(&scene_version) {
            return Err(CanvasError::Conflict(format!(
                "the scene of `{}` is at version {}, not {scene_version}",
                canvas.name, canvas.scene_version
            )));
        }
        let (width, height) = self
            .raster
            .size(&svg)
            .map_err(|e| CanvasError::Invalid(e.0))?;
        let render = Render {
            scene_version,
            bounds: Rect {
                x: origin.0,
                y: origin.1,
                width,
                height,
            },
            svg,
            rendered_at: now(),
            rendered_by: actor_name(actor),
        };
        let kept = self.store.put_render(id, &render)?;
        let scene_version = if kept {
            scene_version
        } else {
            self.store
                .render(id)?
                .map_or(scene_version, |r| r.scene_version)
        };
        Ok(RenderOutcome {
            kept,
            scene_version,
        })
    }

    /// The image of a Canvas `actor` may read: `NotFound` while no browser
    /// drew one.
    fn held_render(&self, actor: &Actor, id: &str) -> Result<(Canvas, Render), CanvasError> {
        let canvas = self.readable(actor, id)?;
        let render = self.store.render(id)?.ok_or_else(|| {
            CanvasError::NotFound(format!(
                "canvas `{}` has no image yet: a browser draws it when it saves the scene \
                 (open the canvas in PDO's web page)",
                canvas.name
            ))
        })?;
        Ok((canvas, render))
    }

    /// What the daemon holds of the image of a Canvas.
    pub fn render(&self, actor: &Actor, id: &str) -> Result<RenderInfo, CanvasError> {
        let (canvas, render) = self.held_render(actor, id)?;
        Ok(RenderInfo::new(&canvas, &render))
    }

    /// The PNG of a Canvas (`view`): all of it, or `zone` (`x,y,w,h` in its
    /// coordinates), enlarged; a zone off the Canvas is refused.
    pub fn picture(
        &self,
        actor: &Actor,
        id: &str,
        zone: Option<&str>,
    ) -> Result<Picture, CanvasError> {
        let (canvas, render) = self.held_render(actor, id)?;
        let background = canvas.background.as_deref().unwrap_or(DEFAULT_BACKGROUND);
        let frame = match zone {
            None => Frame::whole(render.bounds, background),
            Some(zone) => Frame::zone(Rect::parse(zone)?, render.bounds, background)?,
        };
        let png = self
            .raster
            .png(&render.svg, (render.bounds.x, render.bounds.y), &frame)
            .map_err(|e| CanvasError::Storage(e.0))?;
        Ok(Picture {
            png,
            render: RenderInfo::new(&canvas, &render),
            area: frame.area,
            scale: frame.scale,
            pixels: frame.pixels(),
        })
    }

    /// A Canvas as a file: the PNG or the SVG of its image (its fonts
    /// inlined), or its scene as a `.excalidraw` file, which Excalidraw opens.
    pub fn export(
        &self,
        actor: &Actor,
        id: &str,
        format: ExportFormat,
    ) -> Result<Export, CanvasError> {
        let canvas = self.readable(actor, id)?;
        let bytes = match format {
            ExportFormat::Png => self.picture(actor, id, None)?.png,
            ExportFormat::Svg => self
                .raster
                .standalone(&self.held_render(actor, id)?.1.svg)
                .into_bytes(),
            ExportFormat::Excalidraw => {
                let elements: Vec<Value> = self
                    .store
                    .elements(id, false)?
                    .into_iter()
                    .map(|e| e.data)
                    .collect();
                let mut files = Vec::new();
                for meta in self.store.files(id)? {
                    if let Some(file) = self.store.file(id, &meta.id)? {
                        files.push(file);
                    }
                }
                let file = excalidraw_file(&elements, canvas.background.as_deref(), &files);
                pdo_extension_kit::serde_json::to_vec_pretty(&file)
                    .map_err(|e| CanvasError::Storage(e.to_string()))?
            }
        };
        Ok(Export {
            format,
            file_name: file_name(&canvas.name, format),
            bytes,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_export_is_named_after_its_canvas() {
        assert_eq!(
            file_name("Sign-up funnel", ExportFormat::Png),
            "Sign-up funnel.png"
        );
        assert_eq!(file_name("a/b: c?", ExportFormat::Svg), "a_b_ c_.svg");
        assert_eq!(
            file_name("..", ExportFormat::Excalidraw),
            "canvas.excalidraw"
        );
        assert!(ExportFormat::parse("PNG").is_ok());
        assert!(ExportFormat::parse("pdf").is_err());
    }
}
