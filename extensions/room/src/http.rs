//! What Room serves under `/ext/room`: its page (`/room.js`, `/icon.svg`) and
//! the API the page uses, `/v1`:
//!
//! - `GET /v1/rooms`, `POST /v1/rooms {name, project_id}`;
//! - `POST /v1/rooms/{id}/terminate`, `POST /v1/rooms/{id}/relaunch`,
//!   `DELETE /v1/rooms/{id}`; a Room without a conversation to go on with is
//!   relaunched as another one of the same name, with another id;
//! - `POST /v1/rooms/{id}/sound`: looks at its sound again (« Check again »);
//! - `GET /v1/rooms/{id}/page`: the page Claude shows there, isolated from PDO
//!   (`page`), for the frame of the Écran partagé and for a tab of its own;
//! - `GET /v1/rights?project=<id>`: `{"open": <why it is refused, or null>}`;
//! - `GET /v1/harness`, `POST /v1/harness` (« Add it »);
//! - `GET /v1/rooms/{id}/call`: `{"key"}`, to take part in its Appel, or why it
//!   is refused; and with `?key=<key>`, a WebSocket: takes part in it, as below;
//! - `GET /v1/events`, a WebSocket: `{"type": "rooms"}`, `{"type": "harness"}`,
//!   `{"type": "resync"}`, each time something is to be read again; and
//!   `{"type": "screen", "room": <id>, "revision": <number, or null>}` when a
//!   Room shows something else (`null`: nothing any more). A `revision` grows
//!   with each content: whoever keeps the last one seen, the page or anything
//!   else in PDO, knows that there is a new one. `GET /v1/rooms` gives it too,
//!   in `screen`. And `{"type": "call", "room": <id>, "call": <as in GET
//!   /v1/rooms, or null>}` each time an Appel changes, down to who speaks. One
//!   without participants is Claude's own call, left open.
//!
//! The socket of an Appel takes `session` × `take_control` on the session of the
//! Room, and the key, which only a page of PDO can read (`origin`): else 403,
//! before the upgrade. A browser does not say why an upgrade is refused: the
//! page reads it when it asks for the key. The binary messages are frames of
//! 20 ms of raw sound, 16 bits, mono, 48 kHz (1920 bytes): what the Participant
//! says, in one way, what it hears, in the other. The page sends them without a
//! pause, even muted: ten seconds without a message, and it is gone. The text
//! messages:
//!
//! - from the page, `{"type": "mute", "muted": <bool>}`; `{"type": "pause",
//!   "paused": <bool>}`, Pause Claude, for everyone; `{"type": "call_claude"}`,
//!   to call it again; `{"type": "leaving"}`; `{"type": "heard", "frames":
//!   <number>}`, how many it received, every ten;
//! - to the page, `{"type": "joined", "me": <the id of its Participant>, "call"}`
//!   first, then `{"type": "call", "call"}` at each change and every two
//!   seconds; `{"type": "heard", "frames"}`, as the page does; `{"type":
//!   "over", "message"}` before Room closes: the Room is terminated, the right
//!   is gone;
//! - to one page only, whoever arrives or leaves at the same time: `{"type":
//!   "call_claude"}`, start Claude's call in its terminal, answered by
//!   `{"type": "not_called"}` when it could not; and the answer to `leaving`,
//!   `{"type": "leaving", "last": <bool>}`: the last one ends Claude's call,
//!   then closes the socket.
//!
//! By `heard`, each side drops its sound rather than be more than a second
//! ahead: on a connection too slow for it, the call has holes and no delay.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use futures_util::stream::{SplitSink, SplitStream};
use futures_util::{SinkExt, StreamExt};
use pdo_extension_kit::axum::extract::rejection::JsonRejection;
use pdo_extension_kit::axum::extract::ws::rejection::WebSocketUpgradeRejection;
use pdo_extension_kit::axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use pdo_extension_kit::axum::extract::{FromRequestParts, Path, Query};
use pdo_extension_kit::axum::http::request::Parts;
use pdo_extension_kit::axum::http::{header, HeaderName, StatusCode};
use pdo_extension_kit::axum::response::{IntoResponse, Response};
use pdo_extension_kit::axum::routing::{delete, get, post};
use pdo_extension_kit::axum::{Extension, Json, Router};
use pdo_extension_kit::serde_json::{self, json, Value};
use pdo_extension_kit::{Actor, HostedSession};
use serde::Deserialize;
use tokio::sync::broadcast::error::RecvError;
use tokio::sync::{mpsc, watch};

