//! The use cases of the Nodes de canvas (CAN-5, ADR-0010): pose one on a
//! Canvas (not started), start it (the core opens its Session hébergée, under
//! the node's id), terminate it, relaunch it, change its name, folder or
//! configuration. Each is drawing on the Canvas (Écriture); a Terminal and a
//! folder chosen out of the default also take the named actions of
//! `canvas/machine` (by default a Maintainer's and an Administrator's): the
//! daemon refuses them even when the interface would show them.
//!
//! Such a node's session is opened with that named action as its Garde de
//! pilotage ([`pilot_guard`], ACD-592): the core lets only who may open the
//! node drive its terminal, even by its session's own address; canvas's own
//! gestures on it (terminate, end it, configure it, send to it) take the same
//! check.
//!
//! The state of a node is its session's, read from the core at each read; its
//! changes come through `on_event` ([`App::hosted_session_changed`]) and are
//! relayed to the room of its Canvas and to the lists' subscribers.

use std::collections::{HashMap, HashSet};

use pdo_extension_kit::serde_json::json;
use pdo_extension_kit::{
    Actor, EntityRef, ExtensionEvent, HostedConfig, HostedFolder, HostedRefusal, HostedSession,
    HostedState, OpenSession, Operation, OperationApplied, PageCounter, ResourceDeclaration,
    ResourceKind, SessionKind, SessionLaunch, Verb,
};
use serde::Serialize;

use super::{actor_name, now, operation, read, resource, App, CanvasError, CanvasView};
use crate::domain::node::{copy_name, default_name, link, valid_folder, valid_name};
use crate::domain::{Canvas, Node, NodeConfig, NodeKind};

/// The kind of the Ressource of what a node reaches of the daemon's machine
/// beyond its default folder: `canvas/machine`.
pub const MACHINE_KIND: &str = "machine";

/// Its named actions: open a Terminal (a shell), choose a node's folder out
/// of the default one.
pub const OPEN_TERMINAL: &str = "open_terminal";
pub const CHOOSE_FOLDER: &str = "choose_folder";

/// The Ressource `canvas/machine`, as the core names it.
pub fn machine() -> ResourceKind {
    ResourceKind::extension(crate::ID, MACHINE_KIND)
}

/// Its declaration in the catalogue of the Ressources.
pub fn machine_declaration() -> ResourceDeclaration {
    ResourceDeclaration::new(
        MACHINE_KIND,
        "Canvas nodes: terminals and folders",
        [OPEN_TERMINAL, CHOOSE_FOLDER],
    )
    .described(
        "Open a Terminal node (a shell on the daemon's machine), or start a node in a folder \
         other than the canvas's default one",
    )
}

/// The Garde de pilotage of a node of `kind` in `folder` on `canvas`: the
/// named action of `canvas/machine` its start takes, in the Canvas's Projets.
/// A Terminal: `open_terminal`, in a folder of one's choice too (one guard per
/// session; a Maintainer and an Administrator hold both actions by default).
/// An Agent in a folder of one's choice: `choose_folder`. An Agent in the
/// default folder: none, anyone who may draw drives it.
pub fn pilot_guard(kind: NodeKind, folder: Option<&str>, canvas: &Canvas) -> Option<Operation> {
    let verb = match (kind, folder) {
        (NodeKind::Terminal, _) => OPEN_TERMINAL,
        (NodeKind::Agent, Some(_)) => CHOOSE_FOLDER,
        (NodeKind::Agent, None) => return None,
    };
    Some(on_machine(verb, canvas))
}

/// The named action `verb` of `canvas/machine`, in the Projets of `canvas`.
fn on_machine(verb: &str, canvas: &Canvas) -> Operation {
    Operation::new(machine(), Verb::Action(verb.to_string())).in_projects(canvas.projects())
}

/// The Garde de pilotage of `node`, on its Canvas `canvas` ([`pilot_guard`]).
fn guard_of(node: &Node, canvas: &Canvas) -> Option<Operation> {
    pilot_guard(node.kind, node.folder.as_deref(), canvas)
}

/// What a core answers when it opened a session without the Garde de
/// pilotage asked: it predates it, and anyone who reads the session would
/// drive its terminal.
pub const UNGUARDED: &str =
    "this PDO is too old to protect this terminal from who may not open it: update PDO";

/// The environment variable that names the node a session holds.
pub const NODE_ENV: &str = "PDO_CANVAS_NODE";
/// The environment variable that names the Canvas of that node.
pub const CANVAS_ENV: &str = "PDO_CANVAS_ID";

/// Where a node stands: its session's state, or not started.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum NodeState {
    NotStarted,
    Starting,
    Running,
    AwaitingUser,
    Ended,
}

impl NodeState {
    fn of(session: Option<&HostedSession>) -> Self {
        match session.map(|s| s.state) {
            None => NodeState::NotStarted,
            Some(HostedState::Starting) => NodeState::Starting,
            Some(HostedState::Running) => NodeState::Running,
            Some(HostedState::AwaitingUser) => NodeState::AwaitingUser,
            Some(HostedState::Ended) => NodeState::Ended,
            // A state a later core adds holds a process.
            Some(_) => NodeState::Running,
        }
    }

