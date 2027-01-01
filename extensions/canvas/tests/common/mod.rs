//! The harness of the tests at the HTTP seam of `canvas`: the router as the
//! core nests it (`/ext/canvas`), a temporary SQLite database, and a fake
//! core Host (the `Host` the core gives `start`) that keeps what is published
//! to it, as `/ws` carries it. It also plays an extension of rights
//! (`member`, `instance_role`): a Rôle per Projet and one outside any Projet,
//! the least right among several Projets, Read / Write / Delete as an
//! identity extension gives them, without `canvas` naming it; and the named
//! actions of `canvas/machine` to a Maintainer only, as the defaults of such
//! an extension do. It holds the Sessions hébergées in memory, each a Run:
//! opened (or waiting for a place past the cap), set aside and resumed,
//! terminated, relaunched, configured, forgotten; and what is laid in their
//! input (`type_in_session`), under the Operation `session` × `type`. It may
//! refuse the folders of its machine (`refuse_paths`), as a core under a
//! floor does.
#![allow(dead_code)]

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

use pdo_ext_canvas::Canvas;
use pdo_extension_kit::axum::body::{to_bytes, Body};
use pdo_extension_kit::axum::http::{header, HeaderMap, Method, Request, StatusCode};
use pdo_extension_kit::axum::Router;
use pdo_extension_kit::serde_json::{self, json, Value};
use pdo_extension_kit::{
    Actor, ActorDisplay, Attributes, Authorization, EndReason, EntityRef, Extension,
    ExtensionContext, ExtensionEvent, Host, HostedAsidePhase, HostedConfig, HostedFolder,
    HostedGesture, HostedKind, HostedRefusal, HostedSession, HostedSessionChanged, HostedSetAside,
    HostedState, OpenSession, Operation, OperationApplied, ResourceKind, Verb, WaitReason,
};
use tower::ServiceExt;

/// The right of an Actor, in a Projet or outside any.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Reader,
    /// Write, without Delete.
    Developer,
    /// Write and Delete.
    Maintainer,
}

impl Role {
    fn allows(self, operation: &Operation) -> bool {
        let verb = &operation.verb;
        // What a node reaches of the machine: a Maintainer's, by default.
        if operation.resource.wire_name() == "canvas/machine" && *verb != Verb::Read {
            return self == Role::Maintainer;
        }
        match (self, verb) {
            (_, Verb::Read) => true,
            (Role::Reader, _) => false,
            (Role::Developer, Verb::Delete) => false,
            _ => true,
        }
    }
}

#[derive(Debug, Clone, Default)]
struct Grants {
    projects: HashMap<String, Role>,
    instance: Option<Role>,
}

impl Grants {
    /// Every Projet of the Operation must allow it; outside any, the
    /// instance role. A refusal says, for a person, what they cannot do and
    /// whom to ask ([`refused_in`], [`REFUSED_OUTSIDE`]); a non-member's has
    /// no sentence (the core's generic one stands in).
    fn decide(&self, operation: &Operation) -> Authorization {
        if operation.projects.is_empty() {
            return match self.instance {
                Some(role) if role.allows(operation) => Authorization::Allow,
                _ => {
                    Authorization::deny("missing right outside any Project").saying(REFUSED_OUTSIDE)
                }
            };
        }
        for project in &operation.projects {
            match self.projects.get(project) {
                Some(role) if role.allows(operation) => {}
                Some(_) => {
                    return Authorization::deny(format!("missing right in {project}"))
                        .saying(refused_in(project))
                }
                None => return Authorization::deny(format!("not a member of {project}")),
            }
        }
        Authorization::Allow
    }
}

/// The sentence of a refusal outside any Projet.
pub const REFUSED_OUTSIDE: &str = "You can't do this outside a Project. Ask an administrator.";

/// The sentence of a refusal in `project`, to a member.
pub fn refused_in(project: &str) -> String {
    format!("You can't do this in Project {project}. Ask a Maintainer of {project}.")
}