use crate::call::{Seat, Told};
use crate::error::RoomError;
use crate::session::{Change, HarnessView, Room, Rooms, CLAUDE_LOOK};
use crate::{origin, page};

/// The page's module, under `/ext/room`.
pub const BUNDLE_PATH: &str = "/room.js";
/// The icon of the top bar, under `/ext/room`.
pub const ICON_PATH: &str = "/icon.svg";

/// How often a Participant is told the Appel, changed or not: its page knows by
/// it that the connection holds.
const BEAT: Duration = Duration::from_secs(2);
/// How long a Participant may send nothing.
const SILENCE: Duration = Duration::from_secs(10);
/// How often its right is asked again, and how long the answer holds for whoever
/// hears of an Appel.
const RIGHT: Duration = Duration::from_secs(5);
/// How many frames may be on their way to a Participant.
const AHEAD: u64 = 50;
/// Every how many frames the other side is told what was heard.
const HEARD: u64 = 10;

/// The Rooms, once the extension started: an installed extension gives its
/// routes before that.
pub type Started = Arc<OnceLock<Arc<Rooms>>>;

pub fn router(rooms: Started) -> Router {
    Router::new()
        .route(BUNDLE_PATH, get(bundle))
        .route(ICON_PATH, get(icon))
        .route("/v1/rooms", get(list).post(open))
        .route("/v1/rooms/{id}", delete(remove))
        .route("/v1/rooms/{id}/terminate", post(terminate))
        .route("/v1/rooms/{id}/relaunch", post(relaunch))
        .route("/v1/rooms/{id}/sound", post(check_sound))
        .route("/v1/rooms/{id}/page", get(page))
        .route("/v1/rooms/{id}/call", get(join))
        .route("/v1/rights", get(rights))
        .route("/v1/harness", get(harness).post(add_harness))
        .route("/v1/events", get(events))
        .with_state(rooms)
}

/// Who calls, and the Rooms.
struct Caller {
    actor: Actor,
    rooms: Arc<Rooms>,
}

impl FromRequestParts<Started> for Caller {
    type Rejection = RoomError;

    async fn from_request_parts(parts: &mut Parts, rooms: &Started) -> Result<Self, RoomError> {
        // The core says who calls; nobody said, it is the local operator.
        let actor = Extension::<Actor>::from_request_parts(parts, rooms).await;
        Ok(Self {
            actor: actor.map_or(Actor::LocalOperator, |Extension(actor)| actor),
            rooms: rooms.get().cloned().ok_or(RoomError::Unavailable)?,
        })
    }
}

async fn bundle() -> impl IntoResponse {
    // It changes with the executable: always asked again.
    (
        [
            (header::CONTENT_TYPE, "text/javascript; charset=utf-8"),
            (header::CACHE_CONTROL, "no-cache"),
        ],
        include_str!("../ui/dist/room.js"),
    )
}

async fn icon() -> impl IntoResponse {
    (
        [
            (header::CONTENT_TYPE, "image/svg+xml"),
            (header::CACHE_CONTROL, "no-cache"),
        ],
        include_str!("../assets/icon.svg"),
    )
}

async fn list(caller: Caller) -> Json<Vec<Room>> {
    Json(caller.rooms.list(&caller.actor))
}