    /// Whether it holds a process (and a slot of the Cap).
    pub fn is_active(self) -> bool {
        matches!(
            self,
            NodeState::Starting | NodeState::Running | NodeState::AwaitingUser
        )
    }
}

/// The session of a node, as the API shows it: what the core holds.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct NodeSession {
    /// Its id: what its terminal is opened by (`/sessions/<id>/pty`).
    pub id: String,
    /// The folder it works in, resolved by the core.
    pub cwd: String,
    pub started_by: Option<Actor>,
    pub end_reason: Option<String>,
    /// What its agent waits for, while it waits.
    pub wait_message: Option<String>,
    pub terminal_zoom: u16,
    /// When it was opened (RFC 3339): how long it has been running.
    pub started_at: String,
    pub updated_at: String,
}

/// A node as the API shows it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct NodeView {
    pub id: String,
    pub canvas_id: String,
    pub kind: NodeKind,
    pub name: String,
    /// The folder chosen out of the default; `None`: the default one.
    pub folder: Option<String>,
    /// Its configuration: the core's once started, its form's until then.
    pub config: NodeConfig,
    pub state: NodeState,
    pub session: Option<NodeSession>,
    /// The link of its Element in the scene.
    pub link: String,
    pub created_at: String,
    pub created_by: String,
    pub updated_at: String,
}

/// How many nodes of a Canvas hold a session, and how many of them wait for
/// someone.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct NodeCounts {
    pub active: u32,
    pub awaiting: u32,
}

/// A node to pose.
#[derive(Debug, Clone, Default)]
pub struct NewNode {
    pub kind: Option<NodeKind>,
    /// `None`: « Agent N » or « Terminal N ».
    pub name: Option<String>,
    pub folder: Option<String>,
    pub config: NodeConfig,
}

/// A change of a node: each field given replaces the stored one.
#[derive(Debug, Clone, Default)]
pub struct NodeChange {
    pub name: Option<String>,
    /// `Some(None)`: back to the default folder.
    pub folder: Option<Option<String>>,
    pub config: Option<NodeConfig>,
}

impl NodeChange {
    fn is_empty(&self) -> bool {
        self.name.is_none() && self.folder.is_none() && self.config.is_none()
    }
}

fn hosted_config(config: &NodeConfig) -> HostedConfig {
    let mut hosted = HostedConfig::default();
    if let Some(harness) = &config.harness {
        hosted = hosted.on_harness(harness);
    }
    if let Some(model) = &config.model {
        hosted = hosted.with_model(model);
    }
    if let Some(effort) = &config.effort {
        hosted = hosted.with_effort(effort);
    }
    if let Some(prompt) = &config.prompt {
        hosted = hosted.with_prompt(prompt);
    }
    hosted
}

fn node_config(config: &HostedConfig) -> NodeConfig {
    NodeConfig {
        harness: config.harness.clone(),
        model: config.model.clone(),
        effort: config.effort.clone(),
        prompt: config.prompt.clone(),
    }
}

/// Why the core did not do what a node asked, as `canvas` answers it. A
/// `HostedRefusal` holds only the core's message, its technical reason: a
/// person reads the core's generic sentence for it.
fn refused(refusal: HostedRefusal) -> CanvasError {
    match refusal.status {
        403 => CanvasError::Denied(pdo_extension_kit::Denied::new(
            refusal
                .message
                .trim_start_matches("operation refused: ")
                .to_string(),
        )),
        400 => CanvasError::Invalid(refusal.message),
        404 => CanvasError::NotFound(refusal.message),
        409 if refusal.message.contains("session cap reached") => CanvasError::Cap(refusal.message),
        409 => CanvasError::Conflict(refusal.message),
        _ => CanvasError::Unavailable(refusal.message),
    }
}

/// The session a node's gesture left: the core's answer, or its refusal.
pub(super) async fn gesture(
    future: pdo_extension_kit::HostedGesture,
) -> Result<HostedSession, CanvasError> {
    future.await.map_err(refused)
}

/// Whether the core refused a folder because the Projet has no repository:
/// the node then starts in the home.
fn no_repository(error: &CanvasError) -> bool {
    matches!(error, CanvasError::Invalid(m) if m.contains("has no primary repository"))
}

/// The session id an Actor acts from, when its id says so: an identity
/// extension names the agent of a Session hébergée `<user>@<session id>`.
fn hosted_session_of(actor: &Actor) -> Option<&str> {
    match actor {
        Actor::Identified { id, .. } => id
            .rsplit_once('@')
            .map(|(_, session)| session)
            .filter(|s| s.starts_with("pdo-hosted-")),
        _ => None,
    }
}

