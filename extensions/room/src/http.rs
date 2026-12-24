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
//! - `GET /v1/events`, a WebSocket: `{"type": "rooms"}`, `{"type": "harness"}`,
//!   `{"type": "resync"}`, each time something is to be read again; and
//!   `{"type": "screen", "room": <id>, "revision": <number, or null>}` when a
//!   Room shows something else (`null`: nothing any more). A `revision` grows
//!   with each content: whoever keeps the last one seen, the page or anything
//!   else in PDO, knows that there is a new one. `GET /v1/rooms` gives it too,
//!   in `screen`.

use std::sync::{Arc, OnceLock};
use std::time::Duration;

use pdo_extension_kit::axum::extract::rejection::JsonRejection;
use pdo_extension_kit::axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use pdo_extension_kit::axum::extract::{FromRequestParts, Path, Query};
use pdo_extension_kit::axum::http::request::Parts;
use pdo_extension_kit::axum::http::{header, HeaderName, StatusCode};
use pdo_extension_kit::axum::response::{IntoResponse, Response};
use pdo_extension_kit::axum::routing::{delete, get, post};
use pdo_extension_kit::axum::{Extension, Json, Router};
use pdo_extension_kit::serde_json::{json, Value};
use pdo_extension_kit::Actor;
use serde::Deserialize;
use tokio::sync::broadcast::error::RecvError;

use crate::error::RoomError;
use crate::page;
use crate::session::{Change, HarnessView, Room, Rooms};

/// The page's module, under `/ext/room`.
pub const BUNDLE_PATH: &str = "/room.js";
/// The icon of the top bar, under `/ext/room`.
pub const ICON_PATH: &str = "/icon.svg";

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
        .route("/v1/rights", get(rights))
        .route("/v1/harness", get(harness).post(add_harness))
        .route("/v1/events", get(events))
        .with_state(rooms)
}

/// Who calls, and the Rooms.
struct Call {
    actor: Actor,
    rooms: Arc<Rooms>,
}

impl FromRequestParts<Started> for Call {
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

async fn list(call: Call) -> Json<Vec<Room>> {
    Json(call.rooms.list(&call.actor))
}

#[derive(Deserialize)]
struct NewRoom {
    name: String,
    project_id: String,
}

async fn open(
    call: Call,
    body: Result<Json<NewRoom>, JsonRejection>,
) -> Result<(StatusCode, Json<Room>), RoomError> {
    let Json(new) = body.map_err(|e| RoomError::Invalid(e.body_text()))?;
    let room = call
        .rooms
        .open(&call.actor, &new.name, &new.project_id)
        .await?;
    Ok((StatusCode::CREATED, Json(room)))
}

async fn terminate(call: Call, Path(id): Path<String>) -> Result<Json<Room>, RoomError> {
    call.rooms.terminate(&call.actor, &id).await.map(Json)
}

async fn relaunch(call: Call, Path(id): Path<String>) -> Result<Json<Room>, RoomError> {
    call.rooms.relaunch(&call.actor, &id).await.map(Json)
}

async fn check_sound(call: Call, Path(id): Path<String>) -> Result<Json<Room>, RoomError> {
    call.rooms.check_sound(&call.actor, &id).await.map(Json)
}

async fn remove(call: Call, Path(id): Path<String>) -> Result<StatusCode, RoomError> {
    call.rooms.delete(&call.actor, &id).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn page(call: Call, Path(id): Path<String>) -> Result<impl IntoResponse, RoomError> {
    let (title, html) = call.rooms.page(&call.actor, &id)?;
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

async fn rights(call: Call, Query(of): Query<RightsOf>) -> Json<Value> {
    Json(json!({ "open": call.rooms.open_refusal(&call.actor, &of.project) }))
}

async fn harness(call: Call) -> Json<HarnessView> {
    Json(call.rooms.harness(&call.actor))
}

async fn add_harness(call: Call) -> Result<Json<HarnessView>, RoomError> {
    call.rooms.add_harness(&call.actor).map(Json)
}

async fn events(call: Call, upgrade: WebSocketUpgrade) -> Response {
    upgrade.on_upgrade(move |socket| follow(socket, call))
}

/// Tells the page what to read again, until either side leaves.
async fn follow(mut socket: WebSocket, call: Call) {
    let mut changes = call.rooms.changes();
    loop {
        tokio::select! {
            change = changes.recv() => {
                let message = match change {
                    Ok(change) if !call.rooms.may_hear(&call.actor, &change) => continue,
                    Ok(Change::Room(_) | Change::Sound(_)) => json!({ "type": "rooms" }),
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
                    let flush = futures_util::SinkExt::flush(&mut socket);
                    let _ = tokio::time::timeout(Duration::from_secs(1), flush).await;
                    break;
                }
                Some(Ok(_)) => {}
                Some(Err(_)) | None => break,
            },
        }
    }
}
