//! Room on a fake core: its routes as the core nests them, under `/ext/room`,
//! a PDO home in a temporary folder, and a [`FakeHost`] that holds the Sessions
//! hébergées in memory and checks the Operations the core checks.
#![allow(dead_code)]

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, Weak};

use pdo_ext_room::site::{Answer, Ask};
use pdo_ext_room::sound::machine::Machine;
use pdo_ext_room::Room;
use pdo_extension_kit::axum::body::{to_bytes, Body};
use pdo_extension_kit::axum::http::{header, Method, Request, Response, StatusCode};
use pdo_extension_kit::axum::middleware::{self, Next};
use pdo_extension_kit::axum::Router;
use pdo_extension_kit::serde_json::{self, json, Value};
use pdo_extension_kit::{
    Actor, ActorDisplay, Attributes, Authorization, CliInvocation, CliOutput, EndReason, EntityRef,
    Extension, ExtensionContext, ExtensionEvent, Host, HostedGesture, HostedRefusal, HostedSession,
    HostedSessionChanged, HostedState, NodeEnv, OpenSession, Operation, OperationApplied,
    PublicUrlRead, ResourceKind, SessionKind, SessionLaunch, SessionRef, Verb,
};
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::{self, client::IntoClientRequest};
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};
use tower::ServiceExt;

/// The sentence of the fake extension of rights.
pub const REFUSED: &str = "You can't do this here. Ask a Maintainer.";

/// What `actor` may not do: `resource`, `verb`, in `project` (`None`: anywhere).
struct Forbidden {
    actor: Actor,
    resource: ResourceKind,
    verb: Verb,
    project: Option<String>,
}

#[derive(Default)]
pub struct FakeHost {
    sessions: Mutex<Vec<HostedSession>>,
    forbidden: Mutex<Vec<Forbidden>>,
    full: Mutex<bool>,
    applied: Mutex<Vec<OperationApplied>>,
    /// The people an extension of identity names.
    names: Mutex<HashMap<Actor, String>>,
    /// The Public URL; the core's default when empty.
    public_url: Mutex<Option<String>>,
    /// The home folder of the sessions.
    home: PathBuf,
    /// Claude Code is left before it writes the conversation.
    speechless: Mutex<bool>,
    /// The Claude Code of each session, by id: it ends with its input.
    claudes: Mutex<HashMap<String, Child>>,
    /// The extension, asked for the variables of each session launched.
    room: Mutex<Weak<Room>>,
    /// The variables of the sessions, by id.
    variables: Mutex<HashMap<String, NodeEnv>>,
}

/// The sessions of every test have their own id: Room looks for their processes
/// in the whole machine.
fn new_id() -> String {
    static LAST: AtomicUsize = AtomicUsize::new(0);
    let n = LAST.fetch_add(1, Ordering::Relaxed);
    format!("pdo-hosted-test-{}-{n}", std::process::id())
}

pub fn action(name: &str) -> Verb {
    Verb::Action(name.into())
}

impl FakeHost {
    pub fn forbid(&self, actor: &Actor, resource: ResourceKind, verb: Verb, project: Option<&str>) {
        self.forbidden.lock().unwrap().push(Forbidden {
            actor: actor.clone(),
            resource,
            verb,
            project: project.map(str::to_string),
        });
    }

    /// Lifts everything that was forbidden.
    pub fn allow_all(&self) {
        self.forbidden.lock().unwrap().clear();
    }

    pub fn name(&self, actor: &Actor, name: &str) {
        let mut names = self.names.lock().unwrap();
        names.insert(actor.clone(), name.into());
    }

    /// The process of the Claude Code of the session `id`.
    pub fn claude(&self, id: &str) -> u32 {
        self.claudes.lock().unwrap()[id].id()
    }

    /// The Cap de sessions concurrentes is reached.
    pub fn fill_the_cap(&self) {
        *self.full.lock().unwrap() = true;
    }

    /// People open this PDO at `url`.
    pub fn served_at(&self, url: &str) {
        *self.public_url.lock().unwrap() = Some(url.into());
    }