/// Whether an identity extension named `actor`: then the counter is theirs.
fn identified(actor: &Actor) -> bool {
    matches!(actor, Actor::Identified { .. })
}

/// The counter of the « Canvas » icon (design of CAN-1, decision 12): the
/// active nodes `actor` started, in the accent colour while one of them waits
/// for someone. Without an identity extension (the local operator), nobody
/// is told apart: every active node. `nodes`: the ids of the nodes, the keys
/// of their sessions.
pub fn counter_of(
    sessions: &[HostedSession],
    nodes: &HashSet<String>,
    actor: &Actor,
) -> PageCounter {
    let mine = identified(actor);
    let counted: Vec<&HostedSession> = sessions
        .iter()
        .filter(|s| s.extension == crate::ID && nodes.contains(&s.key) && s.state.is_live())
        .filter(|s| !mine || s.started_by.as_ref() == Some(actor))
        .collect();
    let waiting = counted
        .iter()
        .filter(|s| s.state == HostedState::AwaitingUser)
        .count();
    let (whose, who) = if mine {
        (" you started", "you")
    } else {
        ("", "someone")
    };
    let active = match counted.len() {
        0 => format!("No active node{whose}"),
        1 => format!("1 active node{whose}"),
        n => format!("{n} active nodes{whose}"),
    };
    let detail = match waiting {
        0 => active,
        n => format!("{active}, {n} awaiting {who}"),
    };
    PageCounter::new(counted.len() as u32)
        .accented(waiting > 0)
        .with_detail(detail)
}

impl App {
    /// The counter of the « Canvas » icon for `actor` ([`counter_of`]).
    pub fn counter(&self, actor: &Actor) -> Result<PageCounter, CanvasError> {
        let nodes: HashSet<String> = self.store.nodes(None)?.into_iter().map(|n| n.id).collect();
        Ok(counter_of(&self.host.hosted_sessions(), &nodes, actor))
    }

    /// The Garde de pilotage of `node`, once `actor` passes it: who may not
    /// open a node drives none of it through canvas either.
    pub(super) fn authorize_pilot(
        &self,
        actor: &Actor,
        node: &Node,
        canvas: &Canvas,
    ) -> Result<(), CanvasError> {
        match guard_of(node, canvas) {
            Some(guard) => self.authorize(actor, &guard),
            None => Ok(()),
        }
    }

    /// The Garde de pilotage of every live node of `canvas`, once `actor`
    /// passes it: what ends them all at once (the Trash) ends none, rather
    /// than some, when one is refused.
    pub(super) fn authorize_pilots(
        &self,
        actor: &Actor,
        canvas: &Canvas,
    ) -> Result<(), CanvasError> {
        for node in self.store.nodes(Some(&canvas.id))? {
            let live = self
                .host
                .hosted_session(&node.id)
                .is_some_and(|s| s.state.is_live());
            if live {
                self.authorize_pilot(actor, &node, canvas)?;
            }
        }
        Ok(())
    }

    /// Whether `actor` passes the Garde de pilotage of `node`.
    pub(super) fn may_pilot(&self, actor: &Actor, node: &Node, canvas: &Canvas) -> bool {
        guard_of(node, canvas).is_none_or(|guard| self.allowed(actor, &guard))
    }

    /// `session`, once it carries the Garde de pilotage `node` asks: a core
    /// that dropped it (older than the guard) is refused, and the session it
    /// opened ended at once, never left for anyone to drive.
    async fn guarded(
        &self,
        actor: &Actor,
        node: &Node,
        canvas: &Canvas,
        session: HostedSession,
    ) -> Result<HostedSession, CanvasError> {
        let expected = guard_of(node, canvas);
        if session.pilot_guard == expected || expected.is_none() {
            return Ok(session);
        }
        if let Err(error) = gesture(self.host.terminate_session(actor, &node.id)).await {
            eprintln!(
                "canvas: node `{}` opened without its guard could not be ended: {error}",
                node.id
            );
        }
        Err(CanvasError::Unavailable(UNGUARDED.to_string()))
    }

    /// Opens the session of `node`, guarded as its kind and folder ask: in
    /// its folder, the Projet's primary repository by default, the home
    /// without one.
    async fn open_node(
        &self,
        actor: &Actor,
        node: &Node,
        canvas: &Canvas,
    ) -> Result<HostedSession, CanvasError> {
        let guard = guard_of(node, canvas);
        let open = |folder: HostedFolder| {
            let open = match node.kind {
                NodeKind::Agent => {
                    OpenSession::agent(&node.id).with_config(hosted_config(&node.config))
                }
                NodeKind::Terminal => OpenSession::shell(&node.id),
            }
            .in_folder(folder);
            let open = match &canvas.project_id {
                Some(project) => open.in_project(project),
                None => open,
            };
            match &guard {
                Some(guard) => open.guarded_by(guard.clone()),
                None => open,
            }
        };
        let folder = match (&node.folder, &canvas.project_id) {
            (Some(path), _) => HostedFolder::Path { path: path.clone() },
            (None, Some(_)) => HostedFolder::ProjectRepo,
            (None, None) => HostedFolder::Home,
        };
        let repository = folder == HostedFolder::ProjectRepo;
        let opened = match gesture(self.host.open_session(actor, open(folder))).await {
            Err(error) if repository && no_repository(&error) => {
                gesture(self.host.open_session(actor, open(HostedFolder::Home))).await
            }
            other => other,
        }?;
        self.guarded(actor, node, canvas, opened).await
    }