/// A core Host that keeps everything, names the Projets it is told of and
/// decides as an extension of rights for the Actors given a role (the others
/// may do everything).
#[derive(Default)]
pub struct FakeHost {
    grants: Mutex<HashMap<String, Grants>>,
    asked: Mutex<Vec<(Actor, Operation)>>,
    published: Mutex<Vec<Value>>,
    projects: Mutex<HashMap<String, String>>,
    /// The core knows only the Projets it was told of (`project`); by
    /// default, any id is a Projet named after it.
    strict_projects: Mutex<bool>,
    /// The Sessions hébergées of `canvas`, in the order they were opened.
    sessions: Mutex<Vec<HostedSession>>,
    /// Each opening asked, as asked.
    opened: Mutex<Vec<(Actor, OpenSession)>>,
    /// The primary repository of the Projets that have one.
    repositories: Mutex<HashMap<String, String>>,
    /// How many sessions hold a place at once; no limit by default.
    cap: Mutex<Option<usize>>,
    /// Why no session opens in a folder of the machine, when none does.
    path_refused: Mutex<Option<String>>,
    /// What a session set aside was resumed with, by its key, in order.
    resumed: Mutex<Vec<(Actor, String, Option<String>)>>,
    /// The core refuses to forget a session.
    no_forgetting: Mutex<bool>,
    /// The core refuses to terminate a session (the Operation denied).
    no_termination: Mutex<bool>,
    /// What was laid in the input of a session, by its key, in order.
    typed: Mutex<Vec<(Actor, String, String)>>,
    /// The core predates the Garde de pilotage: it drops the one asked.
    drops_pilot_guard: Mutex<bool>,
    /// The sessions forgotten, by key, in order.
    forgotten: Mutex<Vec<String>>,
}

/// Where a session works on a Runner, as the daemon mirrors it.
pub const MIRROR: &str = "/home/pdo/.pdo/runs";

/// Why no session opens in a folder of the machine, under [`FakeHost::refuse_paths`].
pub const PATH_REFUSED: &str =
    "a session does not open in a folder of the daemon's machine: open it on a repository";

/// The home folder of the fake daemon.
pub const HOME: &str = "/home/pdo";

fn ready(result: Result<HostedSession, HostedRefusal>) -> HostedGesture {
    Box::pin(std::future::ready(result))
}

fn key(actor: &Actor) -> String {
    serde_json::to_string(actor).unwrap()
}

impl FakeHost {
    /// `actor` has `role` in `project`; once an Actor has a role, whatever it
    /// is not given is refused.
    pub fn member(&self, actor: &Actor, project: &str, role: Role) {
        self.grants
            .lock()
            .unwrap()
            .entry(key(actor))
            .or_default()
            .projects
            .insert(project.to_string(), role);
    }

    /// The role of `actor` outside any Projet.
    pub fn instance_role(&self, actor: &Actor, role: Option<Role>) {
        self.grants
            .lock()
            .unwrap()
            .entry(key(actor))
            .or_default()
            .instance = role;
    }

    /// The core knows the Projet `id` under `name`.
    pub fn project(&self, id: &str, name: &str) {
        self.projects
            .lock()
            .unwrap()
            .insert(id.to_string(), name.to_string());
    }

    /// From now on, the core knows only the Projets declared by `project`.
    pub fn only_declared_projects(&self) {
        *self.strict_projects.lock().unwrap() = true;
    }

    pub fn asked(&self) -> Vec<(Actor, Operation)> {
        self.asked.lock().unwrap().clone()
    }

    /// What left for `/ws`, in order: the events of `canvas` in the core's
    /// envelope, and the `operation_applied`.
    pub fn published(&self) -> Vec<Value> {
        self.published.lock().unwrap().clone()
    }

    /// The `name` of each event of `canvas`, or `operation_applied`.
    pub fn published_names(&self) -> Vec<String> {
        self.published()
            .iter()
            .map(|e| match e["type"].as_str() {
                Some("extension_event") => e["name"].as_str().unwrap().to_string(),
                other => other.unwrap_or_default().to_string(),
            })
            .collect()
    }

    /// The Projet `id` has `path` as its primary repository.
    pub fn repository(&self, id: &str, path: &str) {
        self.repositories
            .lock()
            .unwrap()
            .insert(id.to_string(), path.to_string());
    }

    /// No session opens in a folder of the machine from now on, or one does
    /// again.
    pub fn refuse_paths(&self, refuse: bool) {
        *self.path_refused.lock().unwrap() = refuse.then(|| PATH_REFUSED.to_string());
    }