    /// The sessions opened from now on end on Claude Code's first question, or
    /// do not.
    pub fn speechless(&self, speechless: bool) {
        *self.speechless.lock().unwrap() = speechless;
    }

    /// Where Claude Code writes the conversation of the session `id`.
    fn transcript(&self, id: &str) -> PathBuf {
        let folder = self.home.join(".claude/projects/-work-repo");
        folder.join(format!("{id}.jsonl"))
    }

    /// Claude Code, as the Harnais vocal launches it with `arguments`.
    fn run_claude(&self, id: &str, arguments: &[&str]) {
        let claude = Command::new("sh")
            .args(["-c", "read _", "claude"])
            .args(arguments)
            .env_remove("CLAUDE_CONFIG_DIR")
            .env("HOME", &self.home)
            .env("PDO_SESSION_ID", id)
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        self.claudes.lock().unwrap().insert(id.into(), claude);
    }

    fn end_claude(&self, id: &str) {
        if let Some(mut claude) = self.claudes.lock().unwrap().remove(id) {
            claude.kill().unwrap();
            claude.wait().unwrap();
        }
    }

    /// The variables the extension gave to the session `id`.
    pub fn variables(&self, id: &str) -> NodeEnv {
        self.variables.lock().unwrap()[id].clone()
    }

    /// The core asks the extension for its variables, then launches.
    fn launch(&self, id: &str, key: &str) {
        let session = SessionRef::new(id, SessionKind::Hosted).hosted_by("room", key);
        let room = self.room.lock().unwrap().upgrade();
        let given = room.map(|room| room.session_env(&SessionLaunch::new(session)));
        let mut variables = self.variables.lock().unwrap();
        variables.insert(id.to_string(), given.unwrap_or_default());
    }

    /// From now on, the sessions are launched without asking the extension: it
    /// does not answer.
    pub fn without_the_extension(&self) {
        *self.room.lock().unwrap() = Weak::new();
    }

    pub fn applied_operations(&self) -> Vec<Operation> {
        let applied = self.applied.lock().unwrap();
        applied.iter().map(|a| a.operation.clone()).collect()
    }

    /// The session `key` goes to `state`: the event of the core.
    pub fn set_state(&self, key: &str, state: HostedState) -> Value {
        let session = self
            .change(key, |session| session.state = state)
            .expect("a session");
        if !state.is_live() {
            self.end_claude(&session.id);
        }
        HostedSessionChanged::new(session).to_event()
    }

    pub fn hosted_session_of(&self, key: &str) -> HostedSession {
        self.hosted_session(key).expect("a session")
    }

    fn change(&self, key: &str, change: impl FnOnce(&mut HostedSession)) -> Option<HostedSession> {
        let mut sessions = self.sessions.lock().unwrap();
        let session = sessions.iter_mut().find(|s| s.key == key)?;
        change(session);
        Some(session.clone())
    }

    /// What the core does first on a gesture: the session, then the rights.
    fn guarded(
        &self,
        actor: &Actor,
        key: &str,
        verb: &str,
    ) -> Result<HostedSession, HostedRefusal> {
        let session = self
            .hosted_session(key)
            .ok_or_else(|| HostedRefusal::new(404, "no such hosted session"))?;
        let operation = Operation::new(ResourceKind::Session, action(verb))
            .on(&session.id)
            .in_projects(session.project.clone());
        self.authorize(actor, &operation).into_result()?;
        Ok(session)
    }

    fn opened(&self, actor: &Actor, open: OpenSession) -> Result<HostedSession, HostedRefusal> {
        let operation =
            Operation::new(ResourceKind::Session, action("open")).in_projects(open.project.clone());
        self.authorize(actor, &operation).into_result()?;
        if self.hosted_session(&open.key).is_some() {
            return Err(HostedRefusal::new(409, "the key is taken"));
        }
        if *self.full.lock().unwrap() {
            return Err(HostedRefusal::new(
                409,
                "session cap reached (1/1 live sessions)",
            ));
        }
        let id = new_id();
        self.launch(&id, &open.key);
        self.run_claude(&id, &["--session-id", &id]);
        let mut sessions = self.sessions.lock().unwrap();
        if !*self.speechless.lock().unwrap() {
            let transcript = self.transcript(&id);
            std::fs::create_dir_all(transcript.parent().unwrap()).unwrap();
            std::fs::write(transcript, "{}\n").unwrap();
        }
        let mut session = HostedSession::new(id, "room", open.key, open.kind, "/work/repo");
        session.config = open.config;
        session.folder = open.folder;
        session.project = open.project;
        session.started_by = Some(actor.clone());
        session.state = HostedState::Running;
        sessions.push(session.clone());
        Ok(session)
    }
}