    /// The named actions a node of `kind` in `folder` takes on `canvas`.
    fn authorize_machine(
        &self,
        actor: &Actor,
        canvas: &Canvas,
        kind: NodeKind,
        folder: Option<&str>,
    ) -> Result<(), CanvasError> {
        if kind == NodeKind::Terminal {
            self.authorize(actor, &on_machine(OPEN_TERMINAL, canvas))?;
        }
        if folder.is_some() {
            self.authorize(actor, &on_machine(CHOOSE_FOLDER, canvas))?;
        }
        Ok(())
    }

    /// Why `actor` may not open a Terminal on `canvas`, nor choose a folder,
    /// as a person reads it: `None` for what it may.
    pub(super) fn machine_refusals(
        &self,
        actor: &Actor,
        canvas: &Canvas,
    ) -> (Option<String>, Option<String>) {
        (
            self.refusal(actor, &on_machine(OPEN_TERMINAL, canvas)),
            self.refusal(actor, &on_machine(CHOOSE_FOLDER, canvas)),
        )
    }

    /// The node `id`; `NotFound` otherwise.
    pub(super) fn find_node(&self, id: &str) -> Result<Node, CanvasError> {
        self.store
            .node(id)?
            .ok_or_else(|| CanvasError::NotFound(format!("no node `{id}`")))
    }

    /// `node` as the API shows it, its session read from the core.
    pub fn node_view(&self, node: Node) -> NodeView {
        let session = self.host.hosted_session(&node.id);
        let state = NodeState::of(session.as_ref());
        let config = match &session {
            Some(s) if node.kind == NodeKind::Agent => node_config(&s.config),
            _ => node.config.clone(),
        };
        NodeView {
            link: link(&node.id),
            state,
            config,
            session: session.map(|s| NodeSession {
                id: s.id,
                cwd: s.cwd,
                started_by: s.started_by,
                end_reason: s.end_reason.map(|r| {
                    pdo_extension_kit::serde_json::to_value(r)
                        .ok()
                        .and_then(|v| v.as_str().map(str::to_string))
                        .unwrap_or_default()
                }),
                wait_message: s.wait_message,
                terminal_zoom: s.terminal_zoom,
                started_at: s.created_at,
                updated_at: s.updated_at,
            }),
            id: node.id,
            canvas_id: node.canvas_id,
            kind: node.kind,
            name: node.name,
            folder: node.folder,
            created_at: node.created_at,
            created_by: node.created_by,
            updated_at: node.updated_at,
        }
    }

    /// The counts of nodes of each Canvas, out of one read of the core's
    /// sessions.
    pub(super) fn node_counts(&self) -> Result<HashMap<String, NodeCounts>, CanvasError> {
        let states: HashMap<String, HostedState> = self
            .host
            .hosted_sessions()
            .into_iter()
            .map(|s| (s.key, s.state))
            .collect();
        let mut counts: HashMap<String, NodeCounts> = HashMap::new();
        for node in self.store.nodes(None)? {
            let Some(state) = states.get(&node.id) else {
                continue;
            };
            if !state.is_live() {
                continue;
            }
            let count = counts.entry(node.canvas_id).or_default();
            count.active += 1;
            if *state == HostedState::AwaitingUser {
                count.awaiting += 1;
            }
        }
        Ok(counts)
    }

    /// The nodes of the Canvas `canvas_id`, oldest first.
    pub fn nodes(&self, actor: &Actor, canvas_id: &str) -> Result<Vec<NodeView>, CanvasError> {
        self.readable(actor, canvas_id)?;
        Ok(self
            .store
            .nodes(Some(canvas_id))?
            .into_iter()
            .map(|n| self.node_view(n))
            .collect())
    }

    /// The node `id`, once `actor` may read its Canvas.
    pub fn node(&self, actor: &Actor, id: &str) -> Result<NodeView, CanvasError> {
        let node = self.find_node(id)?;
        self.readable(actor, &node.canvas_id)?;
        Ok(self.node_view(node))
    }

    /// The node the session `actor` acts from holds: a node's agent or shell
    /// calling the CLI. `NotFound` for any other caller.
    pub fn caller_node(&self, actor: &Actor) -> Result<NodeView, CanvasError> {
        let unknown = || {
            CanvasError::NotFound(
                "this call does not come from a canvas node: name the canvas".into(),
            )
        };
        let session = hosted_session_of(actor).ok_or_else(unknown)?;
        let key = self
            .host
            .hosted_sessions()
            .into_iter()
            .find(|s| s.id == session)
            .map(|s| s.key)
            .ok_or_else(unknown)?;
        self.node(actor, &key)
    }