    /// The session `key` was recorded before the sessions were Runs.
    pub fn of_before(&self, key: &str) {
        self.change(key, |session| {
            session.id = format!("pdo-hosted-{}", &key[..8.min(key.len())]);
            session.run_id = None;
        });
    }

    /// The core holds `session` too, whatever opened it.
    pub fn hold(&self, session: HostedSession) {
        self.sessions.lock().unwrap().push(session);
    }

    /// The session `key` gave its place back while it waited with `question`:
    /// the event `on_event` receives.
    pub fn set_aside(&self, key: &str, question: &str) -> Value {
        self.change(key, |session| {
            session.state = HostedState::AwaitingUser;
            session.wait_message = Some(question.to_string());
            session.set_aside = Some(HostedSetAside::new("2027-01-01T10:00:00Z"));
        })
    }

    /// What the session `key` was resumed with, in order, by whom.
    pub fn resumed(&self, key: &str) -> Vec<(Actor, Option<String>)> {
        let resumed = self.resumed.lock().unwrap();
        let of_key = resumed.iter().filter(|(_, k, _)| k == key);
        of_key
            .map(|(actor, _, answer)| (actor.clone(), answer.clone()))
            .collect()
    }

    /// The core refuses (or no longer refuses) to forget the sessions.
    pub fn refuse_forgetting(&self, refuse: bool) {
        *self.no_forgetting.lock().unwrap() = refuse;
    }

    fn change(&self, key: &str, change: impl FnOnce(&mut HostedSession)) -> Value {
        let mut sessions = self.sessions.lock().unwrap();
        let session = sessions
            .iter_mut()
            .find(|s| s.key == key)
            .expect("a session");
        change(session);
        HostedSessionChanged::new(session.clone()).to_event()
    }

    /// At most `cap` sessions hold a place at once: the next one waits.
    pub fn cap(&self, cap: usize) {
        *self.cap.lock().unwrap() = Some(cap);
    }

    /// The openings asked, as asked.
    pub fn opened(&self) -> Vec<(Actor, OpenSession)> {
        self.opened.lock().unwrap().clone()
    }

    /// The session `key`, as the core holds it.
    pub fn session(&self, key: &str) -> Option<HostedSession> {
        self.sessions
            .lock()
            .unwrap()
            .iter()
            .find(|s| s.key == key)
            .cloned()
    }

    /// The core changes the state of the session `key` (its agent waits, its
    /// process exits…): the event `on_event` receives.
    pub fn set_state(&self, key: &str, state: HostedState, message: Option<&str>) -> Value {
        self.change(key, |session| {
            session.state = state;
            session.wait_message = message.map(str::to_string);
            session.waiting = None;
            if state == HostedState::Ended {
                session.end_reason = Some(EndReason::Exited);
            }
        })
    }

    fn live_count(&self) -> usize {
        self.sessions
            .lock()
            .unwrap()
            .iter()
            .filter(|s| s.state.is_live())
            .count()
    }

    /// `session`, started: it runs, or waits for a place when none is left.
    fn start(&self, session: &mut HostedSession) {
        let full = self
            .cap
            .lock()
            .unwrap()
            .is_some_and(|cap| self.live_count() >= cap);
        session.end_reason = None;
        session.waiting = full.then(|| {
            WaitReason::new("Every Runner that can carry it is full").with_remedy("Add a Runner")
        });
        session.state = match full {
            true => HostedState::Starting,
            false => HostedState::Running,
        };
    }

    /// The core refuses (or no longer refuses) to terminate the sessions.
    pub fn refuse_termination(&self, refuse: bool) {
        *self.no_termination.lock().unwrap() = refuse;
    }

    /// What was laid in the input of the session `key`, in order, by whom.
    pub fn typed(&self, key: &str) -> Vec<(Actor, String)> {
        self.typed
            .lock()
            .unwrap()
            .iter()
            .filter(|(_, k, _)| k == key)
            .map(|(actor, _, text)| (actor.clone(), text.clone()))
            .collect()
    }

    /// The core predates (or no longer predates) the Garde de pilotage: it
    /// opens a session without the guard asked, and says none.
    pub fn drop_pilot_guard(&self, drop: bool) {
        *self.drops_pilot_guard.lock().unwrap() = drop;
    }

    /// The core records a session as an older one did: without a guard.
    pub fn unguard(&self, key: &str) {
        let mut sessions = self.sessions.lock().unwrap();
        let session = sessions
            .iter_mut()
            .find(|s| s.key == key)
            .expect("a session");
        session.pilot_guard = None;
    }

