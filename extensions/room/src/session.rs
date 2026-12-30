//! The Rooms: Sessions hébergées of the core, on the Harnais vocal, in the
//! primary repository of their Projet. The core is their only record: a Room's
//! name is the key of its session, unique in the instance; its id is the
//! session's, which its terminal is opened by.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use pdo_extension_kit::{
    Actor, Denied, Host, HostedConfig, HostedFolder, HostedRefusal, HostedSession, HostedState,
    OpenSession, Operation, OperationApplied, ResourceKind, Verb,
};
use serde::Serialize;
use tokio::sync::broadcast;
use url::Url;

use crate::call::{CallView, Calls, Person};
use crate::claude_config::{ClaudeConfig, VoiceRequests};
use crate::error::RoomError;
use crate::harness::{self, Added, HarnessFile};
use crate::prompt;
use crate::screen::{Content, ScreenView, Screens};
use crate::site::Ask;
use crate::sound::machine::Machine;
use crate::sound::{self, Sound, Sounds};

/// The longest name of a Room, in characters.
pub const NAME_MAX: usize = 80;

/// How many changes a slow socket may miss before it reads the list again.
const CHANGES_KEPT: usize = 64;

/// How long a relaunch waits to see which conversation Claude Code resumes, and
/// how often it looks.
const RESUME_WAIT: Duration = Duration::from_secs(3);
const RESUME_LOOK: Duration = Duration::from_millis(50);

/// How often what a live Claude Code writes in its files is read.
pub const CLAUDE_LOOK: Duration = Duration::from_secs(1);

/// A Room, as the page reads it.
#[derive(Debug, Clone, Serialize)]
pub struct Room {
    pub id: String,
    pub name: String,
    pub project_id: Option<String>,
    pub project_name: Option<String>,
    pub state: HostedState,
    /// Claude Code asks if its folder is trusted, before anything else.
    pub first_question: bool,
    /// Claude Code waits for an answer in its terminal: an approval.
    pub waiting: bool,
    pub voice_requests: VoiceRequests,
    /// The caller launched it: Claude works with its account and its rights.
    pub mine: bool,
    /// Who did, when the core knows.
    pub launched_by: Option<Person>,
    /// `None` once it ended: its sound ends with its session.
    pub sound: Option<Sound>,
    /// What Claude shows to everyone; `None` when it shows nothing.
    pub screen: Option<ScreenView>,
    /// `None` when nobody is in a call there, Claude neither.
    pub call: Option<CallView>,
    pub refusals: Refusals,
}

/// Why the caller may not make each gesture, as a person reads it; `None` when
/// it may.
#[derive(Debug, Clone, Serialize)]
pub struct Refusals {
    /// To take part in the Appel, to talk as to listen.
    pub call: Option<String>,
    pub terminate: Option<String>,
    pub relaunch: Option<String>,
    pub delete: Option<String>,
}