#[derive(Deserialize)]
struct NewRoom {
    name: String,
    project_id: String,
}

async fn open(
    caller: Caller,
    body: Result<Json<NewRoom>, JsonRejection>,
) -> Result<(StatusCode, Json<Room>), RoomError> {
    let Json(new) = body.map_err(|e| RoomError::Invalid(e.body_text()))?;
    let room = caller
        .rooms
        .open(&caller.actor, &new.name, &new.project_id)
        .await?;
    Ok((StatusCode::CREATED, Json(room)))
}

async fn terminate(caller: Caller, Path(id): Path<String>) -> Result<Json<Room>, RoomError> {
    caller.rooms.terminate(&caller.actor, &id).await.map(Json)
}

async fn relaunch(caller: Caller, Path(id): Path<String>) -> Result<Json<Room>, RoomError> {
    caller.rooms.relaunch(&caller.actor, &id).await.map(Json)
}

async fn check_sound(caller: Caller, Path(id): Path<String>) -> Result<Json<Room>, RoomError> {
    caller.rooms.check_sound(&caller.actor, &id).await.map(Json)
}

async fn remove(caller: Caller, Path(id): Path<String>) -> Result<StatusCode, RoomError> {
    caller.rooms.delete(&caller.actor, &id).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn page(caller: Caller, Path(id): Path<String>) -> Result<impl IntoResponse, RoomError> {
    let (title, html) = caller.rooms.page(&caller.actor, &id)?;
    let headers = [
        (header::CONTENT_TYPE, "text/html; charset=utf-8"),
        (header::CONTENT_SECURITY_POLICY, page::POLICY),
        (header::CACHE_CONTROL, "no-store"),
        (header::REFERRER_POLICY, "no-referrer"),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        (header::X_DNS_PREFETCH_CONTROL, "off"),
        (
            HeaderName::from_static("connection-allowlist"),
            page::CONNECTIONS,
        ),
    ];
    Ok((headers, page::document(&title, &html)))
}

#[derive(Deserialize)]
struct RightsOf {
    project: String,
}

async fn rights(caller: Caller, Query(of): Query<RightsOf>) -> Json<Value> {
    Json(json!({ "open": caller.rooms.open_refusal(&caller.actor, &of.project) }))
}

/// What `seat`'s Participant says and asks, until it leaves.
async fn listen(mut stream: SplitStream<WebSocket>, seat: &Seat, flow: &Flow) {
    while let Ok(Some(Ok(message))) = tokio::time::timeout(SILENCE, stream.next()).await {
        match message {
            Message::Binary(frame) => {
                flow.heard.send_if_modified(|frames| {
                    *frames += 1;
                    *frames % HEARD == 0
                });
                seat.say(&frame);
            }
            Message::Text(text) => match serde_json::from_str(&text) {
                Ok(Asked::Mute { muted }) => seat.mute(muted),
                Ok(Asked::Pause { paused }) => seat.pause_claude(paused),
                Ok(Asked::CallClaude) => seat.call_claude(),
                Ok(Asked::NotCalled) => seat.claude_not_called(),
                Ok(Asked::Leaving) => flow.leaves.send_modify(|last| *last = Some(seat.leave())),
                Ok(Asked::Heard { frames }) => flow.arrived.store(frames, Ordering::Relaxed),
                Err(_) => {}
            },
            Message::Close(_) => break,
            Message::Ping(_) | Message::Pong(_) => {}
        }
    }
}

/// What a page asks in an Appel.
#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Asked {
    Mute { muted: bool },
    Pause { paused: bool },
    CallClaude,
    NotCalled,
    Leaving,
    Heard { frames: u64 },
}

/// How the frames of a Participant go, in both ways, and that it leaves.
#[derive(Default)]
struct Flow {
    /// How many it sent.
    heard: watch::Sender<u64>,
    /// How many it says it received.
    arrived: AtomicU64,
    /// Once it leaves, whether it is the last one.
    leaves: watch::Sender<Option<bool>>,
}

