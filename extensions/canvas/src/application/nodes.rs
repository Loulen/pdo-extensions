//! The use cases of the Nodes de canvas (CAN-5, ADR-0014): pose one on a
//! Canvas (not started), start it (the core opens its Session hébergée, a Run,
//! under the node's id), resume it once set aside, terminate it, relaunch it,
//! change its name, where it works or its configuration. Each is drawing on
//! the Canvas (Écriture).
//!
//! Where a node works is the Host's to say ([`Host::hosted_path_refused`]):
//! in a folder of the daemon's machine (the Projet's by default) while one may
//! be chosen, else in its own copy of a repository of the Projet, or in an
//! empty folder. A folder of the machine chosen out of the default one also
//! takes the named action of `canvas/machine` (by default a Maintainer's and
//! an Administrator's): the daemon refuses it even when the interface would
//! show it. Once none may be chosen, no answer of `canvas` holds one.
//!
//! The session of a node in such a folder is opened with that named action as
//! its Garde de pilotage ([`pilot_guard`], ACD-592): the core lets only who
//! may open the node drive its terminal, even by its session's own address;
//! canvas's own gestures on it (terminate, end it, configure it, send to it,
//! resume it) take the same check.
//!
//! The state of a node is its session's, read from the core at each read; its
//! changes come through `on_event` ([`App::hosted_session_changed`]) and are
//! relayed to the room of its Canvas and to the lists' subscribers.
//!
//! [`Host::hosted_path_refused`]: pdo_extension_kit::Host::hosted_path_refused

use std::collections::{HashMap, HashSet};
use std::path::Path;

use pdo_extension_kit::serde_json::json;
use pdo_extension_kit::{
    Actor, EndReason, EntityRef, ExtensionEvent, HostedConfig, HostedFolder, HostedKind,
    HostedRefusal, HostedSession, HostedSetAside, HostedState, OpenSession, Operation,
    OperationApplied, PageCounter, Provenance, ResourceDeclaration, ResourceKind, SessionKind,
    SessionLaunch, SessionOrigin, Verb, WaitReason,
};
use serde::Serialize;

use super::{actor_name, now, operation, read, resource, App, CanvasError, CanvasView};
use crate::domain::node::{copy_name, default_name, link, valid_folder, valid_name};
use crate::domain::{Canvas, CopyChoice, Node, NodeConfig, NodeKind};

/// The kind of the Ressource of what a node reaches of the daemon's machine
/// beyond its default folder: `canvas/machine`.
pub const MACHINE_KIND: &str = "machine";

/// Its named action: choose a node's folder out of the default one.
pub const CHOOSE_FOLDER: &str = "choose_folder";

/// The Ressource `canvas/machine`, as the core names it.
pub fn machine() -> ResourceKind {
    ResourceKind::extension(crate::ID, MACHINE_KIND)
}

/// Its declaration in the catalogue of the Ressources.
pub fn machine_declaration() -> ResourceDeclaration {
    ResourceDeclaration::new(MACHINE_KIND, "Canvas nodes: folders", [CHOOSE_FOLDER]).described(
        "Start a node in a folder of the daemon's machine other than the canvas's default one",
    )
}

/// The Garde de pilotage of a node in `folder` on `canvas`: the named action of
/// `canvas/machine` its start takes, `choose_folder`, in the Canvas's Projets.
/// In the default folder, a copy or an empty folder: none, anyone who may draw
/// drives it.
pub fn pilot_guard(folder: Option<&str>, canvas: &Canvas) -> Option<Operation> {
    folder.map(|_| on_machine(CHOOSE_FOLDER, canvas))
}

/// The named action `verb` of `canvas/machine`, in the Projets of `canvas`.
fn on_machine(verb: &str, canvas: &Canvas) -> Operation {
    Operation::new(machine(), Verb::Action(verb.to_string())).in_projects(canvas.projects())
}

/// The Garde de pilotage of `node`, on its Canvas `canvas` ([`pilot_guard`]).
fn guard_of(node: &Node, canvas: &Canvas) -> Option<Operation> {
    pilot_guard(node.folder.as_deref(), canvas)
}

/// What a core answers when it opened a session without the Garde de
/// pilotage asked: it predates it, and anyone who reads the session would
/// drive its terminal.
pub const UNGUARDED: &str =
    "this PDO is too old to protect this terminal from who may not open it: update PDO";

/// The kind of thing a node's session is opened from, as the core shows it.
const ORIGIN: &str = "Canvas";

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

    /// Whether it is started and not over: it holds a process, waits for a
    /// place or is set aside.
    pub fn is_active(self) -> bool {
        matches!(
            self,
            NodeState::Starting | NodeState::Running | NodeState::AwaitingUser
        )
    }
}

/// Where a node works, or would at its next start.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Place {
    /// A folder of the daemon's machine, used as it is. Its path: resolved by
    /// the core once started, the one chosen until then (`None`: the default
    /// one); never given while the Host lets no folder be chosen.
    Folder { path: Option<String> },
    /// Its own copy of a repository of the Projet (`None`: its primary one),
    /// on a branch started from `branch` (`None`: its default one).
    Copy {
        repository: Option<String>,
        branch: Option<String>,
    },
    /// An empty folder of its own.
    Empty,
}