/// Where the Harnais vocal stands, as the page reads it.
#[derive(Debug, Clone, Serialize)]
pub struct HarnessView {
    pub state: HarnessState,
    /// The instance's harness file, `~` standing for the home folder.
    pub path: String,
    /// What to copy into it by hand.
    pub block: String,
    /// Why the caller may not add it.
    pub refusal: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum HarnessState {
    Declared,
    Missing,
    /// « Add it » changed nothing: the block is to be copied by hand.
    ByHand,
}

/// What a page is told of.
#[derive(Debug, Clone)]
pub enum Change {
    /// A Room was opened, changed its state or was deleted.
    Room(Box<HostedSession>),
    /// The Écran partagé of a Room shows something else.
    Screen {
        room: Box<HostedSession>,
        /// `None`: nothing any more.
        revision: Option<u64>,
    },
    /// The Harnais vocal was added.
    Harness,
    /// The sound of the Room of this id changed.
    Sound(String),
    /// Its Claude Code waits for an answer, or no longer; or its setting for the
    /// spoken requests changed.
    Claude(String),
    /// Its Appel changed; `None`: it is over.
    Call(String, Option<CallView>),
}

/// What a live Claude Code writes in its files, when it was last read.
type Seen = HashMap<String, (bool, VoiceRequests)>;

pub struct Rooms {
    host: Arc<dyn Host>,
    harness: HarnessFile,
    claude: Arc<ClaudeConfig>,
    /// By Room, those listed since they live.
    seen: Mutex<(Instant, Seen)>,
    sounds: Arc<Sounds>,
    calls: Arc<Calls>,
    screens: Screens,
    sites: Ask,
    changes: broadcast::Sender<Change>,
}

impl Rooms {
    /// The Rooms of the PDO whose home folder is `home`: their Écrans partagés
    /// and their sound are kept in `data`, the sound is on `machine`, and
    /// `sites` reads what a remote site answers.
    pub fn new(
        host: Arc<dyn Host>,
        home: &Path,
        data: &Path,
        machine: Machine,
        sites: Ask,
    ) -> Self {
        let changes = broadcast::channel(CHANGES_KEPT).0;
        let told = changes.clone();
        let sounds = Sounds::new(machine, sound::folder_in(data), move |id| {
            let _ = told.send(Change::Sound(id.to_string()));
        });
        let claude = Arc::new(ClaudeConfig::under(home));
        let (waits, told) = (claude.clone(), changes.clone());
        let calls = Calls::new(
            sounds.clone(),
            move |id| waits.waits(id),
            move |id, call| {
                let _ = told.send(Change::Call(id.to_string(), call));
            },
        );
        Self {
            host,
            harness: HarnessFile::under(home),
            claude,
            seen: Mutex::new((Instant::now(), Seen::new())),
            sounds,
            calls,
            screens: Screens::kept_in(data),
            sites,
            changes,
        }
    }

    /// When the extension starts: the live Rooms get their sound back, what the
    /// others left is removed.
    pub fn restore_sound(&self) {
        self.sounds.restore();
    }

    /// Gives its sound to the session `id`, being launched: its variables.
    pub fn give_sound(&self, id: &str) -> BTreeMap<String, String> {
        self.sounds.give(id)
    }

    /// `session` ended: so does its Appel, and its sound is removed meanwhile.
    pub fn ended(&self, session: &HostedSession) {
        self.calls.end(&session.id, "This room was terminated.");
        self.claude.forget(&session.id);
        self.seen().1.remove(&session.id);
        let ended = chrono::DateTime::parse_from_rfc3339(&session.updated_at);
        let ended = ended.ok().map(SystemTime::from);
        let (sounds, id) = (self.sounds.clone(), session.id.clone());
        std::thread::spawn(move || sounds.remove(&id, ended));
    }

    /// « Check again »: looks at the sound of a Room now, and sets up what can
    /// be.
    pub async fn check_sound(&self, actor: &Actor, id: &str) -> Result<Room, RoomError> {
        let session = self.readable(actor, id)?;
        if session.state.is_live() {
            let (sounds, id) = (self.sounds.clone(), session.id.clone());
            // It waits for the sound server. A panic leaves what was known.
            let _ = tokio::task::spawn_blocking(move || sounds.look(&id)).await;
        }
        Ok(self.view(actor, session))
    }

    pub fn calls(&self) -> &Arc<Calls> {
        &self.calls
    }

    /// The live Room `id`, where `actor` may take part in the Appel: its words
    /// are requests to Claude, it takes the right to take control of the
    /// session.
    pub fn to_call_in(&self, actor: &Actor, id: &str) -> Result<HostedSession, RoomError> {
        let session = self.readable(actor, id)?;
        self.check(actor, call_in(&session))?;
        if !session.state.is_live() {
            return Err(RoomError::Terminated);
        }
        Ok(session)
    }

    /// Why `actor` may no longer take part in the Appel of `session`.
    pub fn call_refusal(&self, actor: &Actor, session: &HostedSession) -> Option<String> {
        self.refusal(actor, call_in(session))
    }

