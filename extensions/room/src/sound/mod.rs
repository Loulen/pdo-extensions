//! The sound of the Rooms: each live one has a virtual microphone (what Claude
//! hears) and a virtual speaker (what Claude says), apart from the others'.
//!
//! They live on a sound server, chosen when the session is launched:
//! - the PipeWire of the daemon's user when it answers (a PC): two virtual
//!   devices for each Room, next to the person's own, which do not change;
//! - else (a machine without sound) a private PulseAudio for each Room. One
//!   that the user would already run is left alone: it exits when idle, and
//!   takes the devices with it.
//!
//! What a Room has is in `<data folder>/sound/<session>/`, open to this user
//! only: `server` (the address its session was given), `asound.conf` with the
//! `default.conf` it reads, and the socket of a private server. The address
//! never changes while the session lives, so what was missing or stopped comes
//! back under a running Claude. A private server outlives the extension: its
//! sound does not stop when PDO restarts.
//!
//! - `machine`: what this machine has, and lacks;
//! - `server`: the virtual devices, on either server.

pub mod machine;
mod server;

use std::collections::{BTreeMap, HashMap};
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime};

use serde::Serialize;

use crate::processes;
use machine::Machine;
use server::Server;

/// How long what is known of a Room's sound holds before it is looked at again.
const FRESH: Duration = Duration::from_secs(10);

/// Where the sound of a live Room stands, as the page reads it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Sound {
    /// Being set up.
    Starting,
    Ready,
    /// Packages to install, and the command that does.
    Missing {
        packages: Vec<&'static str>,
        command: String,
    },
    /// This machine does not run Linux.
    Unsupported,
    /// Its session was launched without it: before Room gave one, or while it
    /// could not.
    NotGiven,
    /// It did not start, and why.
    Failed {
        reason: String,
    },
}

/// What is known of the sound of a session that was given one.
struct Known {
    sound: Sound,
    seen: Instant,
    /// When its session was launched, or its sound taken back.
    since: SystemTime,
}

#[derive(Default)]
struct RoomSound {
    /// Held while its devices change: one gesture at a time.
    work: Mutex<()>,
    known: Mutex<Option<Known>>,
}

pub struct Sounds {
    machine: Machine,
    folder: PathBuf,
    /// By session. One that has ended stays, with nothing known.
    rooms: Mutex<HashMap<String, Arc<RoomSound>>>,
    /// Told the session whose sound changed.
    changed: Box<dyn Fn(&str) + Send + Sync>,
}

impl Sounds {
    /// The sound of the Rooms on `machine`, kept in `folder`.
    pub fn new(
        machine: Machine,
        folder: PathBuf,
        changed: impl Fn(&str) + Send + Sync + 'static,
    ) -> Arc<Self> {
        Arc::new(Self {
            machine,
            folder,
            rooms: Mutex::default(),
            changed: Box::new(changed),
        })
    }

    /// When the extension starts: the sessions that still run get their sound
    /// back, at the same address, and what the others left is removed. Their
    /// processes tell: the core does not answer an extension that starts.
    pub fn restore(self: &Arc<Self>) {
        let now = SystemTime::now();
        let mut left = Vec::new();
        let kept = std::fs::read_dir(&self.folder).into_iter().flatten();
        for id in kept
            .flatten()
            .filter_map(|entry| entry.file_name().into_string().ok())
        {
            if processes::of_session(&id).next().is_some() {
                self.expect(&id);
                self.look_soon(&id);
            } else {
                left.push(id);
            }
        }
        let sounds = self.clone();
        std::thread::spawn(move || left.iter().for_each(|id| sounds.remove(id, Some(now))));
    }

    /// From now on, the session `id` has a sound, being set up.
    fn expect(&self, id: &str) {
        *lock(&self.room(id).known) = Some(Known {
            sound: Sound::Starting,
            seen: Instant::now(),
            since: SystemTime::now(),
        });
    }

    /// Gives a sound to the session `id`, being launched: the variables that
    /// lead Claude Code to it. It is set up meanwhile, since the core does not
    /// wait; the address holds even when something is missing for now.
    pub fn give(self: &Arc<Self>, id: &str) -> BTreeMap<String, String> {
        if !self.machine.linux {
            return BTreeMap::new();
        }
        let room = self.room(id);
        let work = lock(&room.work);
        let given = Server::choose(&self.machine, self.folder_of(id), id);
        if let Err(e) = self.write(&given) {
            eprintln!("room: no sound for the session {id}: {e}");
            *lock(&room.known) = None;
            return BTreeMap::new();
        }
        self.expect(id);
        drop(work);
        self.look_soon(id);
        given.variables()
    }

