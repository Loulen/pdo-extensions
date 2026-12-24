//! The Appels: one at most for each Room, from its first Participant to its
//! last. Every Participant hears the others and Claude, never itself; Claude
//! hears them all, unless it is on pause (Pause Claude). The sound of Claude
//! Code's own voice call goes through the virtual microphone and speaker of the
//! Room (`sound`); a Participant's goes through its WebSocket (`http`).
//!
//! Claude Code says nowhere that it is in a call: it is, as long as it records
//! the virtual microphone. A page types the command that starts its call and
//! the keys that end it (`ui/src/call/terminal.ts`), and it is decided here
//! which one: two that arrive or leave together would otherwise both do it, or
//! neither. The first Participant is asked to call Claude, the last one ends its
//! call.
//!
//! When the last one goes without a word (a tab closed), Claude's call stays
//! open and hears silence: the pages are told, until it ends.

pub mod voice;

use std::collections::{HashMap, HashSet};
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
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
use voice::{Limiter, Reserve, Speech, Sum, FRAME, FRAME_BYTES};

/// The frames that wait for a Participant whose connection is slow; the next
/// ones are lost for it.
const WAITING: usize = 10;

/// Those that wait to be written into the virtual microphone.
const WAITING_FOR_CLAUDE: usize = 3;

/// How often it is looked whether Claude is in the call.
const LOOK: Duration = Duration::from_secs(1);

/// How long Claude may take to join: the page takes control of the terminal
/// and types, then Claude Code connects.
const JOINING: Duration = Duration::from_secs(20);

/// The same, once the page that calls it is gone: the command was typed, or
/// never will be.
const JOINING_ALONE: Duration = Duration::from_secs(5);

/// Between two attempts at a virtual device that does not answer.
const RETRY: Duration = Duration::from_millis(500);

/// An Appel, as the page reads it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CallView {
    pub claude: ClaudeInCall,
    /// Who put Claude on pause: it hears nobody.
    pub paused_by: Option<Person>,
    /// The first to join, first. Nobody: Claude's call was left open.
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
    /// Who is to call Claude, the last time somebody was.
    pub caller: Option<Caller>,
    pub over: Option<String>,
}

/// A Participant, asked to call Claude.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Caller {
    participant: u64,
    /// Another one each time.
    turn: u64,
}

/// Where Claude's own call stands.
#[derive(Clone, Copy)]
enum Claude {
    /// The page of this Participant is asked to call it. It has until then.
    Called {
        by: u64,
        until: Instant,
    },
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
    limiter: Limiter,
    ear: mpsc::Sender<Vec<u8>>,
}

struct State {
    participants: Vec<Participant>,
    claude: Claude,
    claude_speech: Speech,
    claude_reserve: Reserve,
    claude_limiter: Limiter,
    /// Claude waits for an answer in its terminal.
    waiting: bool,
    paused_by: Option<Person>,
    caller: Option<Caller>,
    /// The last Participant, gone from the others, while its page ends Claude's
    /// call.
    leaver: Option<u64>,
    /// The last word was said: what still runs announces nothing.
    over: bool,
}

struct Call {
    room: String,
    state: Mutex<State>,
    told: watch::Sender<Told>,
    /// What carries its sound, as long as somebody is there.
    sound: Mutex<JoinSet<()>>,
    /// What looks at Claude.
    look: Mutex<JoinSet<()>>,
    changed: Changed,
}

type Changed = Arc<dyn Fn(&str, Option<CallView>) + Send + Sync>;
/// Whether the Claude Code of a session waits for an answer. Blocking.
type Waits = Arc<dyn Fn(&str) -> bool + Send + Sync>;
/// By Room.
type Live = HashMap<String, Arc<Call>>;