    /// `actor`, as the others read it.
    pub fn person(&self, actor: &Actor) -> Person {
        let display = self.host.display_name(actor);
        let (name, avatar_url) = match (display, actor) {
            (Some(display), _) => (display.name, display.avatar_url),
            (None, Actor::Identified { id, .. }) => (id.clone(), None),
            // As the core names it.
            (None, _) => ("Local operator".into(), None),
        };
        Person {
            actor: actor.clone(),
            name,
            avatar_url,
        }
    }

    /// Announces what changed in the files of the live Claude Codes. For the
    /// pages, each time they ask: only one does it in each second. Blocking.
    /// The first time, also looks for the calls of Claude left open before Room
    /// started.
    pub fn look_at_claude(&self) {
        let known = {
            let mut seen = self.seen();
            if seen.0.elapsed() < CLAUDE_LOOK / 2 {
                return;
            }
            seen.0 = Instant::now();
            seen.1.clone()
        };
        for (id, before) in known {
            self.calls.find_left_open(&id);
            let now = self.claude_now(&id);
            // One that ended meanwhile stays forgotten.
            if now != before && self.seen().1.get_mut(&id).map(|kept| *kept = now).is_some() {
                self.announce(Change::Claude(id));
            }
        }
    }

    fn claude_now(&self, id: &str) -> (bool, VoiceRequests) {
        (self.claude.waits(id), self.claude.voice_requests(id))
    }

    fn seen(&self) -> std::sync::MutexGuard<'_, (Instant, Seen)> {
        self.seen.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The Rooms `actor` may read, the newest first.
    pub fn list(&self, actor: &Actor) -> Vec<Room> {
        let mut sessions = self.host.hosted_sessions();
        sessions.reverse();
        sessions
            .into_iter()
            .filter(|session| self.may_read(actor, session))
            .map(|session| self.view(actor, session))
            .collect()
    }

    /// Opens the Room `name` in the Projet `project`.
    pub async fn open(&self, actor: &Actor, name: &str, project: &str) -> Result<Room, RoomError> {
        self.check(actor, open_in(project))?;
        let name = valid_name(name)?;
        self.needs_harness()?;
        let taken = |key: &str| key.to_lowercase() == name.to_lowercase();
        if self.host.hosted_sessions().iter().any(|s| taken(&s.key)) {
            return Err(RoomError::NameTaken);
        }
        let project_name = self.host.project_name(project);
        let config = HostedConfig::default()
            .on_harness(harness::NAME)
            .with_prompt(prompt::first(
                &name,
                project_name.as_deref().unwrap_or(project),
                &self.screens.draft(&name),
            ));
        let open = OpenSession::agent(&name)
            .with_config(config)
            .in_folder(HostedFolder::ProjectRepo)
            .in_project(project);
        match self.host.open_session(actor, open).await {
            Ok(session) => Ok(self.view(actor, session)),
            // Another one took the name in the meantime.
            Err(refusal) if refusal.status == 409 && self.host.hosted_session(&name).is_some() => {
                Err(RoomError::NameTaken)
            }
            Err(refusal) => Err(refusal.into()),
        }
    }

    /// Ends the session of a Room; its conversation stays.
    pub async fn terminate(&self, actor: &Actor, id: &str) -> Result<Room, RoomError> {
        let key = self.readable(actor, id)?.key;
        let session = self.host.terminate_session(actor, &key).await?;
        Ok(self.view(actor, session))
    }

    /// Goes on with the conversation of a terminated Room. One that has none
    /// (it ended on Claude Code's first question) would end at once, each time:
    /// it is opened anew instead, under the same name and another id.
    pub async fn relaunch(&self, actor: &Actor, id: &str) -> Result<Room, RoomError> {
        let key = self.readable(actor, id)?.key;
        self.needs_harness()?;
        let session = self.host.relaunch_session(actor, &key).await?;
        if self.resumes_nothing(&session).await {
            return self.start_anew(actor, session).await;
        }
        Ok(self.view(actor, session))
    }