    fn write(&self, given: &Server) -> std::io::Result<()> {
        for folder in [&self.folder, given.folder()] {
            std::fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(folder)?;
            // It may have been there already.
            std::fs::set_permissions(folder, PermissionsExt::from_mode(0o700))?;
        }
        given.write()
    }

    /// Where the sound of the live session `id` stands; looked at again,
    /// meanwhile, when that is not recent.
    pub fn state(self: &Arc<Self>, id: &str) -> Sound {
        if !self.machine.linux {
            return Sound::Unsupported;
        }
        let room = self.room(id);
        let mut known = lock(&room.known);
        let Some(known) = known.as_mut() else {
            return Sound::NotGiven;
        };
        if known.seen.elapsed() > FRESH {
            known.seen = Instant::now();
            self.look_soon(id);
        }
        known.sound.clone()
    }

    fn look_soon(self: &Arc<Self>, id: &str) {
        let (sounds, id) = (self.clone(), id.to_string());
        std::thread::spawn(move || sounds.look(&id));
    }

    /// Looks at the sound of the session `id`, and sets up what is not there.
    /// Blocking.
    pub fn look(&self, id: &str) {
        let room = self.room(id);
        let _work = lock(&room.work);
        if lock(&room.known).is_none() {
            return;
        }
        let sound = match Server::given(self.folder_of(id), id) {
            None => Sound::NotGiven,
            Some(server) => match self.machine.missing(server.is_private()) {
                packages if !packages.is_empty() => Sound::Missing {
                    command: format!("sudo apt install {}", packages.join(" ")),
                    packages,
                },
                _ => match server.set_up(&self.machine) {
                    Ok(()) => Sound::Ready,
                    Err(reason) => Sound::Failed { reason },
                },
            },
        };
        let changed = match lock(&room.known).as_mut() {
            Some(known) => {
                known.seen = Instant::now();
                std::mem::replace(&mut known.sound, sound.clone()) != sound
            }
            None => false,
        };
        if changed {
            (self.changed)(id);
        }
    }

    /// Removes the sound of the session `id`, which ended at `ended`: its
    /// devices, its private server, its folder. Nothing is done when it was
    /// launched again since. Blocking.
    pub fn remove(&self, id: &str, ended: Option<SystemTime>) {
        let room = self.room(id);
        let _work = lock(&room.work);
        let again = |known: &Known| ended.is_some_and(|ended| known.since > ended);
        if lock(&room.known).as_ref().is_some_and(again) {
            return;
        }
        *lock(&room.known) = None;
        let folder = self.folder_of(id);
        if let Some(server) = Server::given(folder.clone(), id) {
            if let Err(e) = server.take_down(&self.machine) {
                // Its folder stays: the next start tries again.
                eprintln!("room: the sound of the session {id} is still there: {e}");
                return;
            }
        }
        match std::fs::remove_dir_all(&folder) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                eprintln!("room: cannot remove {}: {e}", folder.display());
            }
            _ => {}
        }
    }

    /// What writes into the microphone of the session `id`, for Claude to
    /// hear: raw sound on its standard input, 16 bits, mono, 48 kHz. `None`
    /// while its sound is not ready.
    pub fn microphone(&self, id: &str) -> Option<Command> {
        self.ready(id)?.microphone(&self.machine)
    }

    /// What reads the speaker of the session `id`, Claude's voice: raw sound on
    /// its standard output, as [`Self::microphone`] takes it.
    pub fn speaker(&self, id: &str) -> Option<Command> {
        self.ready(id)?.speaker(&self.machine)
    }

    /// Whether something records the microphone of the session `id`: Claude
    /// Code does as long as it is in a call. `None` when nothing tells.
    /// Blocking.
    pub fn is_recorded(&self, id: &str) -> Option<bool> {
        self.ready(id)?.is_recorded(&self.machine).ok()
    }

    pub fn is_ready(&self, id: &str) -> bool {
        let room = self.room(id);
        let known = lock(&room.known);
        matches!(&*known, Some(known) if known.sound == Sound::Ready)
    }

    fn ready(&self, id: &str) -> Option<Server> {
        self.is_ready(id)
            .then(|| Server::given(self.folder_of(id), id))
            .flatten()
    }

    fn room(&self, id: &str) -> Arc<RoomSound> {
        lock(&self.rooms).entry(id.to_string()).or_default().clone()
    }

    fn folder_of(&self, id: &str) -> PathBuf {
        self.folder.join(id)
    }
}

/// The folder of the sound of the Rooms, in the extension's `data_dir`.
pub fn folder_in(data_dir: &Path) -> PathBuf {
    data_dir.join("sound")
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}