impl Place {
    /// Where `folder`, asked of the core, puts a node; `path`: of a folder of
    /// the machine.
    fn of(folder: &HostedFolder, path: Option<String>) -> Self {
        match folder {
            HostedFolder::RepositoryCopy { repository, branch } => Place::Copy {
                repository: repository.clone(),
                branch: branch.clone(),
            },
            HostedFolder::Empty => Place::Empty,
            _ => Place::Folder { path },
        }
    }

    /// Whether the agent there reads the files of the daemon's machine.
    pub fn on_the_machine(&self) -> bool {
        matches!(self, Place::Folder { .. })
    }
}

/// The session of a node, as the API shows it: what the core holds.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct NodeSession {
    /// Its id: what its terminal is opened by (`/sessions/<id>/pty`).
    pub id: String,
    /// The Run that executes it; `None` for one of before the update that made
    /// it a Run.
    pub run_id: Option<String>,
    /// The folder of the daemon's machine it works in, resolved by the core;
    /// `None` anywhere else ([`NodeView::place`]), and while the Host lets no
    /// such folder be chosen.
    pub cwd: Option<String>,
    pub started_by: Option<Actor>,
    pub end_reason: Option<String>,
    /// What its agent waits for, while it waits.
    pub wait_message: Option<String>,
    /// Why it has no place yet: to start, or to resume once set aside.
    pub waiting: Option<WaitReason>,
    /// It gave its place back while it waited for someone: an answer or a
    /// Resume ([`App::resume_node`]) brings it back.
    pub set_aside: Option<HostedSetAside>,
    /// It ended, and its relaunch starts a new conversation in the frame the
    /// Host now gives: it comes from before the update, or from a folder no
    /// longer allowed.
    pub outdated: bool,
    /// It ended because of the update that made the nodes Runs.
    pub stopped_by_update: bool,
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
    /// The folder of the daemon's machine chosen out of the default one;
    /// `None`: the default one, or none may be chosen.
    pub folder: Option<String>,
    /// The copy of a repository chosen, for where no folder is.
    #[serde(flatten)]
    pub copy: CopyChoice,
    /// Where it works, or would at its next start.
    pub place: Place,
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
    /// `None`: « Agent N ».
    pub name: Option<String>,
    pub folder: Option<String>,
    pub copy: CopyChoice,
    pub config: NodeConfig,
}

/// A change of a node: each field given replaces the stored one.
#[derive(Debug, Clone, Default)]
pub struct NodeChange {
    pub name: Option<String>,
    /// `Some(None)`: back to the default folder.
    pub folder: Option<Option<String>>,
    /// `Some(None)`: back to the primary repository of the Projet.
    pub repository: Option<Option<String>>,
    /// `Some(None)`: back to the default branch of the repository.
    pub branch: Option<Option<String>>,
    pub no_repository: Option<bool>,
    pub config: Option<NodeConfig>,
}

impl NodeChange {
    fn is_empty(&self) -> bool {
        self.name.is_none()
            && self.folder.is_none()
            && self.config.is_none()
            && !self.chooses_a_copy()
    }

    fn chooses_a_copy(&self) -> bool {
        self.repository.is_some() || self.branch.is_some() || self.no_repository.is_some()
    }

    /// The copy of a repository it gives over `base`: naming a repository or
    /// a branch gives up « no repository ».
    fn copy(&self, base: &CopyChoice) -> Result<CopyChoice, CanvasError> {
        let names = |field: &Option<Option<String>>| matches!(field, Some(Some(_)));
        let no_repository = self.no_repository.unwrap_or_else(|| {
            base.no_repository && !names(&self.repository) && !names(&self.branch)
        });
        Ok(CopyChoice {
            repository: self
                .repository
                .clone()
                .unwrap_or_else(|| base.repository.clone()),
            branch: self.branch.clone().unwrap_or_else(|| base.branch.clone()),
            no_repository,
        }
        .valid()?)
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
    if let Some(denied) = refusal.denied {
        return CanvasError::Denied(denied);
    }
    match refusal.status {
        403 => CanvasError::Denied(pdo_extension_kit::Denied::new(
            refusal
                .message
                .trim_start_matches("operation refused: ")
                .to_string(),
        )),
        400 => CanvasError::Invalid(refusal.message),
        404 => CanvasError::NotFound(refusal.message),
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

/// Whether the core refused a copy because the Projet has no repository: the
/// node then works in an empty folder.
fn no_repository(error: &CanvasError) -> bool {
    matches!(error, CanvasError::Invalid(m) if m.contains("has no repository"))
}

/// The session among `sessions` that `actor` acts from: the agent of its Run,
/// as the core names it, or as an identity extension does, `<user>@<session>`
/// (the session's id, its Run, or its Run and node).
fn session_of<'a>(actor: &Actor, sessions: &'a [HostedSession]) -> Option<&'a HostedSession> {
    let run_is = |s: &HostedSession, run: &str| s.run_id.as_deref() == Some(run);
    match actor {
        Actor::Agent { run_id, .. } => sessions.iter().find(|s| run_is(s, run_id)),
        Actor::Identified { id, .. } => {
            let (_, from) = id.rsplit_once('@')?;
            let run = from.split_once('/').map_or(from, |(run, _)| run);
            sessions.iter().find(|s| s.id == from || run_is(s, run))
        }
        _ => None,
    }
}

/// The session among `sessions` whose own folder (a copy of a repository, an
/// empty one) holds `cwd`. On a Runner, the core names the folder of a Run
/// after its id, wherever it is; the daemon knows no more of its path.
fn session_in<'a>(cwd: &Path, sessions: &'a [HostedSession]) -> Option<&'a HostedSession> {
    sessions.iter().find(|s| {
        let own = !Place::of(&s.folder, None).on_the_machine();
        own && s
            .run_id
            .as_deref()
            .is_some_and(|run| cwd.components().any(|c| c.as_os_str() == run))
    })
}