    /// The keys of the sessions forgotten, in order.
    pub fn forgotten(&self) -> Vec<String> {
        self.forgotten.lock().unwrap().clone()
    }

    pub fn clear(&self) {
        self.published.lock().unwrap().clear();
        self.asked.lock().unwrap().clear();
    }
}

impl Host for FakeHost {
    fn authorize(&self, actor: &Actor, operation: &Operation) -> Authorization {
        self.asked
            .lock()
            .unwrap()
            .push((actor.clone(), operation.clone()));
        match self.grants.lock().unwrap().get(&key(actor)) {
            Some(grants) => grants.decide(operation),
            None => Authorization::Allow,
        }
    }

    fn publish(&self, event: ExtensionEvent) {
        self.published
            .lock()
            .unwrap()
            .push(event.to_event("canvas"));
    }

    fn applied(&self, applied: OperationApplied) {
        self.published.lock().unwrap().push(applied.to_event());
    }

    fn on_create(&self, _actor: &Actor, _entity: &EntityRef) -> Attributes {
        Attributes::new()
    }

    /// An identified user shows as its id, capitalized (`camille`: «
    /// Camille »); the others as nothing.
    fn display_name(&self, actor: &Actor) -> Option<ActorDisplay> {
        match actor {
            Actor::Identified { id, .. } => {
                let mut name = id.clone();
                if let Some(first) = name.get_mut(0..1) {
                    first.make_ascii_uppercase();
                }
                Some(ActorDisplay::new(name))
            }
            _ => None,
        }
    }

    fn open_session(&self, actor: &Actor, open: OpenSession) -> HostedGesture {
        self.opened
            .lock()
            .unwrap()
            .push((actor.clone(), open.clone()));
        if self.session(&open.key).is_some() {
            return ready(Err(HostedRefusal::new(
                409,
                format!("hosted session `{}` exists already", open.key),
            )));
        }
        let bad = |message: String| ready(Err(HostedRefusal::new(400, message)));
        if open.kind == HostedKind::Shell {
            return bad("a session is the work of an agent".into());
        }
        if let Some(refused) = open.display_refusal() {
            return bad(refused);
        }
        let project = open.project.clone();
        let primary = project
            .as_ref()
            .and_then(|p| self.repositories.lock().unwrap().get(p).cloned());
        let run = format!("run-{}", &open.key[..8.min(open.key.len())]);
        let mut folder = open.folder.clone();
        if folder == HostedFolder::Unset {
            folder = match &primary {
                Some(_) => HostedFolder::ProjectRepo,
                None => HostedFolder::Home,
            };
        }
        let on_the_machine = !matches!(
            folder,
            HostedFolder::RepositoryCopy { .. } | HostedFolder::Empty
        );
        if on_the_machine {
            if let Some(reason) = self.hosted_path_refused() {
                return ready(Err(HostedRefusal::new(409, reason)));
            }
        }
        let cwd = match &folder {
            HostedFolder::Path { path } => path.clone(),
            HostedFolder::ProjectRepo => primary.clone().unwrap_or_default(),
            HostedFolder::Home => HOME.to_string(),
            HostedFolder::RepositoryCopy { repository, .. } => {
                let Some(project) = project else {
                    return bad("a repository of a project was asked for, in none".into());
                };
                let Some(primary) = primary else {
                    return bad(format!(
                        "project `{project}` has no repository: add one to it"
                    ));
                };
                // The Projets of the tests have one repository.
                if let Some(other) = repository.as_ref().filter(|r| **r != primary) {
                    return bad(format!(
                        "repository `{other}` is not a member of project `{project}`"
                    ));
                }
                format!("{MIRROR}/{run}/worktree")
            }
            _ => format!("{MIRROR}/{run}/work"),
        };
        let mut session = HostedSession::new(
            format!("pdo-{run}-__session__-iter-1"),
            "canvas",
            &open.key,
            open.kind,
            cwd,
        );
        session.config = open.config.clone();
        session.folder = folder;
        session.run_id = Some(run);
        session.project = open.project.clone();
        session.started_by = Some(actor.clone());
        self.start(&mut session);
        if !*self.drops_pilot_guard.lock().unwrap() {
            session.pilot_guard = open.pilot_guard.clone();
        }
        self.sessions.lock().unwrap().push(session.clone());
        ready(Ok(session))
    }