    /// A node of `canvas` changed: who may read the Canvas learns it, and so
    /// do the others present on it.
    fn node_announced(&self, view: &NodeView, canvas: &Canvas, name: &str) {
        self.host
            .publish(ExtensionEvent::new(name, json!({ "node": view })).guarded_by(read(canvas)));
        self.live
            .relay(&canvas.id, None, &json!({ "type": "node", "node": view }));
        let _ = self.announcements.send(super::Announcement {
            name: name.to_string(),
            canvas_id: canvas.id.clone(),
            guard: read(canvas),
        });
    }

    fn node_applied(&self, actor: &Actor, op: Operation, canvas: &Canvas) {
        self.host.applied(OperationApplied::new(
            actor.clone(),
            op,
            Some(EntityRef::new(resource(), &canvas.id)),
        ));
    }

    /// The Canvas of a node, active, once `actor` may draw on it.
    fn drawable(&self, actor: &Actor, canvas_id: &str) -> Result<(Canvas, Operation), CanvasError> {
        let canvas = self.find(canvas_id)?;
        let op = operation(Verb::Update, Some(canvas_id), canvas.projects());
        self.authorize(actor, &op)?;
        Self::active(&canvas)?;
        Ok((canvas, op))
    }

    /// Poses a node on the Canvas `canvas_id`, not started: what its form
    /// shows.
    pub fn create_node(
        &self,
        actor: &Actor,
        canvas_id: &str,
        new: NewNode,
    ) -> Result<NodeView, CanvasError> {
        let kind = new.kind.unwrap_or(NodeKind::Agent);
        let folder = valid_folder(new.folder.as_deref())?;
        let config = new.config.valid()?;
        let name = new.name.as_deref().map(valid_name).transpose()?;
        let (canvas, op) = self.drawable(actor, canvas_id)?;
        self.authorize_machine(actor, &canvas, kind, folder.as_deref())?;
        let name = match name {
            Some(name) => name,
            None => {
                let nodes = self.store.nodes(Some(canvas_id))?;
                default_name(kind, nodes.iter().map(|n| n.name.as_str()))
            }
        };
        let at = now();
        let node = Node {
            id: uuid::Uuid::new_v4().to_string(),
            canvas_id: canvas.id.clone(),
            kind,
            name,
            folder,
            config,
            created_at: at.clone(),
            created_by: actor_name(actor),
            updated_at: at,
        };
        self.store.insert_node(&node)?;
        let view = self.node_view(node);
        self.node_applied(actor, op, &canvas);
        self.node_announced(&view, &canvas, "node_created");
        Ok(view)
    }

    /// Poses on the Canvas `canvas_id` a copy of the node `id` (of this
    /// Canvas or another one): a new node, not started, of the same kind,
    /// folder and configuration (its session's, once it started), named «
    /// <name> (copy) ». Never a second session: the copy starts on its own.
    pub fn copy_node(
        &self,
        actor: &Actor,
        id: &str,
        canvas_id: &str,
    ) -> Result<NodeView, CanvasError> {
        let source = self.node(actor, id)?;
        self.create_node(
            actor,
            canvas_id,
            NewNode {
                kind: Some(source.kind),
                name: Some(copy_name(&source.name)),
                folder: source.folder,
                config: source.config,
            },
        )
    }

    /// Terminates the live sessions of the nodes `ids` of `canvas` on behalf
    /// of `actor`: their Element left the scene, or the Canvas the active
    /// ones. Gives why the core refused to end some (they go on running).
    pub(super) async fn end_nodes(
        &self,
        actor: &Actor,
        canvas: &Canvas,
        ids: impl IntoIterator<Item = String>,
    ) -> Vec<CanvasError> {
        let mut refusals = Vec::new();
        for id in ids {
            let Ok(Some(node)) = self.store.node(&id) else {
                continue;
            };
            let live = self
                .host
                .hosted_session(&node.id)
                .is_some_and(|s| s.state.is_live());
            if node.canvas_id != canvas.id || !live {
                continue;
            }
            if let Err(error) = self.authorize_pilot(actor, &node, canvas) {
                refusals.push(error);
                continue;
            }
            if let Err(error) = gesture(self.host.terminate_session(actor, &node.id)).await {
                refusals.push(error);
                continue;
            }
            let view = self.node_view(node);
            self.node_announced(&view, canvas, "node_changed");
        }
        refusals
    }