/// `name` as the core takes the name of a session or of what opened it: its
/// end cut to hold.
fn label(name: &str) -> String {
    let name = name.trim();
    if name.chars().count() <= Provenance::MAX_LABEL {
        return name.to_string();
    }
    let kept: String = name.chars().take(Provenance::MAX_LABEL - 1).collect();
    format!("{}…", kept.trim_end())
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

    /// Where the core is asked to open `node`, on a Canvas of `project`. A
    /// folder of the daemon's machine, as chosen or the default one
    /// ([`HostedFolder::Unset`]: the Projet's primary repository, else the
    /// home), while the Host lets one be; otherwise, or when the node chose
    /// so, its own copy of a repository, or an empty folder.
    fn folder_of(&self, node: &Node, project: Option<&str>) -> HostedFolder {
        let refused = self.host.hosted_path_refused().is_some();
        if let (Some(path), false) = (&node.folder, refused) {
            return HostedFolder::Path { path: path.clone() };
        }
        let copy = &node.copy;
        match project {
            _ if copy.no_repository => HostedFolder::Empty,
            Some(_) if refused || !copy.is_default() => HostedFolder::RepositoryCopy {
                repository: copy.repository.clone(),
                branch: copy.branch.clone(),
            },
            None if refused => HostedFolder::Empty,
            _ => HostedFolder::Unset,
        }
    }

    /// Opens the session of `node`, guarded as its folder asks, where
    /// [`Self::folder_of`] says; in an empty folder when the Projet turns out
    /// to have no repository. What the update left of it is settled first: a
    /// folder no longer allowed goes.
    async fn open_node(
        &self,
        actor: &Actor,
        node: &mut Node,
        canvas: &Canvas,
    ) -> Result<HostedSession, CanvasError> {
        let gone = node.folder.is_some() && self.host.hosted_path_refused().is_some();
        if gone || node.stopped_by_update {
            if gone {
                node.folder = None;
            }
            node.stopped_by_update = false;
            self.store.update_node(node)?;
        }
        let node = &*node;
        let guard = guard_of(node, canvas);
        let open = |folder: HostedFolder| {
            let origin = SessionOrigin::new(ORIGIN)
                .named(label(&canvas.name))
                .at(super::link(&canvas.id));
            let mut open = OpenSession::agent(&node.id)
                .with_config(hosted_config(&node.config))
                .in_folder(folder)
                .titled(label(&node.name))
                .opened_from(origin);
            if let Some(project) = &canvas.project_id {
                open = open.in_project(project);
            }
            match &guard {
                Some(guard) => open.guarded_by(guard.clone()),
                None => open,
            }
        };
        let folder = self.folder_of(node, canvas.project_id.as_deref());
        let by_default = folder
            == HostedFolder::RepositoryCopy {
                repository: None,
                branch: None,
            };
        let opened = match gesture(self.host.open_session(actor, open(folder))).await {
            Err(error) if by_default && no_repository(&error) => {
                gesture(self.host.open_session(actor, open(HostedFolder::Empty))).await
            }
            other => other,
        }?;
        self.guarded(actor, node, canvas, opened).await
    }

    /// What `folder`, chosen for a node of `canvas`, takes: the Host lets one
    /// be chosen, and `actor` may.
    fn authorize_folder(
        &self,
        actor: &Actor,
        canvas: &Canvas,
        folder: Option<&str>,
    ) -> Result<(), CanvasError> {
        if folder.is_none() {
            return Ok(());
        }
        if let Some(reason) = self.host.hosted_path_refused() {
            return Err(CanvasError::Conflict(reason));
        }
        self.authorize(actor, &on_machine(CHOOSE_FOLDER, canvas))
    }

    /// Why `actor` may not choose a folder on `canvas`, as a person reads it;
    /// `None` when it may.
    pub(super) fn folder_refusal(&self, actor: &Actor, canvas: &Canvas) -> Option<String> {
        self.host
            .hosted_path_refused()
            .or_else(|| self.refusal(actor, &on_machine(CHOOSE_FOLDER, canvas)))
    }

    /// Whether the relaunch of `session` opens it anew, in the frame the Host
    /// now gives: recorded before the sessions were Runs, or in a folder of
    /// the machine while none may be chosen any more.
    fn outdated(&self, session: &HostedSession) -> bool {
        let on_the_machine = Place::of(&session.folder, None).on_the_machine();
        session.run_id.is_none() || (on_the_machine && self.host.hosted_path_refused().is_some())
    }

    /// The node `id`; `NotFound` otherwise.
    pub(super) fn find_node(&self, id: &str) -> Result<Node, CanvasError> {
        self.store
            .node(id)?
            .ok_or_else(|| CanvasError::NotFound(format!("no node `{id}`")))
    }

    /// `node`, of `canvas`, as the API shows it, its session read from the
    /// core.
    pub fn node_view(&self, node: Node, canvas: &Canvas) -> NodeView {
        let session = self.host.hosted_session(&node.id);
        let state = NodeState::of(session.as_ref());
        let refused = self.host.hosted_path_refused().is_some();
        let shown = |path: String| (!refused).then_some(path);
        let config = match &session {
            Some(s) => node_config(&s.config),
            None => node.config.clone(),
        };
        let folder = node.folder.clone().and_then(shown);
        let place = match &session {
            Some(s) if !(state == NodeState::Ended && self.outdated(s)) => {
                Place::of(&s.folder, shown(s.cwd.clone()))
            }
            _ => Place::of(
                &self.folder_of(&node, canvas.project_id.as_deref()),
                folder.clone(),
            ),
        };
        NodeView {
            link: link(&node.id),
            state,
            config,
            session: session.map(|s| {
                let ended = s.state == HostedState::Ended;
                NodeSession {
                    outdated: ended && self.outdated(&s),
                    stopped_by_update: ended
                        && s.run_id.is_none()
                        && (node.stopped_by_update || s.end_reason == Some(EndReason::Exited)),
                    id: s.id,
                    run_id: s.run_id,
                    cwd: Place::of(&s.folder, None)
                        .on_the_machine()
                        .then_some(s.cwd)
                        .and_then(shown),
                    started_by: s.started_by,
                    end_reason: s.end_reason.map(|r| {
                        pdo_extension_kit::serde_json::to_value(r)
                            .ok()
                            .and_then(|v| v.as_str().map(str::to_string))
                            .unwrap_or_default()
                    }),
                    wait_message: s.wait_message,
                    waiting: s.waiting,
                    set_aside: s.set_aside,
                    terminal_zoom: s.terminal_zoom,
                    started_at: s.created_at,
                    updated_at: s.updated_at,
                }
            }),
            id: node.id,
            canvas_id: node.canvas_id,
            kind: NodeKind::Agent,
            name: node.name,
            folder,
            copy: node.copy,
            place,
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
        let canvas = self.readable(actor, canvas_id)?;
        Ok(self
            .store
            .nodes(Some(canvas_id))?
            .into_iter()
            .map(|n| self.node_view(n, &canvas))
            .collect())
    }

    /// The node `id`, once `actor` may read its Canvas.
    pub fn node(&self, actor: &Actor, id: &str) -> Result<NodeView, CanvasError> {
        let node = self.find_node(id)?;
        let canvas = self.readable(actor, &node.canvas_id)?;
        Ok(self.node_view(node, &canvas))
    }

    /// The node the session `actor` acts from holds: a node's agent calling the
    /// CLI. Without an extension that names it, the core gives the local
    /// operator for it: the node is then the one whose own folder holds `cwd`,
    /// the folder of the call. `NotFound` for any other caller.
    pub fn caller_node(&self, actor: &Actor, cwd: Option<&Path>) -> Result<NodeView, CanvasError> {
        let sessions = self.host.hosted_sessions();
        let session = session_of(actor, &sessions)
            .or_else(|| session_in(cwd?, &sessions))
            .ok_or_else(|| {
                CanvasError::NotFound(
                    "this call does not come from a canvas node: name the canvas".into(),
                )
            })?;
        self.node(actor, &session.key)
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
        let folder = valid_folder(new.folder.as_deref())?;
        // A folder and a copy are two places: the folder wins.
        let copy = match &folder {
            Some(_) => CopyChoice::default(),
            None => new.copy.valid()?,
        };
        let config = new.config.valid()?;
        let name = new.name.as_deref().map(valid_name).transpose()?;
        let (canvas, op) = self.drawable(actor, canvas_id)?;
        self.authorize_folder(actor, &canvas, folder.as_deref())?;
        let name = match name {
            Some(name) => name,
            None => {
                let nodes = self.store.nodes(Some(canvas_id))?;
                default_name(nodes.iter().map(|n| n.name.as_str()))
            }
        };
        let at = now();
        let node = Node {
            id: uuid::Uuid::new_v4().to_string(),
            canvas_id: canvas.id.clone(),
            name,
            folder,
            copy,
            config,
            stopped_by_update: false,
            created_at: at.clone(),
            created_by: actor_name(actor),
            updated_at: at,
        };
        self.store.insert_node(&node)?;
        let view = self.node_view(node, &canvas);
        self.node_applied(actor, op, &canvas);
        self.node_announced(&view, &canvas, "node_created");
        Ok(view)
    }

    /// Poses on the Canvas `canvas_id` a copy of the node `id` (of this
    /// Canvas or another one): a new node, not started, of the same place and
    /// configuration (its session's, once it started), named « <name> (copy) »;
    /// on a Canvas of another Projet, its primary repository. Never a second
    /// session: the copy starts on its own.
    pub fn copy_node(
        &self,
        actor: &Actor,
        id: &str,
        canvas_id: &str,
    ) -> Result<NodeView, CanvasError> {
        let source = self.node(actor, id)?;
        let from = self.find(&source.canvas_id)?;
        let to = self.find(canvas_id)?;
        let copy = if from.project_id == to.project_id {
            source.copy
        } else {
            CopyChoice {
                no_repository: source.copy.no_repository,
                ..CopyChoice::default()
            }
        };
        self.create_node(
            actor,
            canvas_id,
            NewNode {
                name: Some(copy_name(&source.name)),
                folder: source.folder,
                copy,
                config: source.config,
            },
        )
    }

    /// Terminates the session of `node`, if it is live, on behalf of `actor`,
    /// who passes its Garde de pilotage: whether it was.
    async fn end_node(
        &self,
        actor: &Actor,
        node: &Node,
        canvas: &Canvas,
    ) -> Result<bool, CanvasError> {
        let live = self
            .host
            .hosted_session(&node.id)
            .is_some_and(|s| s.state.is_live());
        if live {
            self.authorize_pilot(actor, node, canvas)?;
            gesture(self.host.terminate_session(actor, &node.id)).await?;
        }
        Ok(live)
    }

    /// Terminates the live sessions of the nodes of `canvas` on behalf of
    /// `actor`: it leaves the active ones. Gives why the core refused to end
    /// some (they go on running).
    pub(super) async fn end_nodes(
        &self,
        actor: &Actor,
        canvas: &Canvas,
        nodes: Vec<Node>,
    ) -> Vec<CanvasError> {
        let mut refusals = Vec::new();
        for node in nodes {
            match self.end_node(actor, &node, canvas).await {
                Ok(true) => {
                    let view = self.node_view(node, canvas);
                    self.node_announced(&view, canvas, "node_changed");
                }
                Ok(false) => {}
                Err(error) => refusals.push(error),
            }
        }
        refusals
    }

    /// Ends `node`, and has the core forget its session: its Run, its
    /// Artefacts live; and the images sent to it go. The node keeps its name,
    /// its place and its configuration, for the undo that puts its Element
    /// back: it is then not started.
    pub(super) async fn forget_node(
        &self,
        actor: &Actor,
        mut node: Node,
        canvas: &Canvas,
    ) -> Result<(), CanvasError> {
        self.end_node(actor, &node, canvas).await?;
        if let Some(session) = self.host.hosted_session(&node.id) {
            self.close_record(actor, &mut node, &session).await?;
            let view = self.node_view(node.clone(), canvas);
            self.node_announced(&view, canvas, "node_changed");
        }
        self.sends.forget(&node.id);
        Ok(())
    }

    /// Has the core forget `session`, ended, of `node`, which keeps the
    /// configuration the core held.
    async fn close_record(
        &self,
        actor: &Actor,
        node: &mut Node,
        session: &HostedSession,
    ) -> Result<(), CanvasError> {
        node.config = node_config(&session.config);
        node.stopped_by_update = false;
        node.updated_at = now();
        self.store.update_node(node)?;
        match gesture(self.host.forget_session(actor, &node.id)).await {
            // Forgotten in between.
            Err(CanvasError::NotFound(_)) | Ok(_) => Ok(()),
            Err(error) => Err(error),
        }
    }

    /// Changes the name, the place or the configuration of a node. Its place
    /// is fixed once it started; a configuration changed after applies at its
    /// next relaunch (the core holds it).
    pub async fn change_node(
        &self,
        actor: &Actor,
        id: &str,
        change: NodeChange,
    ) -> Result<NodeView, CanvasError> {
        let mut node = self.find_node(id)?;
        let name = change.name.as_deref().map(valid_name).transpose()?;
        let mut folder = change
            .folder
            .as_ref()
            .map(|f| valid_folder(f.as_deref()))
            .transpose()?;
        let mut copy = change.copy(&node.copy)?;
        // A folder and a copy are two places: the one chosen last is kept,
        // the folder when both are.
        if matches!(folder, Some(Some(_))) {
            copy = CopyChoice::default();
        } else if change.chooses_a_copy() && !copy.is_default() {
            folder = Some(None);
        }
        let config = change.config.clone().map(NodeConfig::valid).transpose()?;
        let (canvas, op) = self.drawable(actor, &node.canvas_id)?;
        if change.is_empty() {
            return Ok(self.node_view(node, &canvas));
        }
        let session = self.host.hosted_session(&node.id);
        let moved = folder.as_ref().is_some_and(|f| *f != node.folder) || copy != node.copy;
        if moved && session.is_some() {
            return Err(CanvasError::Conflict(format!(
                "node `{}` has started: where it works no longer changes",
                node.name
            )));
        }
        if let Some(folder) = folder.as_ref().filter(|f| **f != node.folder) {
            self.authorize_folder(actor, &canvas, folder.as_deref())?;
        }
        if name.as_ref().is_some_and(|name| *name != node.name) {
            // A node that acts with its starter's Droits is theirs to name.
            self.authorize_pilot(actor, &node, &canvas)?;
        }
        if let Some(config) = &config {
            // What a node runs is who may open it to say.
            self.authorize_pilot(actor, &node, &canvas)?;
            if session.is_some() {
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
        node.copy = copy;
        node.updated_at = now();
        self.store.update_node(&node)?;
        let view = self.node_view(node, &canvas);
        self.node_applied(actor, op, &canvas);
        self.node_announced(&view, &canvas, "node_changed");
        Ok(view)
    }

    /// Starts a node: the core opens its Session hébergée, where
    /// [`Self::folder_of`] says, on behalf of `actor`; it starts at once, or
    /// once there is a place for it. `change` is what its form says, applied
    /// first.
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
            // One of before the Host refused them: it is dropped.
            None if self.host.hosted_path_refused().is_some() => None,
            None => posed.folder.clone(),
        };
        self.authorize_folder(actor, &canvas, folder.as_deref())?;
        if !change.is_empty() {
            self.change_node(actor, id, change).await?;
        }
        let mut node = self.find_node(id)?;
        let (canvas, op) = self.drawable(actor, &node.canvas_id)?;
        if self.host.hosted_session(&node.id).is_some() {
            return self.relaunch_node(actor, id).await;
        }
        self.open_node(actor, &mut node, &canvas).await?;
        let view = self.node_view(node, &canvas);
        self.node_applied(actor, op, &canvas);
        self.node_announced(&view, &canvas, "node_changed");
        Ok(view)
    }

    /// Terminates the session of a node: it stays on the Canvas, ended.
    /// Terminating takes the Écriture, the Canvas in the Trash included: its
    /// nodes are not left holding a place; and the Garde de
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
        let view = self.node_view(node, &canvas);
        self.node_applied(actor, op, &canvas);
        self.node_announced(&view, &canvas, "node_changed");
        Ok(view)
    }

    /// Relaunches an ended node, on behalf of `actor`: its agent resumes its
    /// conversation when its harness can, at once or once there is a place for
    /// it. A session of before the update, in a folder no longer allowed
    /// ([`Self::outdated`]), or opened without the Garde de pilotage its node
    /// now asks, is forgotten and opened anew, in the frame the Host now
    /// gives: the node keeps its name, its configuration and its prompt, and
    /// starts a new conversation.
    pub async fn relaunch_node(&self, actor: &Actor, id: &str) -> Result<NodeView, CanvasError> {
        let mut node = self.find_node(id)?;
        let (canvas, op) = self.drawable(actor, &node.canvas_id)?;
        self.authorize_pilot(actor, &node, &canvas)?;
        let Some(session) = self.host.hosted_session(&node.id) else {
            return Err(CanvasError::Conflict(format!(
                "node `{}` has not started: start it",
                node.name
            )));
        };
        if session.state.is_live() {
            return Err(CanvasError::Conflict(format!(
                "node `{}` is running already",
                node.name
            )));
        }
        let guard = guard_of(&node, &canvas);
        // A session keeps its guard for life.
        let unguarded = guard.is_some() && session.pilot_guard != guard;
        if self.outdated(&session) || unguarded {
            self.close_record(actor, &mut node, &session).await?;
            self.open_node(actor, &mut node, &canvas).await?;
        } else {
            let relaunched = gesture(self.host.relaunch_session(actor, &node.id)).await?;
            self.guarded(actor, &node, &canvas, relaunched).await?;
        }
        let view = self.node_view(node, &canvas);
        self.node_applied(actor, op, &canvas);
        self.node_announced(&view, &canvas, "node_changed");
        Ok(view)
    }

    /// Resumes a node set aside, on behalf of `actor`, in its conversation: at
    /// once, or once a Runner has a place. Its agent reads `answer` first,
    /// kept until then.
    pub async fn resume_node(
        &self,
        actor: &Actor,
        id: &str,
        answer: Option<&str>,
    ) -> Result<NodeView, CanvasError> {
        let node = self.find_node(id)?;
        let (canvas, op) = self.drawable(actor, &node.canvas_id)?;
        self.authorize_pilot(actor, &node, &canvas)?;
        if self.host.hosted_session(&node.id).is_none() {
            return Err(CanvasError::Conflict(format!(
                "node `{}` has not started: start it",
                node.name
            )));
        }
        let answer = answer.map(str::trim).filter(|a| !a.is_empty());
        gesture(self.host.resume_session(actor, &node.id, answer)).await?;
        let view = self.node_view(node, &canvas);
        self.node_applied(actor, op, &canvas);
        self.node_announced(&view, &canvas, "node_changed");
        Ok(view)
    }

    /// Settles the sessions opened before the nodes were Runs (ADR-0014), at
    /// the start of the extension: an agent still there is ended, its node
    /// saying the update stopped it; a shell, or the session of a node purged
    /// since, is ended and forgotten. Gives what could not be settled.
    pub async fn retire_old_sessions(&self) -> Vec<CanvasError> {
        let old = self
            .host
            .hosted_sessions()
            .into_iter()
            .filter(|s| s.extension == crate::ID && s.run_id.is_none());
        let mut refusals = Vec::new();
        for session in old {
            if let Err(error) = self.retire(&session).await {
                refusals.push(error);
            }
        }
        refusals
    }

    async fn retire(&self, session: &HostedSession) -> Result<(), CanvasError> {
        let node = self.store.node(&session.key)?;
        if session.state.is_live() {
            self.as_its_starter(session, |actor| {
                self.host.terminate_session(actor, &session.key)
            })
            .await?;
        }
        let Some(mut node) = node.filter(|_| session.kind != HostedKind::Shell) else {
            return self
                .as_its_starter(session, |actor| {
                    self.host.forget_session(actor, &session.key)
                })
                .await;
        };
        if session.state.is_live() {
            node.stopped_by_update = true;
            self.store.update_node(&node)?;
            if let Some(canvas) = self.store.canvas(&node.canvas_id)? {
                let view = self.node_view(node, &canvas);
                self.node_announced(&view, &canvas, "node_changed");
            }
        }
        Ok(())
    }

    /// `ask` on behalf of the local operator: nobody asked for the update's
    /// gestures; refused to it, on behalf of who started the session.
    async fn as_its_starter(
        &self,
        session: &HostedSession,
        ask: impl Fn(&Actor) -> pdo_extension_kit::HostedGesture,
    ) -> Result<(), CanvasError> {
        match (
            gesture(ask(&Actor::LocalOperator)).await,
            &session.started_by,
        ) {
            (Err(CanvasError::Denied(_)), Some(starter)) => gesture(ask(starter)).await.map(|_| ()),
            (done, _) => done.map(|_| ()),
        }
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
        let view = self.node_view(node, &canvas);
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
        let works = match self.host.hosted_session(&node.id) {
            Some(session) => Place::of(&session.folder, None),
            None => Place::of(&self.folder_of(&node, canvas.project_id.as_deref()), None),
        };
        Some(preamble(&node, &canvas, &place, &works))
    }
}