/// Ends when the caller may no longer take part in the Appel, with the reason.
async fn until_refused(caller: &Caller, session: &HostedSession) -> String {
    loop {
        tokio::time::sleep(RIGHT).await;
        let (rooms, actor, session) = (caller.rooms.clone(), caller.actor.clone(), session.clone());
        let ask = tokio::task::spawn_blocking(move || rooms.call_refusal(&actor, &session));
        if let Ok(Some(why)) = ask.await {
            return why;
        }
    }
}

async fn harness(caller: Caller) -> Json<HarnessView> {
    Json(caller.rooms.harness(&caller.actor))
}

async fn add_harness(caller: Caller) -> Result<Json<HarnessView>, RoomError> {
    caller.rooms.add_harness(&caller.actor).map(Json)
}

#[derive(Deserialize)]
struct Shown {
    key: Option<String>,
}

/// With an upgrade, takes part in the Appel; without, what it takes to.
async fn join(
    caller: Caller,
    Path(id): Path<String>,
    Query(shown): Query<Shown>,
    upgrade: Result<WebSocketUpgrade, WebSocketUpgradeRejection>,
) -> Result<Response, RoomError> {
    if upgrade.is_ok() && origin::is_foreign(shown.key.as_deref()) {
        return Err(RoomError::Foreign);
    }
    let session = caller.rooms.to_call_in(&caller.actor, &id)?;
    Ok(match upgrade {
        Ok(upgrade) => upgrade.on_upgrade(move |socket| take_part(socket, caller, session)),
        Err(_) => (
            [(header::CACHE_CONTROL, "no-store")],
            Json(json!({ "key": origin::key() })),
        )
            .into_response(),
    })
}

/// A Participant in the Appel of `session`, until it leaves or may no longer
/// stay.
async fn take_part(socket: WebSocket, caller: Caller, session: HostedSession) {
    let (mut sink, stream) = socket.split();
    let person = caller.rooms.person(&caller.actor);
    let flow = Flow::default();
    let over = match caller.rooms.calls().join(&session.id, person).await {
        Err(why) => Some(why),
        // Its seat goes with this, before the socket closes.
        Ok((seat, heard, told)) => match caller.rooms.to_call_in(&caller.actor, &session.id) {
            // Meanwhile, the Room ended.
            Err(why) => Some(why.message()),
            Ok(_) => tokio::select! {
                over = tell(&mut sink, &seat, heard, told, &flow) => over,
                () = listen(stream, &seat, &flow) => None,
                why = until_refused(&caller, &session) => Some(why),
            },
        },
    };
    let leave = async {
        if let Some(message) = over {
            let over = json!({ "type": "over", "message": message });
            sink.send(Message::Text(over.to_string().into())).await?;
        }
        // It answers a Close too: without it, the browser counts a failure.
        sink.close().await
    };
    let _ = tokio::time::timeout(Duration::from_secs(1), leave).await;
}