pub struct Calls {
    sounds: Arc<Sounds>,
    waits: Waits,
    changed: Changed,
    live: Mutex<Live>,
    /// The Rooms where it was looked for a call of Claude left open.
    looked: Mutex<HashSet<String>>,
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
            looked: Mutex::default(),
        })
    }

    /// The Appel of the Room `room`, if there is one.
    pub fn of(&self, room: &str) -> Option<CallView> {
        let call = lock(&self.live).get(room).cloned()?;
        let shown = lock(&call.state).shown();
        shown
    }

    /// Looks, once, for a call of Claude left open in `room` before the
    /// extension started. Blocking, from a task's runtime.
    pub fn find_left_open(self: &Arc<Self>, room: &str) {
        if !self.sounds.is_ready(room) || lock(&self.looked).contains(room) {
            return;
        }
        let Some(records) = self.sounds.is_recorded(room) else {
            return;
        };
        lock(&self.looked).insert(room.into());
        if !records {
            return;
        }
        let mut live = lock(&self.live);
        if !live.contains_key(room) {
            let call = self.start(&mut live, room, Claude::In);
            call.tell(&lock(&call.state));
        }
    }

    /// Seats `person` in the Appel of `room`, which starts with the first one;
    /// or says why it cannot. What it hears comes from the receiver.
    pub async fn join(
        self: &Arc<Self>,
        room: &str,
        person: Person,
    ) -> Result<(Seat, mpsc::Receiver<Vec<u8>>, watch::Receiver<Told>), String> {
        if !self.sounds.is_ready(room) {
            return Err("This room has no sound for now.".into());
        }
        let records = self.claude_records(room).await;
        static LAST: AtomicU64 = AtomicU64::new(1);
        let number = LAST.fetch_add(1, Ordering::Relaxed);
        let (ear, heard) = mpsc::channel(WAITING);
        let mut live = lock(&self.live);
        let call = match live.get(room) {
            Some(call) => call.clone(),
            None => self.start(&mut live, room, Claude::Ended),
        };
        let mut state = lock(&call.state);
        let first = state.participants.is_empty();
        state.participants.push(Participant {
            id: number,
            person,
            muted: false,
            speech: Speech::default(),
            reserve: Reserve::default(),
            limiter: Limiter::default(),
            ear,
        });
        if first {
            call.carry_sound(&self.sounds);
            match (state.claude, records) {
                // Left open by who closed their tab, it is not started again.
                (_, Some(true)) => state.claude = Claude::In,
                (Claude::In, None) => {}
                // It is being ended: called once that is done.
                _ if state.leaver.is_some() => {}
                _ => state.ask_to_call(number),
            }
        }
        call.tell(&state);
        drop(state);
        let told = call.told.subscribe();
        let seat = Seat {
            id: number.to_string(),
            number,
            calls: self.clone(),
            call,
        };
        Ok((seat, heard, told))
    }

    /// An Appel in `room`, without anybody yet.
    fn start(self: &Arc<Self>, live: &mut Live, room: &str, claude: Claude) -> Arc<Call> {
        let state = State {
            participants: Vec::new(),
            claude,
            claude_speech: Speech::default(),
            claude_reserve: Reserve::default(),
            claude_limiter: Limiter::default(),
            waiting: false,
            paused_by: None,
            caller: None,
            leaver: None,
            over: false,
        };
        let told = watch::Sender::new(Told {
            call: state.view(),
            caller: None,
            over: None,
        });
        let call = Arc::new(Call {
            room: room.into(),
            state: Mutex::new(state),
            told,
            sound: Mutex::default(),
            look: Mutex::default(),
            changed: self.changed.clone(),
        });
        lock(&call.look).spawn(follow_claude(call.clone(), self.clone()));
        live.insert(room.into(), call.clone());
        call
    }

    /// The Appel of `room` is over, its session with it: `why`, for who is
    /// there.
    pub fn end(&self, room: &str, why: &str) {
        lock(&self.looked).remove(room);
        let mut live = lock(&self.live);
        if let Some(call) = live.get(room).cloned() {
            self.remove(&mut live, &call, &mut lock(&call.state));
            call.told
                .send_modify(|told| told.over = Some(why.to_string()));
        }
    }

    fn remove(&self, live: &mut Live, call: &Call, state: &mut State) {
        state.over = true;
        lock(&call.sound).abort_all();
        lock(&call.look).abort_all();
        live.remove(&call.room);
        (self.changed)(&call.room, None);
    }

    /// Changes the state of `call`, then tells it; nobody there and Claude
    /// neither, it is over.
    fn change(&self, call: &Call, change: impl FnOnce(&mut State) -> bool) {
        let mut live = lock(&self.live);
        let mut state = lock(&call.state);
        if state.over || !change(&mut state) {
            return;
        }
        if state.participants.is_empty() {
            // Claude hears silence, and Room listens to nothing.
            lock(&call.sound).abort_all();
            state.claude_reserve.clear();
            state.claude_speech = Speech::default();
            state.paused_by = None;
            if state.leaver.is_none() && matches!(state.claude, Claude::Ended) {
                return self.remove(&mut live, call, &mut state);
            }
        }
        call.tell(&state);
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
    pub fn say(&self, frame: &[u8]) {
        let Some(frame) = voice::frame(frame) else {
            return;
        };
        let mut state = lock(&self.call.state);
        if let Some(me) = state.participant(self.number).filter(|me| !me.muted) {
            me.speech.hear(&frame);
            me.reserve.push(frame);
        }
    }

    pub fn mute(&self, muted: bool) {
        self.change(|state, me| {
            let me = state.participant(me)?;
            me.muted = muted;
            me.reserve.clear();
            me.speech.stop();
            me.speech.look();
            Some(())
        });
    }

    /// Pause Claude, for the whole Room.
    pub fn pause_claude(&self, paused: bool) {
        self.change(|state, me| {
            let me = state.participant(me)?.person.clone();
            // Already on pause, it stays so by who asked first.
            let by = state.paused_by.take().unwrap_or(me);
            state.paused_by = paused.then_some(by);
            Some(())
        });
    }

    /// « Call Claude again »: its page is asked to, unless another one is.
    pub fn call_claude(&self) {
        self.change(|state, me| {
            state.participant(me)?;
            let free = matches!(state.claude, Claude::Ended) && state.leaver.is_none();
            free.then(|| state.ask_to_call(me))
        });
    }

    /// Its page was asked to call Claude, and could not.
    pub fn claude_not_called(&self) {
        self.change(|state, me| {
            let mine = matches!(state.claude, Claude::Called { by, .. } if by == me);
            mine.then(|| state.claude = Claude::Ended)
        });
    }

    /// Its Participant leaves. Whether it is the last one: its page then ends
    /// Claude's call, before the seat is dropped.
    pub fn leave(&self) -> bool {
        let mut last = false;
        self.change(|state, me| {
            state.participant(me)?;
            state.participants.retain(|p| p.id != me);
            let alone = state.participants.is_empty() && state.leaver.is_none();
            last = alone && !matches!(state.claude, Claude::Ended);
            if last {
                state.leaver = Some(me);
            }
            Some(())
        });
        last
    }

    /// `change` is given its number; `None`, and nothing changed.
    fn change(&self, change: impl FnOnce(&mut State, u64) -> Option<()>) {
        let me = self.number;
        self.calls
            .change(&self.call, |state| change(state, me).is_some());
    }
}