fn answer(result: Result<HostedSession, HostedRefusal>) -> HostedGesture {
    Box::pin(std::future::ready(result))
}

impl Host for FakeHost {
    fn authorize(&self, actor: &Actor, operation: &Operation) -> Authorization {
        let refused = self.forbidden.lock().unwrap().iter().any(|f| {
            f.actor == *actor
                && f.resource == operation.resource
                && f.verb == operation.verb
                && f.project
                    .as_ref()
                    .is_none_or(|p| operation.projects.contains(p))
        });
        if refused {
            Authorization::deny("forbidden").saying(REFUSED)
        } else {
            Authorization::Allow
        }
    }

    fn publish(&self, _event: ExtensionEvent) {}

    fn applied(&self, applied: OperationApplied) {
        self.applied.lock().unwrap().push(applied);
    }

    fn on_create(&self, _actor: &Actor, _entity: &EntityRef) -> Attributes {
        Attributes::new()
    }

    fn display_name(&self, actor: &Actor) -> Option<ActorDisplay> {
        let names = self.names.lock().unwrap();
        names.get(actor).map(ActorDisplay::new)
    }

    fn project_name(&self, project_id: &str) -> Option<String> {
        Some(format!("Project {project_id}"))
    }

    fn public_url(&self) -> PublicUrlRead {
        let url = self.public_url.lock().unwrap().clone();
        Box::pin(std::future::ready(
            url.unwrap_or_else(|| "http://pdo.example:5272".into()),
        ))
    }

    fn open_session(&self, actor: &Actor, open: OpenSession) -> HostedGesture {
        answer(self.opened(actor, open))
    }

    fn hosted_session(&self, key: &str) -> Option<HostedSession> {
        let sessions = self.sessions.lock().unwrap();
        sessions.iter().find(|s| s.key == key).cloned()
    }

    fn hosted_sessions(&self) -> Vec<HostedSession> {
        self.sessions.lock().unwrap().clone()
    }

    fn terminate_session(&self, actor: &Actor, key: &str) -> HostedGesture {
        answer(self.guarded(actor, key, "terminate").map(|session| {
            self.end_claude(&session.id);
            self.change(key, |session| {
                session.state = HostedState::Ended;
                session.end_reason = Some(EndReason::Terminated);
            })
            .expect("a session")
        }))
    }

    fn relaunch_session(&self, actor: &Actor, key: &str) -> HostedGesture {
        answer(self.guarded(actor, key, "relaunch").and_then(|session| {
            if session.state.is_live() {
                return Err(HostedRefusal::new(409, "the session is not ended"));
            }
            self.launch(&session.id, key);
            self.run_claude(&session.id, &["--resume", &session.id]);
            Ok(self
                .change(key, |session| {
                    session.state = HostedState::Running;
                    session.end_reason = None;
                })
                .expect("a session"))
        }))
    }

    fn forget_session(&self, actor: &Actor, key: &str) -> HostedGesture {
        answer(self.guarded(actor, key, "forget").and_then(|session| {
            if session.state.is_live() {
                return Err(HostedRefusal::new(409, "the session is live"));
            }
            self.sessions.lock().unwrap().retain(|s| s.key != key);
            Ok(session)
        }))
    }
}

/// A user an extension of identity names.
pub fn user(id: &str) -> Actor {
    Actor::Identified {
        namespace: "test".into(),
        id: id.into(),
    }
}