/// Sends what a Participant hears and what it is told; why it is over, if it is
/// not the connection.
async fn tell(
    sink: &mut SplitSink<WebSocket, Message>,
    seat: &Seat,
    mut heard: mpsc::Receiver<Vec<u8>>,
    mut told: watch::Receiver<Told>,
    flow: &Flow,
) -> Option<String> {
    let call = told.borrow_and_update().call.clone();
    let joined = json!({ "type": "joined", "me": seat.id, "call": call });
    sink.send(Message::Text(joined.to_string().into()))
        .await
        .ok()?;
    let mut sent = 0;
    let mut called = None;
    let mut frames = flow.heard.subscribe();
    let mut leaves = flow.leaves.subscribe();
    let mut beat = tokio::time::interval(BEAT);
    beat.reset();
    loop {
        let to_call = told.borrow().to_call(seat);
        if to_call.is_some() && to_call != called {
            called = to_call;
            let call = json!({ "type": "call_claude" });
            sink.send(Message::Text(call.to_string().into()))
                .await
                .ok()?;
        }
        let message = tokio::select! {
            // It hears nothing more once it leaves.
            Some(frame) = heard.recv() => {
                if sent >= flow.arrived.load(Ordering::Relaxed) + AHEAD {
                    continue;
                }
                sent += 1;
                Message::Binary(frame.into())
            }
            _ = frames.changed() => {
                let frames = *frames.borrow_and_update();
                let heard = json!({ "type": "heard", "frames": frames });
                Message::Text(heard.to_string().into())
            }
            _ = leaves.changed() => {
                let last = *leaves.borrow_and_update();
                Message::Text(json!({ "type": "leaving", "last": last }).to_string().into())
            }
            _ = told.changed() => described(&mut told),
            _ = beat.tick() => described(&mut told),
        };
        if let Some(why) = &told.borrow().over {
            return Some(why.clone());
        }
        sink.send(message).await.ok()?;
    }
}

fn described(told: &mut watch::Receiver<Told>) -> Message {
    let call = &told.borrow_and_update().call;
    Message::Text(json!({ "type": "call", "call": call }).to_string().into())
}

async fn events(caller: Caller, upgrade: WebSocketUpgrade) -> Response {
    upgrade.on_upgrade(move |socket| follow(socket, caller))
}

/// Whether a page may hear of the Appel of each Room, asked now and then: an
/// Appel changes each time somebody speaks.
#[derive(Default)]
struct Rights(HashMap<String, (Instant, bool)>);

impl Rights {
    fn may_hear(&mut self, caller: &Caller, change: &Change) -> bool {
        let ask = || caller.rooms.may_hear(&caller.actor, change);
        let Change::Call(room, _) = change else {
            return ask();
        };
        match self.0.get(room) {
            Some((asked, may)) if asked.elapsed() < RIGHT => *may,
            _ => {
                let may = ask();
                self.0.insert(room.clone(), (Instant::now(), may));
                may
            }
        }
    }
}

/// Tells the page what to read again, until either side leaves.
async fn follow(mut socket: WebSocket, caller: Caller) {
    let mut changes = caller.rooms.changes();
    let mut look = tokio::time::interval(CLAUDE_LOOK);
    let mut rights = Rights::default();
    loop {
        tokio::select! {
            _ = look.tick() => {
                let rooms = caller.rooms.clone();
                tokio::task::spawn_blocking(move || rooms.look_at_claude());
            }
            change = changes.recv() => {
                let message = match change {
                    Ok(change) if !rights.may_hear(&caller, &change) => continue,
                    Ok(Change::Room(_) | Change::Sound(_) | Change::Claude(_)) => {
                        json!({ "type": "rooms" })
                    }
                    Ok(Change::Call(room, call)) => {
                        json!({ "type": "call", "room": room, "call": call })
                    }
                    Ok(Change::Screen { room, revision }) => {
                        json!({ "type": "screen", "room": room.id, "revision": revision })
                    }
                    Ok(Change::Harness) => json!({ "type": "harness" }),
                    Err(RecvError::Lagged(_)) => json!({ "type": "resync" }),
                    Err(RecvError::Closed) => break,
                };
                let message = Message::Text(message.to_string().into());
                if socket.send(message).await.is_err() {
                    break;
                }
            }
            received = socket.recv() => match received {
                Some(Ok(Message::Close(_))) => {
                    // Without its answer, the browser counts a failure. The
                    // answer is queued already: it remains to send it.
                    let flush = SinkExt::flush(&mut socket);
                    let _ = tokio::time::timeout(Duration::from_secs(1), flush).await;
                    break;
                }
                Some(Ok(_)) => {}
                Some(Err(_)) | None => break,
            },
        }
    }
}