/// What the agent of a node reads of where it works.
fn workplace_text(works: &Place) -> &'static str {
    match works {
        Place::Folder { .. } => {
            "You work in a folder of a person's machine, used as it is: what you change there is \
             changed for them too."
        }
        Place::Copy { .. } => {
            "You work in your own copy of a repository, on a new branch: nobody sees your files \
             while you work. Commit what should be kept: people read your work on that branch, or \
             in your live artifacts."
        }
        Place::Empty => {
            "You work in an empty folder of your own, without a repository. Set aside while you \
             wait, you may resume on another machine: you keep this conversation, not the files of \
             that folder. Write what must be kept in your live artifacts."
        }
    }
}

/// How the agent of a node sees its Canvas: the image as a file of the
/// daemon's machine where it reads them, else written by the command where the
/// agent is.
fn sight_text(works: &Place) -> String {
    let (whole, zone, selection) = if works.on_the_machine() {
        (
            "`pdo ext canvas view` writes a PNG of your whole canvas and prints its path and its \
             bounds (`x,y,w,h`, in canvas coordinates). Read that image file to see what is drawn.",
            "`pdo ext canvas view --zone x,y,w,h`",
            "the path of a PNG of a selection of the canvas: read that file",
        )
    } else {
        (
            "`pdo ext canvas view --out - > /tmp/canvas.png` writes a PNG of your whole canvas \
             where you are, and prints its bounds (`x,y,w,h`, in canvas coordinates). Read that \
             image file to see what is drawn. Without `--out -`, the file would be on another \
             machine than yours.",
            "`pdo ext canvas view --zone x,y,w,h --out - > /tmp/zone.png`",
            "a command `pdo ext canvas image <file> --node <node> > /tmp/<file>`, for a selection of the canvas: \
             run it, then read the image file it writes",
        )
    };
    format!(
        "- {whole} If it cannot tell which canvas is yours, name it: `pdo ext canvas view \
         <canvas>`.\n\
         - {zone} zooms on a zone within those bounds: use it to read small text or a detail.\n\
         - On the image, a node (you included) is a frame bearing its name.\n\
         - Someone may drop into your prompt {selection}: it is what they point at.\n"
    )
}