impl Drop for Seat {
    fn drop(&mut self) {
        self.change(|state, me| {
            state.participants.retain(|p| p.id != me);
            if let Claude::Called { by, until } = &mut state.claude {
                if *by == me {
                    *until = (*until).min(Instant::now() + JOINING_ALONE);
                }
            }
            if state.leaver == Some(me) {
                state.leaver = None;
                // Who came meanwhile waits for Claude.
                let next = state.participants.first().map(|p| p.id);
                if let Some(next) = next.filter(|_| !matches!(state.claude, Claude::In)) {
                    state.ask_to_call(next);
                }
            }
            Some(())
        });
    }
}

impl Told {
    /// Which time `seat` is asked to call Claude, if it is the one.
    pub fn to_call(&self, seat: &Seat) -> Option<u64> {
        let caller = self.caller.filter(|c| c.participant == seat.number)?;
        Some(caller.turn)
    }
}

impl State {
    fn participant(&mut self, id: u64) -> Option<&mut Participant> {
        self.participants.iter_mut().find(|p| p.id == id)
    }

    fn ask_to_call(&mut self, participant: u64) {
        self.claude = Claude::Called {
            by: participant,
            until: Instant::now() + JOINING,
        };
        let turn = self.caller.map_or(1, |last| last.turn + 1);
        self.caller = Some(Caller { participant, turn });
    }

    /// What the pages show: no Appel when nobody is there, unless Claude is.
    fn shown(&self) -> Option<CallView> {
        let left_open = matches!(self.claude, Claude::In) && self.leaver.is_none();
        (left_open || !self.participants.is_empty()).then(|| self.view())
    }