    /// Whether `session`, just relaunched, resumes a conversation that was
    /// never written. `false` when nothing tells in time: a conversation is
    /// never dropped on a doubt.
    async fn resumes_nothing(&self, session: &HostedSession) -> bool {
        if !cfg!(target_os = "linux") {
            return false;
        }
        let looks = RESUME_WAIT.as_millis() / RESUME_LOOK.as_millis();
        for _ in 0..looks {
            if let Some(written) = self.claude.resumes_a_conversation(&session.id) {
                return !written;
            }
            let now = self.host.hosted_session(&session.key);
            if !now.is_some_and(|now| now.state.is_live()) {
                return false;
            }
            tokio::time::sleep(RESUME_LOOK).await;
        }
        false
    }

    /// Opens the Room of `session` again, without its past.
    async fn start_anew(&self, actor: &Actor, session: HostedSession) -> Result<Room, RoomError> {
        let mut opening = Operation::new(ResourceKind::Session, action_verb("open"));
        if let Some(project) = &session.project {
            opening = opening.in_projects([project]);
        }
        // All of them first: half done, the Room would be lost.
        let allowed = [
            on(&session, action_verb("terminate")),
            on(&session, action_verb("forget")),
            opening,
        ]
        .into_iter()
        .all(|operation| self.check(actor, operation).is_ok());
        if !allowed {
            return Err(RoomError::NoConversation);
        }
        self.host.terminate_session(actor, &session.key).await?;
        self.host.forget_session(actor, &session.key).await?;
        let mut open = OpenSession::agent(&session.key)
            .with_config(session.config)
            .in_folder(session.folder);
        open.project = session.project;
        match self.host.open_session(actor, open).await {
            Ok(session) => Ok(self.view(actor, session)),
            // The Room is gone, its slot taken in the meantime: said as such.
            Err(mut refusal) => {
                refusal.message = format!(
                    "this room had no conversation to go on with, and a new one could not be opened: {}",
                    refusal.message
                );
                Err(refusal.into())
            }
        }
    }

    /// Deletes a terminated Room.
    pub async fn delete(&self, actor: &Actor, id: &str) -> Result<(), RoomError> {
        let key = self.readable(actor, id)?.key;
        self.host.forget_session(actor, &key).await?;
        self.forget_screen(id, &key);
        Ok(())
    }

    /// The Room `id` is deleted, by its page or elsewhere: so is what it showed.
    pub fn forget_screen(&self, id: &str, name: &str) {
        if let Err(e) = self.screens.forget(id, name) {
            eprintln!("room: what {id} showed was not deleted: {e}");
        }
    }

    /// The live Room `name`, where `actor` may show something: it takes the
    /// right to write in its session.
    pub fn to_show_in(&self, actor: &Actor, name: &str) -> Result<HostedSession, RoomError> {
        let wanted = one_line(name).to_lowercase();
        let mut rooms = self.host.hosted_sessions();
        rooms.retain(|session| self.may_read(actor, session));
        let Some(at) = rooms.iter().position(|s| s.key.to_lowercase() == wanted) else {
            let names: Vec<String> = rooms.iter().map(|s| format!("“{}”", s.key)).collect();
            return Err(RoomError::Invalid(if names.is_empty() {
                format!("there is no room “{name}”.")
            } else {
                format!(
                    "there is no room “{name}”. The rooms: {}.",
                    names.join(", ")
                )
            }));
        };
        let session = rooms.swap_remove(at);
        self.check(actor, on(&session, action_verb("type")))?;
        if !session.state.is_live() {
            return Err(RoomError::Invalid(format!(
                "the room “{}” is terminated.",
                session.key
            )));
        }
        Ok(session)
    }

    /// Shows `content` on the Écran partagé of `session`, to everyone.
    pub fn show(
        &self,
        session: &HostedSession,
        title: String,
        content: Content,
    ) -> Result<(), RoomError> {
        let shown = self.screens.show(&session.id, title, content);
        self.screen_changed(session, Some(shown.map_err(RoomError::NotKept)?));
        Ok(())
    }

    pub fn clear_screen(&self, session: &HostedSession) -> Result<(), RoomError> {
        if self
            .screens
            .clear(&session.id)
            .map_err(RoomError::NotKept)?
        {
            self.screen_changed(session, None);
        }
        Ok(())
    }