/// The preamble of the agent of `node`, on `canvas` (`place`: its Projet),
/// working in `works`.
pub fn preamble(node: &Node, canvas: &Canvas, place: &str, works: &Place) -> String {
    format!(
        "# You are a canvas node\n\
         \n\
         You are « {name} », an agent posed on the PDO canvas « {canvas} » ({place}, id \
         `{canvas_id}`): an infinite Excalidraw surface where people draw diagrams, keep notes \
         and to-do lists, and work with other agents, each in its own frame. Nobody waits for you \
         to complete: you run until someone terminates you, and you may be relaunched later with \
         this conversation.\n\
         \n\
         {workplace}\n\
         \n\
         ## See your canvas\n\
         \n\
         {sight}\
         \n\
         ## Live artifacts\n\
         \n\
         Write what people should follow while you work (a plan, notes, a report, an image) \
         as files in `$PDO_LIVE_DIR`: they show live in your node's detail and are kept when \
         you are set aside or relaunched. Your working folder is for the work itself.\n\
         \n\
         ## Waiting for someone\n\
         \n\
         When you need a person's answer, never wait silently: ask it through your harness's \
         native question tool if it has one (a dialog the person answers by picking an option). \
         Opening that dialog declares the wait, with its question, and the answer lifts it, by \
         a button or the arrow keys: do not run `pdo wait-user` before it, and do not also \
         write the question in text, only the context they need to choose.\n\
         Without such a tool, or for a question that does not fit the dialog (open, or with \
         long options), write it in text, then declare it with:\n\
         ```\n\
         pdo wait-user --message \"<your question, under 100 characters>\"\n\
         ```\n\
         The command returns at once: never block or poll for the answer.\n\
         Never refer the user to « my previous message »: they may not have it on screen. \
         Your node shows « Awaiting you » with your question until they answer, in the dialog \
         or in its terminal. If nobody answers for long, your place may go to others: you are \
         set aside, and resume this conversation with their answer.\n",
        name = node.name,
        canvas = canvas.name,
        canvas_id = canvas.id,
        workplace = workplace_text(works),
        sight = sight_text(works),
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

    fn session(id: &str, key: &str, run: Option<&str>) -> HostedSession {
        let mut session = HostedSession::new(id, crate::ID, key, HostedKind::Agent, "/w");
        session.run_id = run.map(str::to_string);
        session
    }

    #[test]
    fn the_agent_of_a_session_is_known_by_its_run_or_its_identity() {
        let sessions = [
            session("pdo-hosted-1a2b", "old", None),
            session("pdo-r1-__session__-iter-1", "n1", Some("r1")),
        ];
        let key = |actor: &Actor| session_of(actor, &sessions).map(|s| s.key.as_str());
        let identified = |id: &str| Actor::Identified {
            namespace: "iam".into(),
            id: id.into(),
        };
        assert_eq!(key(&identified("u-1@pdo-hosted-1a2b")), Some("old"));
        for id in [
            "u-1@pdo-r1-__session__-iter-1",
            "u-1@r1",
            "u-1@r1/__session__",
        ] {
            assert_eq!(key(&identified(id)), Some("n1"), "{id}");
        }
        let agent = |run: &str| Actor::Agent {
            run_id: run.into(),
            node_id: "__session__".into(),
        };
        assert_eq!(key(&agent("r1")), Some("n1"));
        for other in [
            agent("r2"),
            identified("alice@example.com"),
            Actor::LocalOperator,
        ] {
            assert_eq!(key(&other), None, "{other:?}");
        }
    }

    #[test]
    fn a_refusal_of_the_core_keeps_its_kind_and_its_sentence() {
        assert!(matches!(
            refused(HostedRefusal::new(409, "no Runner carries it")),
            CanvasError::Conflict(_)
        ));
        assert!(matches!(
            refused(HostedRefusal::new(403, "no")),
            CanvasError::Denied(_)
        ));
        let denied = pdo_extension_kit::Denied::new("missing right").saying("Ask a Maintainer.");
        match refused(HostedRefusal::refused(denied)) {
            CanvasError::Denied(denied) => assert_eq!(denied.sentence(), "Ask a Maintainer."),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_long_name_is_cut_to_what_the_core_takes() {
        assert_eq!(label(" Infra "), "Infra");
        let long = label(&"x".repeat(120));
        assert_eq!(long.chars().count(), Provenance::MAX_LABEL);
        assert!(long.ends_with("x…"));
    }

    const COPY: Place = Place::Copy {
        repository: None,
        branch: None,
    };
    const FOLDER: Place = Place::Folder { path: None };

    fn text(works: &Place) -> String {
        preamble(&agent_node(), &cockpit(), "in no project", works)
    }

    #[test]
    fn the_preamble_says_how_to_see_the_canvas() {
        for needle in [
            "« Infra »",
            "« Agent cockpit »",
            "id `c1`",
            "`pdo ext canvas view`",
            "--zone x,y,w,h`",
            "the path of a PNG of a selection",
            "$PDO_LIVE_DIR",
            "pdo wait-user",
        ] {
            let text = text(&FOLDER);
            assert!(text.contains(needle), "{needle} in {text}");
        }
    }

    #[test]
    fn away_from_the_machine_the_preamble_has_the_images_written_where_the_agent_is() {
        for works in [&COPY, &Place::Empty] {
            let text = text(works);
            for needle in [
                "`pdo ext canvas view --out - > /tmp/canvas.png`",
                "`pdo ext canvas view --zone x,y,w,h --out - > /tmp/zone.png`",
                "`pdo ext canvas image <file> --node <node> > /tmp/<file>`",
            ] {
                assert!(text.contains(needle), "{needle} in {text}");
            }
            assert!(!text.contains("prints its path"), "{text}");
        }
    }

    #[test]
    fn the_preamble_says_what_is_kept_of_where_it_works() {
        assert!(text(&COPY).contains("on a new branch"));
        assert!(text(&COPY).contains("Commit what should be kept"));
        assert!(text(&Place::Empty).contains("you keep this conversation, not the files"));
        assert!(text(&FOLDER).contains("used as it is"));
    }

    #[test]
    fn the_preamble_lets_the_dialog_declare_the_wait() {
        let text = text(&COPY);
        for needle in [
            "native question tool if it has one",
            "Opening that dialog declares the wait",
            "do not run `pdo wait-user` before it",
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
        assert!(!text.to_lowercase().contains("terminals"));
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
    fn a_node_is_guarded_only_out_of_its_default_folder() {
        let canvas = in_project("prj-1");
        assert_eq!(
            pilot_guard(Some("/srv"), &canvas),
            Some(machine_action(CHOOSE_FOLDER, &["prj-1"]))
        );
        // Outside any Projet: the Operation is in none.
        assert_eq!(
            pilot_guard(Some("/srv"), &cockpit()),
            Some(machine_action(CHOOSE_FOLDER, &[]))
        );
        assert_eq!(pilot_guard(None, &canvas), None);
    }

    fn agent_node() -> Node {
        Node {
            id: "n1".into(),
            canvas_id: "c1".into(),
            name: "Infra".into(),
            folder: None,
            copy: CopyChoice::default(),
            config: NodeConfig::default(),
            stopped_by_update: false,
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
}