    fn hosted_session(&self, key: &str) -> Option<HostedSession> {
        self.session(key)
    }

    fn hosted_sessions(&self) -> Vec<HostedSession> {
        self.sessions.lock().unwrap().clone()
    }

    fn terminate_session(&self, _actor: &Actor, key: &str) -> HostedGesture {
        if *self.no_termination.lock().unwrap() {
            return ready(Err(HostedRefusal::new(
                403,
                "operation refused: not yours to end",
            )));
        }
        let mut sessions = self.sessions.lock().unwrap();
        let Some(session) = sessions.iter_mut().find(|s| s.key == key) else {
            return ready(Err(HostedRefusal::new(404, "no such session")));
        };
        if session.state.is_live() {
            session.state = HostedState::Ended;
            session.end_reason = Some(EndReason::Terminated);
            session.wait_message = None;
            session.waiting = None;
            session.set_aside = None;
        }
        ready(Ok(session.clone()))
    }

    fn relaunch_session(&self, actor: &Actor, key: &str) -> HostedGesture {
        if self.session(key).is_some_and(|s| s.state.is_live()) {
            return ready(Err(HostedRefusal::new(409, "the session is not ended")));
        }
        let Some(mut session) = self.session(key) else {
            return ready(Err(HostedRefusal::new(404, "no such session")));
        };
        if session.kind == HostedKind::Shell {
            return ready(Err(HostedRefusal::new(
                400,
                "a session is the work of an agent",
            )));
        }
        self.start(&mut session);
        session.started_by = Some(actor.clone());
        self.change(key, |held| *held = session.clone());
        ready(Ok(session))
    }

    fn hosted_path_refused(&self) -> Option<String> {
        self.path_refused.lock().unwrap().clone()
    }

    /// As the core does: a session set aside only; it runs again with its
    /// answer, or waits for a place.
    fn resume_session(&self, actor: &Actor, key: &str, answer: Option<&str>) -> HostedGesture {
        let Some(mut session) = self.session(key) else {
            return ready(Err(HostedRefusal::new(404, "no such session")));
        };
        let Some(mut aside) = session.set_aside.take() else {
            return ready(Err(HostedRefusal::new(409, "the session is not set aside")));
        };
        self.resumed.lock().unwrap().push((
            actor.clone(),
            key.to_string(),
            answer.map(str::to_string),
        ));
        // The session itself is among the live ones.
        let full = self
            .cap
            .lock()
            .unwrap()
            .is_some_and(|cap| self.live_count() > cap);
        if full {
            aside.phase = HostedAsidePhase::Waiting;
            aside.answered = answer.is_some();
            session.set_aside = Some(aside);
            session.waiting = Some(WaitReason::new("Every Runner that can carry it is full"));
        } else {
            session.state = HostedState::Running;
            session.wait_message = None;
        }
        self.change(key, |held| *held = session.clone());
        ready(Ok(session))
    }

    /// As the core does: an ended session only, its record erased and its
    /// key free again.
    fn forget_session(&self, _actor: &Actor, key: &str) -> HostedGesture {
        if *self.no_forgetting.lock().unwrap() {
            return ready(Err(HostedRefusal::new(
                403,
                "operation refused: not yours to forget",
            )));
        }
        let mut sessions = self.sessions.lock().unwrap();
        let Some(at) = sessions.iter().position(|s| s.key == key) else {
            return ready(Err(HostedRefusal::new(404, "no such session")));
        };
        if sessions[at].state.is_live() {
            return ready(Err(HostedRefusal::new(409, "the session is not ended")));
        }
        self.forgotten.lock().unwrap().push(key.to_string());
        ready(Ok(sessions.remove(at)))
    }

    fn configure_session(&self, _actor: &Actor, key: &str, config: HostedConfig) -> HostedGesture {
        let mut sessions = self.sessions.lock().unwrap();
        let Some(session) = sessions.iter_mut().find(|s| s.key == key) else {
            return ready(Err(HostedRefusal::new(404, "no such session")));
        };
        if session.kind == HostedKind::Shell {
            return ready(Err(HostedRefusal::new(400, "a shell has no configuration")));
        }
        session.config = config;
        ready(Ok(session.clone()))
    }