    fn screen_changed(&self, session: &HostedSession, revision: Option<u64>) {
        self.announce(Change::Screen {
            room: Box::new(session.clone()),
            revision,
        });
    }

    /// The page Claude shows in the Room `id`: its title and its HTML.
    pub fn page(&self, actor: &Actor, id: &str) -> Result<(String, String), RoomError> {
        self.readable(actor, id)?;
        match self.screens.of(id).as_deref() {
            Some(shown) => match &shown.content {
                Content::Page { html } => Ok((shown.title.clone(), html.clone())),
                _ => Err(RoomError::NoPage),
            },
            None => Err(RoomError::NoPage),
        }
    }

    pub fn sites(&self) -> &Ask {
        &self.sites
    }

    /// The address people open this PDO at. From a thread, not from a task.
    pub fn public_url(&self) -> Url {
        let read = tokio::runtime::Handle::current().block_on(self.host.public_url());
        Url::parse(&read).unwrap_or_else(|_| {
            Url::parse(pdo_extension_kit::DEFAULT_PUBLIC_URL).expect("an address")
        })
    }

    /// Why `actor` may not open a Room in `project`; `None` when it may.
    pub fn open_refusal(&self, actor: &Actor, project: &str) -> Option<String> {
        self.refusal(actor, open_in(project))
    }

    pub fn harness(&self, actor: &Actor) -> HarnessView {
        let state = if self.harness.is_declared() {
            HarnessState::Declared
        } else {
            HarnessState::Missing
        };
        self.harness_view(actor, state)
    }

    /// « Add it »: declares the Harnais vocal in the instance's harness file.
    pub fn add_harness(&self, actor: &Actor) -> Result<HarnessView, RoomError> {
        self.check(actor, change_harnesses())?;
        let state = match self.harness.add() {
            Added::Yes => {
                self.host.applied(OperationApplied::new(
                    actor.clone(),
                    change_harnesses(),
                    None,
                ));
                self.announce(Change::Harness);
                HarnessState::Declared
            }
            Added::Already => HarnessState::Declared,
            Added::ByHand => HarnessState::ByHand,
        };
        Ok(self.harness_view(actor, state))
    }

    /// What changes from now on.
    pub fn changes(&self) -> broadcast::Receiver<Change> {
        self.changes.subscribe()
    }

    pub fn announce(&self, change: Change) {
        // Nobody listening is no failure.
        let _ = self.changes.send(change);
    }

    /// Whether `actor` may hear of `change`.
    pub fn may_hear(&self, actor: &Actor, change: &Change) -> bool {
        match change {
            Change::Room(session) | Change::Screen { room: session, .. } => {
                self.may_read(actor, session)
            }
            Change::Harness => true,
            Change::Sound(id) | Change::Claude(id) | Change::Call(id, _) => {
                self.readable(actor, id).is_ok()
            }
        }
    }

    fn view(&self, actor: &Actor, session: HostedSession) -> Room {
        let refusal = |action: &str| self.refusal(actor, on(&session, action_verb(action)));
        let live = session.state.is_live();
        let (waiting, voice_requests) = if live {
            let now = self.claude_now(&session.id);
            self.seen().1.insert(session.id.clone(), now);
            now
        } else {
            (false, VoiceRequests::Unknown)
        };
        Room {
            waiting,
            voice_requests,
            call: self.calls.of(&session.id),
            refusals: Refusals {
                call: self.call_refusal(actor, &session),
                terminate: refusal("terminate"),
                relaunch: refusal("relaunch"),
                delete: refusal("forget"),
            },
            project_name: session
                .project
                .as_deref()
                .and_then(|project| self.host.project_name(project)),
            first_question: live
                && self
                    .claude
                    .asks_for_trust(&session.id, Path::new(&session.cwd)),
            mine: session.started_by.as_ref() == Some(actor),
            launched_by: session.started_by.as_ref().map(|by| self.person(by)),
            sound: live.then(|| self.sounds.state(&session.id)),
            screen: self.screens.view(&session.id),
            state: session.state,
            id: session.id,
            name: session.key,
            project_id: session.project,
        }
    }