/// What the fake sites answer, by address: a status and headers.
type Sites = Arc<Mutex<Vec<(String, u16, Vec<(String, String)>)>>>;

fn asking(sites: Sites) -> Ask {
    Arc::new(move |url| {
        let sites = sites.lock().unwrap();
        let (_, status, headers) = sites
            .iter()
            .find(|(address, ..)| address == url.as_str())
            .ok_or("no site has this name")?;
        let headers = headers
            .iter()
            .map(|(name, value)| (name.parse().unwrap(), value.parse().unwrap()));
        Ok(Answer {
            status: *status,
            headers: headers.collect(),
        })
    })
}

/// Room started on a fake core.
pub struct Pdo {
    pub host: Arc<FakeHost>,
    sites: Sites,
    pub room: Arc<Room>,
    pub router: Router,
    home: Arc<tempfile::TempDir>,
}

/// A machine that has nothing for the sound: no test changes the devices of
/// the one it runs on.
pub fn bare() -> Machine {
    Machine {
        linux: true,
        programs: Vec::new(),
        libraries: Vec::new(),
        server: "/nowhere/pulse/native".into(),
    }
}

/// Room on a PDO whose harness file does not exist.
pub fn pdo() -> Pdo {
    pdo_on(bare())
}

fn pdo_on(machine: Machine) -> Pdo {
    let home = tempfile::tempdir().unwrap();
    let host = Arc::new(FakeHost {
        home: home.path().to_path_buf(),
        ..FakeHost::default()
    });
    start(host, Sites::default(), Arc::new(home), machine)
}

/// The extension starts, on what `home` and `host` have already.
fn start(host: Arc<FakeHost>, sites: Sites, home: Arc<tempfile::TempDir>, machine: Machine) -> Pdo {
    let data_dir = home.path().join(".pdo/extensions/room");
    std::fs::create_dir_all(&data_dir).unwrap();
    let room = Arc::new(Room::on(machine, asking(sites.clone())));
    // An installed extension gives its routes before it starts.
    let router = Router::new().nest("/ext/room", room.routes().unwrap());
    room.start(&ExtensionContext::new(data_dir).with_host(host.clone()));
    *host.room.lock().unwrap() = Arc::downgrade(&room);
    Pdo {
        host,
        sites,
        room,
        router,
        home,
    }
}

/// Room on a PDO that has the Harnais vocal, Claude Code trusting `/work`.
pub fn ready() -> Pdo {
    ready_on(bare())
}

/// The same, its sound on `machine`.
pub fn ready_on(machine: Machine) -> Pdo {
    let pdo = pdo_on(machine);
    std::fs::create_dir_all(pdo.harness_file().parent().unwrap()).unwrap();
    std::fs::write(
        pdo.harness_file(),
        "harnesses:\n  claude-voice:\n    binary: claude\n",
    )
    .unwrap();
    pdo.trust(true);
    pdo
}

impl Pdo {
    /// PDO stops, then starts again: the sessions live on, Room starts anew.
    pub fn restart(self, machine: Machine) -> Pdo {
        let Pdo {
            host, sites, home, ..
        } = self;
        start(host, sites, home, machine)
    }

    /// Where the sound of the session `id` is kept.
    pub fn sound_folder(&self, id: &str) -> PathBuf {
        self.home.path().join(".pdo/extensions/room/sound").join(id)
    }

    pub fn harness_file(&self) -> PathBuf {
        self.home.path().join(".pdo/harnesses/descriptors.yaml")
    }

    /// The remote site at `address` answers `status` with `headers`.
    pub fn site(&self, address: &str, status: u16, headers: &[(&str, &str)]) {
        let headers = headers
            .iter()
            .map(|(name, value)| (name.to_string(), value.to_string()));
        let site = (address.to_string(), status, headers.collect());
        self.sites.lock().unwrap().push(site);
    }

    /// `pdo ext room <args>`, run by `actor` with `stdin`.
    pub fn cli(&self, actor: &Actor, args: &[&str], stdin: &str) -> CliOutput {
        let args = args.iter().map(|arg| arg.to_string()).collect();
        let call = CliInvocation::new(args, stdin, actor.clone()).with_cwd(self.home.path());
        // As the daemon does: on a thread that may wait.
        tokio::task::block_in_place(|| self.room.run_cli(&call))
    }