    /// As the core does: the Operation `session` × `type` on the session, in
    /// its Projet, then the text laid in a live session only.
    fn type_in_session(&self, actor: &Actor, key: &str, text: &str) -> HostedGesture {
        if text.is_empty() {
            return ready(Err(HostedRefusal::new(400, "there is no text to lay")));
        }
        let Some(session) = self.session(key) else {
            return ready(Err(HostedRefusal::new(404, "no such session")));
        };
        let operation = Operation::new(ResourceKind::Session, Verb::Action("type".into()))
            .on(&session.id)
            .in_projects(session.project.clone());
        if let Authorization::Deny { reason, .. } = self.authorize(actor, &operation) {
            return ready(Err(HostedRefusal::new(
                403,
                format!("operation refused: {reason}"),
            )));
        }
        let running = matches!(
            session.state,
            HostedState::Running | HostedState::AwaitingUser
        );
        if !running || session.set_aside.is_some() {
            return ready(Err(HostedRefusal::new(
                409,
                format!("the hosted session `{key}` is not running"),
            )));
        }
        self.typed
            .lock()
            .unwrap()
            .push((actor.clone(), key.to_string(), text.to_string()));
        ready(Ok(session))
    }

    fn project_name(&self, project_id: &str) -> Option<String> {
        let known = self.projects.lock().unwrap().get(project_id).cloned();
        if known.is_some() || *self.strict_projects.lock().unwrap() {
            return known;
        }
        Some(project_id.to_string())
    }
}

/// `canvas` started on `folder`, its routes nested as the core does; also
/// the extension.
pub fn start(folder: &Path, host: Arc<FakeHost>) -> (Arc<Canvas>, Router) {
    let canvas = Arc::new(Canvas::new());
    canvas.start(&ExtensionContext::new(folder).with_host(host));
    let router = Router::new().nest(
        "/ext/canvas",
        canvas.routes().expect("canvas serves routes"),
    );
    (canvas, router)
}

/// A client of the API, on behalf of one Actor.
#[derive(Clone)]
pub struct Client {
    pub router: Router,
    pub actor: Option<Actor>,
}

impl Client {
    pub fn new(router: Router) -> Self {
        Self {
            router,
            actor: None,
        }
    }

    /// The next calls come from `actor`, as if the core had identified it.
    pub fn as_actor(&self, actor: Actor) -> Self {
        Self {
            router: self.router.clone(),
            actor: Some(actor),
        }
    }

    /// A request, and the whole answer: status, headers, body.
    pub async fn send(
        &self,
        method: Method,
        uri: &str,
        content_type: Option<&str>,
        body: Vec<u8>,
    ) -> (StatusCode, HeaderMap, Vec<u8>) {
        let mut request = Request::builder().method(method).uri(uri);
        if let Some(content_type) = content_type {
            request = request.header(header::CONTENT_TYPE, content_type);
        }
        let mut request = request.body(Body::from(body)).unwrap();
        if let Some(actor) = &self.actor {
            request.extensions_mut().insert(actor.clone());
        }
        let response = self.router.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let headers = response.headers().clone();
        let bytes = to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap()
            .to_vec();
        (status, headers, bytes)
    }

    pub async fn raw(
        &self,
        method: Method,
        uri: &str,
        content_type: Option<&str>,
        body: Vec<u8>,
    ) -> (StatusCode, Vec<u8>, Option<String>) {
        let (status, headers, bytes) = self.send(method, uri, content_type, body).await;
        let content_type = headers
            .get(header::CONTENT_TYPE)
            .map(|v| v.to_str().unwrap().to_string());
        (status, bytes, content_type)
    }