    /// Changes the name, folder or configuration of a node. Its folder is
    /// fixed once it started; a configuration changed after applies at its
    /// next relaunch (the core holds it).
    pub async fn change_node(
        &self,
        actor: &Actor,
        id: &str,
        change: NodeChange,
    ) -> Result<NodeView, CanvasError> {
        let mut node = self.find_node(id)?;
        let name = change.name.as_deref().map(valid_name).transpose()?;
        let folder = change
            .folder
            .as_ref()
            .map(|f| valid_folder(f.as_deref()))
            .transpose()?;
        let config = change.config.clone().map(NodeConfig::valid).transpose()?;
        let (canvas, op) = self.drawable(actor, &node.canvas_id)?;
        if change.is_empty() {
            return Ok(self.node_view(node));
        }
        let session = self.host.hosted_session(&node.id);
        if let Some(folder) = &folder {
            if session.is_some() && *folder != node.folder {
                return Err(CanvasError::Conflict(format!(
                    "node `{}` has started: its folder no longer changes",
                    node.name
                )));
            }
            if *folder != node.folder {
                self.authorize_machine(actor, &canvas, NodeKind::Agent, folder.as_deref())?;
            }
        }
        if name.as_ref().is_some_and(|name| *name != node.name) {
            // A node that acts with its starter's Droits is theirs to name.
            self.authorize_pilot(actor, &node, &canvas)?;
        }
        if let Some(config) = &config {
            // What a node runs is who may open it to say.
            self.authorize_pilot(actor, &node, &canvas)?;
            if node.kind == NodeKind::Agent && session.is_some() {
                gesture(
                    self.host
                        .configure_session(actor, &node.id, hosted_config(config)),
                )
                .await?;
            }
            node.config = config.clone();
        }
        if let Some(name) = name {
            node.name = name;
        }
        if let Some(folder) = folder {
            node.folder = folder;
        }
        node.updated_at = now();
        self.store.update_node(&node)?;
        let view = self.node_view(node);
        self.node_applied(actor, op, &canvas);
        self.node_announced(&view, &canvas, "node_changed");
        Ok(view)
    }

    /// Starts a node: the core opens its Session hébergée, in its folder (the
    /// Projet's primary repository by default, the home without one), on
    /// behalf of `actor`. A full Cap refuses at once. `change` is what its
    /// form says, applied first.
    pub async fn start_node(
        &self,
        actor: &Actor,
        id: &str,
        change: NodeChange,
    ) -> Result<NodeView, CanvasError> {
        // Who may not start the node as its form says changes nothing of it.
        let posed = self.find_node(id)?;
        let (canvas, _) = self.drawable(actor, &posed.canvas_id)?;
        let folder = match &change.folder {
            Some(folder) => valid_folder(folder.as_deref())?,
            None => posed.folder.clone(),
        };
        self.authorize_machine(actor, &canvas, posed.kind, folder.as_deref())?;
        if !change.is_empty() {
            self.change_node(actor, id, change).await?;
        }
        let node = self.find_node(id)?;
        let (canvas, op) = self.drawable(actor, &node.canvas_id)?;
        if let Some(session) = self.host.hosted_session(&node.id) {
            if session.state.is_live() {
                return Err(CanvasError::Conflict(format!(
                    "node `{}` is running already",
                    node.name
                )));
            }
            return self.relaunch_node(actor, id).await;
        }
        self.open_node(actor, &node, &canvas).await?;
        let view = self.node_view(node);
        self.node_applied(actor, op, &canvas);
        self.node_announced(&view, &canvas, "node_changed");
        Ok(view)
    }

    /// Terminates the session of a node: it stays on the Canvas, ended.
    /// Terminating takes the Écriture, the Canvas in the Trash included: its
    /// nodes are not left holding slots of the Cap; and the Garde de
    /// pilotage of the node, when it has one.
    pub async fn terminate_node(&self, actor: &Actor, id: &str) -> Result<NodeView, CanvasError> {
        let node = self.find_node(id)?;
        let canvas = self.find(&node.canvas_id)?;
        let op = operation(Verb::Update, Some(&canvas.id), canvas.projects());
        self.authorize(actor, &op)?;
        self.authorize_pilot(actor, &node, &canvas)?;
        if self.host.hosted_session(&node.id).is_none() {
            return Err(CanvasError::Conflict(format!(
                "node `{}` has not started",
                node.name
            )));
        }
        gesture(self.host.terminate_session(actor, &node.id)).await?;
        let view = self.node_view(node);
        self.node_applied(actor, op, &canvas);
        self.node_announced(&view, &canvas, "node_changed");
        Ok(view)
    }

