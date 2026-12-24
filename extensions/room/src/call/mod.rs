//! The Appels: one at most for each Room, from its first Participant to its
//! last. The sound of Claude Code's own voice call goes through the virtual
//! microphone and speaker of the Room (`sound`); a Participant's goes through
//! its WebSocket (`http`).
//!
//! For now one Participant at a time: the next one is refused, with the name of
//! who is there.
//!
//! Claude Code says nowhere that it is in a call: it is, as long as it records
//! the virtual microphone. The page types the command that starts its call and
//! the keys that end it (`ui/src/call/terminal.ts`).

pub mod voice;

use std::collections::HashMap;
use std::process::Stdio;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use pdo_extension_kit::Actor;
use serde::Serialize;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::process::{Child, Command};
use tokio::sync::{mpsc, watch};
use tokio::task::JoinSet;
use tokio::time::MissedTickBehavior;

use crate::sound::Sounds;
use voice::{Reserve, Speech, FRAME, FRAME_BYTES};

/// The frames that wait for a Participant whose connection is slow; the next
/// ones are lost for it.
const WAITING: usize = 10;

/// How often it is looked whether Claude is in the call.
const LOOK: Duration = Duration::from_secs(1);

/// How long Claude may take to join: the page takes control of the terminal
/// and types, then Claude Code connects.
const JOINING: Duration = Duration::from_secs(20);

/// Between two attempts at a virtual device that does not answer.
const RETRY: Duration = Duration::from_millis(500);