    pub async fn call(
        &self,
        method: Method,
        uri: &str,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let (status, bytes, _) = match body {
            Some(body) => {
                self.raw(
                    method,
                    uri,
                    Some("application/json"),
                    body.to_string().into_bytes(),
                )
                .await
            }
            None => self.raw(method, uri, None, Vec::new()).await,
        };
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    pub async fn get(&self, uri: &str) -> (StatusCode, Value) {
        self.call(Method::GET, uri, None).await
    }
    pub async fn post(&self, uri: &str, body: Value) -> (StatusCode, Value) {
        self.call(Method::POST, uri, Some(body)).await
    }
    pub async fn patch(&self, uri: &str, body: Value) -> (StatusCode, Value) {
        self.call(Method::PATCH, uri, Some(body)).await
    }
    pub async fn put(&self, uri: &str, body: Value) -> (StatusCode, Value) {
        self.call(Method::PUT, uri, Some(body)).await
    }
    pub async fn delete(&self, uri: &str) -> (StatusCode, Value) {
        self.call(Method::DELETE, uri, None).await
    }

    /// Creates a Canvas and gives its id.
    pub async fn canvas(&self, name: &str, project: Option<&str>) -> String {
        let (status, canvas) = self
            .post(
                "/ext/canvas/v1/canvases",
                json!({ "name": name, "project_id": project }),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{canvas}");
        canvas["id"].as_str().unwrap().to_string()
    }

    /// The names of the listed Canvases (`/v1/canvases` or `/v1/trash`).
    pub async fn names(&self, uri: &str) -> Vec<String> {
        let (status, list) = self.get(uri).await;
        assert_eq!(status, StatusCode::OK, "{list}");
        list.as_array()
            .unwrap()
            .iter()
            .map(|c| c["name"].as_str().unwrap().to_string())
            .collect()
    }
}

/// A client of a fresh `canvas`, with its Host.
pub fn client(folder: &Path) -> (Client, Arc<FakeHost>) {
    let host = Arc::new(FakeHost::default());
    let (_, router) = start(folder, host.clone());
    (Client::new(router), host)
}

/// An Element as Excalidraw writes it.
pub fn element(id: &str, kind: &str, version: i64, nonce: i64, index: &str) -> Value {
    json!({
        "id": id, "type": kind, "x": 10, "y": 20, "width": 100, "height": 50,
        "version": version, "versionNonce": nonce, "index": index, "isDeleted": false,
        "strokeColor": "#1e1e1e", "backgroundColor": "transparent",
    })
}

/// A user identified by an identity extension.
pub fn user(id: &str) -> Actor {
    Actor::Identified {
        namespace: "iam".into(),
        id: id.into(),
    }
}

/// The SVG Excalidraw 0.18 exports of a scene (`exportToSvg`, padding 10): a
/// 400x160 rectangle and, inside it, the text « Sign-up funnel » in
/// Excalifont, at 20 px. The browser sends it without its fonts.
pub fn excalidraw_svg() -> String {
    r##"<svg version="1.1" xmlns="http://www.w3.org/2000/svg" viewBox="0 0 420 180" width="420" height="180"><!-- svg-source:excalidraw --><metadata></metadata><defs><style class="style-fonts">
      </style></defs><rect x="0" y="0" width="420" height="180" fill="#ffffff"></rect><g stroke-linecap="round" transform="translate(10 10) rotate(0 200 80)"><path d="M0 0 L400 0 L400 160 L0 160 Z" stroke="#1e1e1e" stroke-width="2" fill="none"></path></g><g transform="translate(40 60) rotate(0 70 12.5)"><text x="0" y="17.62" font-family="Excalifont, Xiaolai, Segoe UI Emoji" font-size="20px" fill="#1e1e1e" text-anchor="start" style="white-space: pre;" direction="ltr" dominant-baseline="alphabetic">Sign-up funnel</text></g></svg>"##
        .to_string()
}

/// Where [`excalidraw_svg`] lies in the tests' Canvas: its top left corner.
pub const SVG_ORIGIN: (f64, f64) = (-100.0, 50.0);

/// A browser changes the rectangle of Canvas `id`, then sends the image of
/// that new version of the scene; gives the version.
pub async fn draw(api: &Client, id: &str) -> i64 {
    let (_, canvas) = api.get(&format!("/ext/canvas/v1/canvases/{id}")).await;
    let next = canvas["scene_version"].as_i64().unwrap() + 1;
    let (status, saved) = api
        .post(
            &format!("/ext/canvas/v1/canvases/{id}/scene"),
            json!({ "elements": [element("r1", "rectangle", next, 1, "a0")] }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    let version = saved["scene_version"].as_i64().unwrap();
    let (status, kept) = api
        .put(
            &format!("/ext/canvas/v1/canvases/{id}/render"),
            json!({
                "scene_version": version, "x": SVG_ORIGIN.0, "y": SVG_ORIGIN.1,
                "svg": excalidraw_svg(),
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{kept}");
    version
}