    /// Where a relative path of the command line starts.
    pub fn folder(&self) -> &Path {
        self.home.path()
    }

    /// The raw answer of `path` under `/ext/room`.
    pub async fn raw(&self, actor: &Actor, path: &str) -> Response<Body> {
        let mut request = Request::builder()
            .uri(format!("/ext/room{path}"))
            .body(Body::empty())
            .unwrap();
        request.extensions_mut().insert(actor.clone());
        self.router.clone().oneshot(request).await.unwrap()
    }

    /// The home folder of the PDO and of its sessions.
    pub fn home(&self) -> &Path {
        self.home.path()
    }

    /// Serves it on a local port. The core says who calls; here, the header
    /// `x-actor` does.
    pub async fn serve(&self) -> std::net::SocketAddr {
        let router = self.router.clone().layer(middleware::from_fn(
            |mut request: Request<Body>, next: Next| {
                let name = request.headers()["x-actor"].to_str().unwrap().to_string();
                request.extensions_mut().insert(user(&name));
                next.run(request)
            },
        ));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        tokio::spawn(async move { pdo_extension_kit::axum::serve(listener, router).await });
        address
    }

    /// Claude Code's configuration trusts `/work`, or no folder.
    pub fn trust(&self, trusted: bool) {
        let config = json!({ "projects": { "/work": { "hasTrustDialogAccepted": trusted } } });
        std::fs::write(self.home.path().join(".claude.json"), config.to_string()).unwrap();
    }

    pub async fn call(
        &self,
        actor: &Actor,
        method: Method,
        path: &str,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        call(&self.router, actor, method, path, body).await
    }

    pub async fn get(&self, actor: &Actor, path: &str) -> (StatusCode, Value) {
        self.call(actor, Method::GET, path, None).await
    }

    pub async fn post(&self, actor: &Actor, path: &str) -> (StatusCode, Value) {
        self.call(actor, Method::POST, path, None).await
    }

    pub async fn open(&self, actor: &Actor, name: &str, project: &str) -> (StatusCode, Value) {
        let body = json!({ "name": name, "project_id": project });
        self.call(actor, Method::POST, "/v1/rooms", Some(body))
            .await
    }

    /// The names `actor` sees in the list, in order.
    pub async fn names(&self, actor: &Actor) -> Vec<String> {
        let (status, rooms) = self.get(actor, "/v1/rooms").await;
        assert_eq!(status, StatusCode::OK, "{rooms}");
        let rooms = rooms.as_array().unwrap();
        rooms
            .iter()
            .map(|room| room["name"].as_str().unwrap().to_string())
            .collect()
    }
}

/// `path` is under `/ext/room`.
pub async fn call(
    router: &Router,
    actor: &Actor,
    method: Method,
    path: &str,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let mut request = Request::builder()
        .method(method)
        .uri(format!("/ext/room{path}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(body.map_or(Body::empty(), |body| Body::from(body.to_string())))
        .unwrap();
    request.extensions_mut().insert(actor.clone());
    let response = router.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let body = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    (status, body)
}

pub type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

/// Opens the WebSocket `path`, under `/ext/room`, as `actor`; else the status of
/// the refusal.
pub async fn socket(
    address: std::net::SocketAddr,
    actor: &str,
    path: &str,
    headers: &[(&'static str, &str)],
) -> Result<Socket, StatusCode> {
    let mut request = format!("ws://{address}/ext/room{path}")
        .into_client_request()
        .unwrap();
    for (name, value) in headers.iter().chain([&("x-actor", actor)]) {
        request.headers_mut().insert(*name, value.parse().unwrap());
    }
    match tokio_tungstenite::connect_async(request).await {
        Ok((socket, _)) => Ok(socket),
        Err(tungstenite::Error::Http(refusal)) => Err(refusal.status()),
        Err(e) => panic!("{e}"),
    }
}

/// The text of `path`, on disk.
pub fn text(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap()
}