    /// Relaunches an ended node, on behalf of `actor`: an Agent resumes its
    /// conversation when its harness can, a Terminal opens a new shell. A
    /// full Cap refuses at once. A session opened without the Garde de
    /// pilotage its node now asks (before canvas asked it) is forgotten and
    /// opened anew, guarded: an Agent then starts a new conversation.
    pub async fn relaunch_node(&self, actor: &Actor, id: &str) -> Result<NodeView, CanvasError> {
        let node = self.find_node(id)?;
        let (canvas, op) = self.drawable(actor, &node.canvas_id)?;
        self.authorize_machine(actor, &canvas, node.kind, node.folder.as_deref())?;
        let Some(session) = self.host.hosted_session(&node.id) else {
            return Err(CanvasError::Conflict(format!(
                "node `{}` has not started: start it",
                node.name
            )));
        };
        let guard = guard_of(&node, &canvas);
        if guard.is_some() && session.pilot_guard != guard && !session.state.is_live() {
            // Opened before canvas asked the guard: a session keeps its
            // guard for life, so it is opened anew, guarded.
            gesture(self.host.forget_session(actor, &node.id)).await?;
            self.open_node(actor, &node, &canvas).await?;
        } else {
            let relaunched = gesture(self.host.relaunch_session(actor, &node.id)).await?;
            self.guarded(actor, &node, &canvas, relaunched).await?;
        }
        let view = self.node_view(node);
        self.node_applied(actor, op, &canvas);
        self.node_announced(&view, &canvas, "node_changed");
        Ok(view)
    }

    /// The core published a change of a Session hébergée: one of a node, its
    /// Canvas's room and the lists learn it.
    pub fn hosted_session_changed(&self, session: &HostedSession) {
        if session.extension != crate::ID {
            return;
        }
        let Ok(Some(node)) = self.store.node(&session.key) else {
            return;
        };
        let Ok(Some(canvas)) = self.store.canvas(&node.canvas_id) else {
            return;
        };
        let view = self.node_view(node);
        self.node_announced(&view, &canvas, "node_changed");
    }

    /// The node a session about to launch holds, and its Canvas: `None` for a
    /// session that is no node of `canvas`.
    fn launched_node(&self, launch: &SessionLaunch) -> Option<(Node, Canvas)> {
        if launch.session.kind != SessionKind::Hosted
            || launch.session.extension.as_deref() != Some(crate::ID)
        {
            return None;
        }
        let node = self.store.node(launch.session.key.as_deref()?).ok()??;
        let canvas = self.store.canvas(&node.canvas_id).ok()??;
        Some((node, canvas))
    }

    /// What a node's session gets in its environment: its node and Canvas.
    pub fn session_env(&self, launch: &SessionLaunch) -> Vec<(String, String)> {
        match self.launched_node(launch) {
            Some((node, canvas)) => vec![
                (NODE_ENV.to_string(), node.id),
                (CANVAS_ENV.to_string(), canvas.id),
            ],
            None => Vec::new(),
        }
    }

    /// What a node's agent reads first (the core adds nothing of its own):
    /// what it is, how it sees its Canvas, where it publishes.
    pub fn session_preamble(&self, launch: &SessionLaunch) -> Option<String> {
        let (node, canvas) = self.launched_node(launch)?;
        let place = match canvas.project_id.as_deref() {
            Some(id) => format!(
                "of the project « {} »",
                self.host.project_name(id).unwrap_or_else(|| id.to_string())
            ),
            None => "in no project".to_string(),
        };
        Some(preamble(&node, &canvas, &place))
    }
}

/// The preamble of the agent of `node`, on `canvas` (`place`: its Projet).
pub fn preamble(node: &Node, canvas: &Canvas, place: &str) -> String {
    format!(
        "# You are a canvas node\n\
         \n\
         You are « {name} », an agent posed on the PDO canvas « {canvas} » ({place}): an \
         infinite Excalidraw surface where people draw diagrams, keep notes and to-do lists, \
         and work with other agents and terminals, each in its own frame. You belong to no Run: \
         nobody waits for you to complete, you run until someone terminates you, and you may be \
         relaunched later with this conversation.\n\
         \n\
         ## See your canvas\n\
         \n\
         - `pdo ext canvas view` writes a PNG of your whole canvas and prints its path and its \
         bounds (`x,y,w,h`, in canvas coordinates). Read that image file to see what is drawn. \
         If it cannot tell which canvas is yours, run `pdo ext canvas view {canvas_id}`.\n\
         - `pdo ext canvas view --zone x,y,w,h` zooms on a zone within those bounds: use it to \
         read small text or a detail.\n\
         - On the image, a node (you included) is a frame bearing its name.\n\
         - Someone may drop into your prompt the path of a PNG of a selection of the canvas: \
         read that file, it is what they point at.\n\
         \n\
         ## Live artifacts\n\
         \n\
         Write what people should follow while you work (a plan, notes, a report, an image) \
         as files in `$PDO_LIVE_DIR`: they show live in your node's detail and are kept when \
         you are relaunched. Your working folder is for the work itself.\n\
         \n\
         ## Waiting for someone\n\
         \n\
         When you need a person's answer, declare it instead of waiting silently, and ask it \
         through your harness's native question tool if it has one (a dialog the person \
         answers by picking an option): declare, then open the dialog. With the dialog, do not \
         also write the question in text: write only the context they need to choose. \
         Otherwise, or for a question that does not fit the dialog (open, or with long \
         options), write it in text, then declare it with:\n\
         ```\n\
         pdo wait-user --message \"<your question, under 100 characters>\"\n\
         ```\n\
         Never refer the user to « my previous message »: they may not have it on screen. \
         Your node shows « Awaiting you » with your question until they answer, in the dialog \
         or in its terminal. The command returns at once: never block or poll for the \
         answer.\n",
        name = node.name,
        canvas = canvas.name,
        canvas_id = canvas.id,
    )
}