    fn harness_view(&self, actor: &Actor, state: HarnessState) -> HarnessView {
        HarnessView {
            state,
            path: shown(self.harness.path()),
            block: harness::block_to_copy(),
            refusal: self.refusal(actor, change_harnesses()),
        }
    }

    /// The Room `id`; one `actor` may not read does not exist for it.
    fn readable(&self, actor: &Actor, id: &str) -> Result<HostedSession, RoomError> {
        self.host
            .hosted_sessions()
            .into_iter()
            .find(|session| session.id == id)
            .filter(|session| self.may_read(actor, session))
            .ok_or(RoomError::NotFound)
    }

    /// A Room shows to whoever may read its Projet and its session.
    fn may_read(&self, actor: &Actor, session: &HostedSession) -> bool {
        let project = session.project.as_ref().map(|project| {
            Operation::new(ResourceKind::Project, Verb::Read)
                .on(project)
                .in_projects([project])
        });
        project
            .into_iter()
            .chain([on(session, Verb::Read)])
            .all(|operation| self.host.authorize(actor, &operation).is_allowed())
    }

    fn needs_harness(&self) -> Result<(), RoomError> {
        if self.harness.is_declared() {
            Ok(())
        } else {
            Err(RoomError::HarnessMissing)
        }
    }

    fn check(&self, actor: &Actor, operation: Operation) -> Result<(), Denied> {
        self.host.authorize(actor, &operation).into_result()
    }

    fn refusal(&self, actor: &Actor, operation: Operation) -> Option<String> {
        self.check(actor, operation)
            .err()
            .map(|denied| denied.sentence().to_string())
    }
}

impl From<HostedRefusal> for RoomError {
    fn from(refusal: HostedRefusal) -> Self {
        match refusal.denied {
            Some(denied) => RoomError::Denied(denied),
            None => RoomError::Core(refusal),
        }
    }
}

fn action_verb(action: &str) -> Verb {
    Verb::Action(action.to_string())
}

/// The Operations are the ones the core checks on the same gesture.
fn on(session: &HostedSession, verb: Verb) -> Operation {
    Operation::new(ResourceKind::Session, verb)
        .on(&session.id)
        .in_projects(session.project.clone())
}

fn call_in(session: &HostedSession) -> Operation {
    on(session, action_verb("take_control"))
}

fn open_in(project: &str) -> Operation {
    Operation::new(ResourceKind::Session, action_verb("open")).in_projects([project])
}

/// The harness file is a setting of the instance.
fn change_harnesses() -> Operation {
    Operation::new(ResourceKind::InstanceSettings, Verb::Update)
}

/// `name` as it is kept: on one line, without extra spaces.
fn valid_name(name: &str) -> Result<String, RoomError> {
    let name = one_line(name);
    if name.is_empty() {
        return Err(RoomError::Invalid("A room needs a name.".into()));
    }
    if name.chars().count() > NAME_MAX {
        return Err(RoomError::Invalid(format!(
            "A room's name has at most {NAME_MAX} characters."
        )));
    }
    if name.chars().any(char::is_control) {
        return Err(RoomError::Invalid(
            "A room's name has only visible characters.".into(),
        ));
    }
    Ok(name)
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// `path` as a person reads it, from the home folder of this user.
fn shown(path: &Path) -> String {
    std::env::var_os("HOME")
        .and_then(|home| Some(Path::new("~").join(path.strip_prefix(home).ok()?)))
        .unwrap_or_else(|| path.to_path_buf())
        .display()
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_one_visible_line() {
        assert_eq!(
            valid_name("  Release \n planning ").unwrap(),
            "Release planning"
        );
        for name in ["", "  ", "a\u{7}b", &"x".repeat(NAME_MAX + 1)] {
            assert!(
                matches!(valid_name(name), Err(RoomError::Invalid(_))),
                "{name:?}"
            );
        }
        assert!(valid_name(&"é".repeat(NAME_MAX)).is_ok());
    }
}