    fn view(&self) -> CallView {
        CallView {
            claude: match self.claude {
                Claude::Called { .. } => ClaudeInCall::Joining,
                Claude::Ended => ClaudeInCall::Ended,
                Claude::In if self.waiting => ClaudeInCall::Waiting,
                Claude::In if self.claude_speech.speaks() => ClaudeInCall::Speaking,
                Claude::In => ClaudeInCall::Listening,
            },
            paused_by: self.paused_by.clone(),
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
        let view = state.view();
        self.told.send_modify(|told| {
            told.call = view;
            told.caller = state.caller;
        });
        (self.changed)(&self.room, state.shown());
    }

    /// Carries the voices, from now on.
    fn carry_sound(self: &Arc<Self>, sounds: &Arc<Sounds>) {
        let (to_claude, for_claude) = mpsc::channel(WAITING_FOR_CLAUDE);
        let mut carried = JoinSet::new();
        carried.spawn(mix(self.clone(), to_claude));
        carried.spawn(carry_to_claude(self.clone(), sounds.clone(), for_claude));
        carried.spawn(carry_from_claude(self.clone(), sounds.clone()));
        // What carried them before stops.
        *lock(&self.sound) = carried;
    }

    /// The next 20 ms: gives each Participant its Mélange, and returns
    /// Claude's.
    fn next(&self) -> Vec<u8> {
        let mut state = lock(&self.state);
        let State {
            participants,
            claude_speech,
            claude_reserve,
            claude_limiter,
            paused_by,
            ..
        } = &mut *state;
        let claude = claude_reserve.take();
        let voices: Vec<_> = participants.iter_mut().map(|p| p.reserve.take()).collect();
        let people = Sum::of(voices.iter().flatten());
        let spoken = voices.iter().flatten().count();
        let mut changed = claude_speech.look();
        for (participant, own) in participants.iter_mut().zip(&voices) {
            changed |= participant.speech.look();
            if claude.is_none() && spoken == usize::from(own.is_some()) {
                continue;
            }
            let mut heard = people.clone();
            if let Some(own) = own {
                heard = heard.without(own);
            }
            if let Some(claude) = &claude {
                heard = heard.with(claude);
            }
            // Full: this one is late, the others do not wait.
            let _ = participant.ear.try_send(participant.limiter.frame(&heard));
        }
        let for_claude = if paused_by.is_some() {
            vec![0; FRAME_BYTES]
        } else {
            claude_limiter.frame(&people)
        };
        if changed && !state.over {
            self.tell(&state);
        }
        for_claude
    }

    fn claude_says(&self, frame: &[u8]) {
        if let Some(frame) = voice::frame(frame) {
            let mut state = lock(&self.state);
            state.claude_speech.hear(&frame);
            state.claude_reserve.push(frame);
        }
    }
}

impl State {
    /// `records`: whether Claude records the microphone, if anything tells.
    /// Whether it changed.
    fn saw_claude(&mut self, records: Option<bool>, waiting: bool) -> bool {
        let before = self.view().claude;
        self.claude = match (self.claude, records) {
            (_, Some(true)) => Claude::In,
            (Claude::In, Some(false)) => Claude::Ended,
            (Claude::Called { until, .. }, _) if Instant::now() > until => Claude::Ended,
            (same, _) => same,
        };
        self.waiting = waiting;
        self.view().claude != before
    }
}

async fn follow_claude(call: Arc<Call>, calls: Arc<Calls>) {
    loop {
        let (records, waits) = tokio::join!(
            calls.claude_records(&call.room),
            calls.claude_waits(&call.room)
        );
        calls.change(&call, |state| state.saw_claude(records, waits));
        tokio::time::sleep(LOOK).await;
    }
}

/// Gives everyone what it hears, 20 ms at a time. Nothing waits here for a slow
/// connection, nor for the sound server.
async fn mix(call: Arc<Call>, to_claude: mpsc::Sender<Vec<u8>>) {
    let mut tick = tokio::time::interval(FRAME);
    // Caught up at once, what is late would stay late in the pipe.
    tick.set_missed_tick_behavior(MissedTickBehavior::Skip);
    loop {
        tick.tick().await;
        let _ = to_claude.try_send(call.next());
    }
}

/// Plays into the virtual microphone what Claude is to hear.
async fn carry_to_claude(
    call: Arc<Call>,
    sounds: Arc<Sounds>,
    mut frames: mpsc::Receiver<Vec<u8>>,
) {
    loop {
        let retry = tokio::time::Instant::now() + RETRY;
        let player = sounds.microphone(&call.room);
        let mut player = player.and_then(|command| started(command, Stdio::piped(), Stdio::null()));
        if let Some(mut pipe) = player.as_mut().and_then(|player| player.stdin.take()) {
            // What waited for it is late.
            while frames.try_recv().is_ok() {}
            while let Some(frame) = frames.recv().await {
                if pipe.write_all(&frame).await.is_err() {
                    break;
                }
            }
        }
        // It may have stopped: this looks at it, now and then.
        sounds.state(&call.room);
        tokio::time::sleep_until(retry).await;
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