/// What a Canvas view adds about its nodes: their counts.
impl App {
    pub(super) fn with_nodes(&self, view: &mut CanvasView, counts: &HashMap<String, NodeCounts>) {
        view.nodes = counts.get(&view.canvas.id).copied().unwrap_or_default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_identity_names_the_session_its_agent_acts_from() {
        let agent = Actor::Identified {
            namespace: "iam".into(),
            id: "u-1@pdo-hosted-1a2b".into(),
        };
        assert_eq!(hosted_session_of(&agent), Some("pdo-hosted-1a2b"));
        let person = Actor::Identified {
            namespace: "iam".into(),
            id: "alice@example.com".into(),
        };
        assert_eq!(hosted_session_of(&person), None);
        assert_eq!(hosted_session_of(&Actor::LocalOperator), None);
    }

    #[test]
    fn a_full_cap_is_its_own_refusal() {
        assert!(matches!(
            refused(HostedRefusal::new(
                409,
                "session cap reached (20/20 live sessions)"
            )),
            CanvasError::Cap(_)
        ));
        assert!(matches!(
            refused(HostedRefusal::new(409, "key taken")),
            CanvasError::Conflict(_)
        ));
        assert!(matches!(
            refused(HostedRefusal::new(403, "no")),
            CanvasError::Denied(_)
        ));
    }

    #[test]
    fn the_preamble_says_how_to_see_the_canvas() {
        let text = preamble(&agent_node(), &cockpit(), "in no project");
        for needle in [
            "« Infra »",
            "« Agent cockpit »",
            "pdo ext canvas view`",
            "--zone x,y,w,h",
            "pdo ext canvas view c1",
            "$PDO_LIVE_DIR",
            "pdo wait-user",
        ] {
            assert!(text.contains(needle), "{needle} in {text}");
        }
    }

    fn in_project(project: &str) -> Canvas {
        Canvas {
            project_id: Some(project.into()),
            ..cockpit()
        }
    }

    fn machine_action(verb: &str, projects: &[&str]) -> Operation {
        Operation::new(machine(), Verb::Action(verb.into()))
            .in_projects(projects.iter().map(|p| p.to_string()).collect::<Vec<_>>())
    }

    #[test]
    fn a_terminal_is_guarded_by_open_terminal_in_the_canvass_projects() {
        let canvas = in_project("prj-1");
        assert_eq!(
            pilot_guard(NodeKind::Terminal, None, &canvas),
            Some(machine_action(OPEN_TERMINAL, &["prj-1"]))
        );
        // One guard per session, in a folder of one's choice too.
        assert_eq!(
            pilot_guard(NodeKind::Terminal, Some("/srv"), &canvas),
            Some(machine_action(OPEN_TERMINAL, &["prj-1"]))
        );
        // Outside any Projet: the Operation is in none.
        assert_eq!(
            pilot_guard(NodeKind::Terminal, None, &cockpit()),
            Some(machine_action(OPEN_TERMINAL, &[]))
        );
    }

    #[test]
    fn an_agent_is_guarded_only_out_of_its_default_folder() {
        let canvas = in_project("prj-1");
        assert_eq!(
            pilot_guard(NodeKind::Agent, Some("/srv"), &canvas),
            Some(machine_action(CHOOSE_FOLDER, &["prj-1"]))
        );
        assert_eq!(pilot_guard(NodeKind::Agent, None, &canvas), None);
    }

    fn agent_node() -> Node {
        Node {
            id: "n1".into(),
            canvas_id: "c1".into(),
            kind: NodeKind::Agent,
            name: "Infra".into(),
            folder: None,
            config: NodeConfig::default(),
            created_at: String::new(),
            created_by: String::new(),
            updated_at: String::new(),
        }
    }

    fn cockpit() -> Canvas {
        Canvas {
            id: "c1".into(),
            name: "Agent cockpit".into(),
            project_id: None,
            background: None,
            scene_version: 0,
            created_at: String::new(),
            created_by: String::new(),
            updated_at: String::new(),
            trashed_at: None,
            trashed_by: None,
        }
    }

    #[test]
    fn the_preamble_declares_the_wait_then_asks_through_the_native_question_tool() {
        let text = preamble(&agent_node(), &cockpit(), "in no project");
        for needle in [
            "declare it",
            "native question tool if it has one",
            "declare, then open the dialog",
            "do not also write the question in text",
            "does not fit the dialog",
            "pdo wait-user --message \"<your question, under 100 characters>\"",
            "Never refer the user to « my previous message »",
        ] {
            assert!(text.contains(needle), "{needle} in {text}");
        }
        // Generic over harnesses, and never the hook's own command.
        assert!(!text.contains("AskUserQuestion"));
        assert!(!text.contains("--lift"));
    }
}