/// An Appel, as the page reads it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CallView {
    pub claude: ClaudeInCall,
    /// The first to join, first.
    pub participants: Vec<ParticipantView>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ClaudeInCall {
    Joining,
    Listening,
    Speaking,
    /// For an answer in its terminal: an approval.
    Waiting,
    /// Its call is over, or did not start.
    Ended,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ParticipantView {
    pub id: String,
    #[serde(flatten)]
    pub person: Person,
    pub muted: bool,
    pub talking: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Person {
    pub actor: Actor,
    pub name: String,
    pub avatar_url: Option<String>,
}

/// What a Participant is told: the Appel, and why it is over once it is.
#[derive(Debug, Clone)]
pub struct Told {
    pub call: CallView,
    pub over: Option<String>,
}

/// Where Claude's own call stands.
#[derive(Clone, Copy)]
enum Claude {
    /// It is asked to join, until then.
    Called(Instant),
    In,
    Ended,
}

struct Participant {
    id: u64,
    person: Person,
    muted: bool,
    speech: Speech,
    reserve: Reserve,
    /// What it hears.
    ear: mpsc::Sender<Vec<u8>>,
}

struct State {
    participants: Vec<Participant>,
    claude: Claude,
    claude_speech: Speech,
    /// Claude waits for an answer in its terminal.
    waiting: bool,
    /// The last word was said: what still runs announces nothing.
    over: bool,
}

struct Call {
    room: String,
    state: Mutex<State>,
    told: watch::Sender<Told>,
    /// What carries its sound, and looks at Claude.
    work: Mutex<JoinSet<()>>,
    changed: Changed,
}

type Changed = Arc<dyn Fn(&str, Option<CallView>) + Send + Sync>;
/// Whether the Claude Code of a session waits for an answer. Blocking.
type Waits = Arc<dyn Fn(&str) -> bool + Send + Sync>;

pub struct Calls {
    sounds: Arc<Sounds>,
    waits: Waits,
    changed: Changed,
    /// By Room.
    live: Mutex<HashMap<String, Arc<Call>>>,
}

/// The place of a Participant in an Appel; it leaves when it is dropped.
pub struct Seat {
    pub id: String,
    number: u64,
    calls: Arc<Calls>,
    call: Arc<Call>,
}

impl Calls {
    /// The Appels, told to `changed` by Room, with `None` when one is over.
    pub fn new(
        sounds: Arc<Sounds>,
        waits: impl Fn(&str) -> bool + Send + Sync + 'static,
        changed: impl Fn(&str, Option<CallView>) + Send + Sync + 'static,
    ) -> Arc<Self> {
        Arc::new(Self {
            sounds,
            waits: Arc::new(waits),
            changed: Arc::new(changed),
            live: Mutex::default(),
        })
    }

    /// The Appel of the Room `room`, if there is one.
    pub fn of(&self, room: &str) -> Option<CallView> {
        let call = lock(&self.live).get(room).cloned()?;
        let view = lock(&call.state).view();
        Some(view)
    }

    /// Seats `person` in the Appel of `room`, which starts with it; or says why
    /// it cannot. What it hears comes from the receiver.
    pub async fn join(
        self: &Arc<Self>,
        room: &str,
        person: Person,
    ) -> Result<(Seat, mpsc::Receiver<Vec<u8>>, watch::Receiver<Told>), String> {
        if !self.sounds.is_ready(room) {
            return Err("This room has no sound for now.".into());
        }
        // Left open by who closed their tab, Claude's call is not started again.
        let claude = match self.claude_records(room).await {
            Some(true) => Claude::In,
            _ => Claude::Called(Instant::now() + JOINING),
        };
        let mut live = lock(&self.live);
        if let Some(there) = live.get(room).and_then(|call| lock(&call.state).first()) {
            return Err(if there.actor == person.actor {
                "You are already in this call, from another tab or browser.".into()
            } else {
                format!(
                    "{} is in the call. For now, one person at a time.",
                    there.name
                )
            });
        }
        static LAST: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let number = LAST.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let (ear, heard) = mpsc::channel(WAITING);
        let state = State {
            participants: vec![Participant {
                id: number,
                person,
                muted: false,
                speech: Speech::default(),
                reserve: Reserve::default(),
                ear,
            }],
            claude,
            claude_speech: Speech::default(),
            waiting: false,
            over: false,
        };
        let (told, follow) = watch::channel(Told {
            call: state.view(),
            over: None,
        });
        let call = Arc::new(Call {
            room: room.into(),
            state: Mutex::new(state),
            told,
            work: Mutex::default(),
            changed: self.changed.clone(),
        });
        {
            let mut work = lock(&call.work);
            work.spawn(carry_to_claude(call.clone(), self.sounds.clone()));
            work.spawn(carry_from_claude(call.clone(), self.sounds.clone()));
            work.spawn(follow_claude(call.clone(), self.clone()));
        }
        live.insert(room.into(), call.clone());
        call.tell(&lock(&call.state));
        let seat = Seat {
            id: number.to_string(),
            number,
            calls: self.clone(),
            call,
        };
        Ok((seat, heard, follow))
    }

    /// The Appel of `room` is over, its session with it: `why`, for who is
    /// there.
    pub fn end(&self, room: &str, why: &str) {
        let call = lock(&self.live).remove(room);
        if let Some(call) = call {
            lock(&call.work).abort_all();
            let mut state = lock(&call.state);
            state.over = true;
            call.told
                .send_modify(|told| told.over = Some(why.to_string()));
            (self.changed)(room, None);
        }
    }

    /// Whether Claude records what is said in `room`; `None` when nothing tells.
    async fn claude_records(&self, room: &str) -> Option<bool> {
        let (sounds, room) = (self.sounds.clone(), room.to_string());
        let look = tokio::task::spawn_blocking(move || sounds.is_recorded(&room));
        look.await.ok().flatten()
    }

    async fn claude_waits(&self, room: &str) -> bool {
        let (waits, room) = (self.waits.clone(), room.to_string());
        let look = tokio::task::spawn_blocking(move || waits(&room));
        look.await.unwrap_or_default()
    }
}

impl Seat {
    /// Its Participant says `frame`; one of another size is not a frame.
    pub fn say(&self, frame: Vec<u8>) {
        if frame.len() != FRAME_BYTES {
            return;
        }
        self.change(|me| {
            if !me.muted {
                me.speech.hear(&frame);
                me.reserve.push(frame);
            }
            false
        });
    }

    pub fn mute(&self, muted: bool) {
        self.change(|me| {
            me.muted = muted;
            me.reserve.clear();
            me.speech.stop();
            me.speech.look();
            true
        });
    }

    /// Changes its Participant, and tells it when `change` says so.
    fn change(&self, change: impl FnOnce(&mut Participant) -> bool) {
        let mut state = lock(&self.call.state);
        let me = state.participants.iter_mut().find(|p| p.id == self.number);
        if me.is_some_and(change) {
            self.call.tell(&state);
        }
    }

    /// The page asks Claude to join.
    pub fn claude_called(&self) {
        self.call
            .move_claude(|_| Claude::Called(Instant::now() + JOINING));
    }

    /// The page could not ask: Claude is not in the call.
    pub fn claude_not_called(&self) {
        self.call.move_claude(|now| match now {
            Claude::Called(_) => Claude::Ended,
            other => other,
        });
    }
}

impl Drop for Seat {
    fn drop(&mut self) {
        let mut live = lock(&self.calls.live);
        let mut state = lock(&self.call.state);
        state.participants.retain(|p| p.id != self.number);
        if !state.participants.is_empty() {
            self.call.tell(&state);
            return;
        }
        lock(&self.call.work).abort_all();
        state.over = true;
        let room = &self.call.room;
        if live.get(room).is_some_and(|c| Arc::ptr_eq(c, &self.call)) {
            live.remove(room);
            (self.calls.changed)(room, None);
        }
    }
}

impl State {
    fn first(&self) -> Option<Person> {
        self.participants.first().map(|p| p.person.clone())
    }

    fn view(&self) -> CallView {
        CallView {
            claude: match self.claude {
                Claude::Called(_) => ClaudeInCall::Joining,
                Claude::Ended => ClaudeInCall::Ended,
                Claude::In if self.waiting => ClaudeInCall::Waiting,
                Claude::In if self.claude_speech.speaks() => ClaudeInCall::Speaking,
                Claude::In => ClaudeInCall::Listening,
            },
            participants: self
                .participants
                .iter()
                .map(|p| ParticipantView {
                    id: p.id.to_string(),
                    person: p.person.clone(),
                    muted: p.muted,
                    talking: p.speech.speaks(),
                })
                .collect(),
        }
    }
}

impl Call {
    /// Tells `state`, which changed, to its Participants and to the pages.
    fn tell(&self, state: &State) {
        if state.over {
            return;
        }
        let view = state.view();
        self.told.send_modify(|told| told.call = view.clone());
        (self.changed)(&self.room, Some(view));
    }

    fn move_claude(&self, to: impl FnOnce(Claude) -> Claude) {
        let mut state = lock(&self.state);
        state.claude = to(state.claude);
        self.tell(&state);
    }

    /// The next frame of the virtual microphone.
    fn for_claude(&self) -> Vec<u8> {
        let mut state = lock(&self.state);
        let people = &mut state.participants;
        let voices: Vec<_> = people.iter_mut().filter_map(|p| p.reserve.take()).collect();
        voice::mix(voices)
    }

    /// Claude says `frame`, to everyone.
    fn claude_says(&self, frame: &[u8]) {
        let mut state = lock(&self.state);
        state.claude_speech.hear(frame);
        for participant in &state.participants {
            // Full: this one is late, the others do not wait.
            let _ = participant.ear.try_send(frame.to_vec());
        }
    }

    /// Looks at who speaks.
    fn look(&self) {
        let mut state = lock(&self.state);
        let mut changed = state.claude_speech.look();
        for participant in &mut state.participants {
            changed |= participant.speech.look();
        }
        if changed {
            self.tell(&state);
        }
    }

    /// `records`: whether Claude records the microphone, if anything tells.
    fn saw_claude(&self, records: Option<bool>, waiting: bool) {
        let mut state = lock(&self.state);
        let claude = match (state.claude, records) {
            (_, Some(true)) => Claude::In,
            (Claude::In, Some(false)) => Claude::Ended,
            (Claude::Called(limit), _) if Instant::now() > limit => Claude::Ended,
            (same, _) => same,
        };
        let before = state.view().claude;
        state.claude = claude;
        state.waiting = waiting;
        if state.view().claude != before {
            self.tell(&state);
        }
    }
}

async fn follow_claude(call: Arc<Call>, calls: Arc<Calls>) {
    loop {
        let (records, waits) = tokio::join!(
            calls.claude_records(&call.room),
            calls.claude_waits(&call.room)
        );
        call.saw_claude(records, waits);
        tokio::time::sleep(LOOK).await;
    }
}

/// Plays into the virtual microphone, at its pace, what Claude is to hear.
async fn carry_to_claude(call: Arc<Call>, sounds: Arc<Sounds>) {
    let mut tick = tokio::time::interval(FRAME);
    // Caught up at once, what is late would stay late in the pipe.
    tick.set_missed_tick_behavior(MissedTickBehavior::Skip);
    loop {
        let player = sounds.microphone(&call.room);
        let mut player = player.and_then(|command| started(command, Stdio::piped(), Stdio::null()));
        let mut input = player.as_mut().and_then(|player| player.stdin.take());
        let retry = Instant::now() + RETRY;
        // Without a player, the time passes all the same.
        while input.is_some() || Instant::now() < retry {
            tick.tick().await;
            call.look();
            let frame = call.for_claude();
            if let Some(pipe) = &mut input {
                if pipe.write_all(&frame).await.is_err() {
                    input = None;
                }
            }
        }
        // It may have stopped: this looks at it, now and then.
        sounds.state(&call.room);
    }
}

/// Reads the virtual speaker: what Claude says.
async fn carry_from_claude(call: Arc<Call>, sounds: Arc<Sounds>) {
    loop {
        let recorder = sounds.speaker(&call.room);
        let recorder = recorder.and_then(|command| started(command, Stdio::null(), Stdio::piped()));
        if let Some(mut recorder) = recorder {
            if let Some(mut output) = recorder.stdout.take() {
                let mut frame = [0; FRAME_BYTES];
                while output.read_exact(&mut frame).await.is_ok() {
                    call.claude_says(&frame);
                }
            }
        }
        tokio::time::sleep(RETRY).await;
    }
}

/// Runs `command`, which ends with what is returned.
fn started(command: std::process::Command, input: Stdio, output: Stdio) -> Option<Child> {
    let mut command = Command::from(command);
    command.stdin(input).stdout(output).stderr(Stdio::null());
    command.kill_on_drop(true).spawn().ok()
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}
