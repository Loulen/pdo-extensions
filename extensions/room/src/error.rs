//! Why a gesture on a Room did not happen, and how the API answers it.
//!
//! `{"error": <slug>, "message"}`: a person reads the message. A refusal of the
//! core is the core's own 403, with its sentence.

use pdo_extension_kit::axum::http::StatusCode;
use pdo_extension_kit::axum::response::{IntoResponse, Response};
use pdo_extension_kit::axum::Json;
use pdo_extension_kit::serde_json::json;
use pdo_extension_kit::{Denied, HostedRefusal};

#[derive(Debug)]
pub enum RoomError {
    Denied(Denied),
    Invalid(String),
    /// No such Room, or one the caller may not read.
    NotFound,
    NameTaken,
    HarnessMissing,
    /// Relaunched, the Room has no conversation to go on with, and the caller
    /// may not start it anew.
    NoConversation,
    /// What the core answered, other than a refusal.
    Core(HostedRefusal),
    /// The extension has not started.
    Unavailable,
}

impl From<Denied> for RoomError {
    fn from(denied: Denied) -> Self {
        Self::Denied(denied)
    }
}

impl IntoResponse for RoomError {
    fn into_response(self) -> Response {
        let (status, slug, message) = match self {
            Self::Denied(denied) => return denied.into_response(),
            Self::Invalid(message) => (StatusCode::BAD_REQUEST, "invalid", message),
            Self::NotFound => (
                StatusCode::NOT_FOUND,
                "not_found",
                "This room no longer exists.".into(),
            ),
            Self::NameTaken => (
                StatusCode::CONFLICT,
                "name_taken",
                "A room already has this name.".into(),
            ),
            Self::HarnessMissing => (
                StatusCode::CONFLICT,
                "harness_missing",
                "Room needs the claude-voice harness.".into(),
            ),
            Self::NoConversation => (
                StatusCode::CONFLICT,
                "no_conversation",
                "This room has no conversation to go on with. Delete it, then open a new one."
                    .into(),
            ),
            Self::Core(refusal) => (
                StatusCode::from_u16(refusal.status).unwrap_or(StatusCode::BAD_GATEWAY),
                "core",
                sentence(&refusal.message),
            ),
            Self::Unavailable => (
                StatusCode::SERVICE_UNAVAILABLE,
                "unavailable",
                "Room is starting.".into(),
            ),
        };
        (status, Json(json!({ "error": slug, "message": message }))).into_response()
    }
}

/// A message of the core as a sentence: `session cap reached (4/4…)`.
fn sentence(message: &str) -> String {
    let mut letters = message.chars();
    let first = letters.next().map(|c| c.to_uppercase().to_string());
    let text = first.unwrap_or_default() + letters.as_str();
    if text.ends_with(['.', '!', '?']) {
        text
    } else {
        text + "."
    }
}

#[cfg(test)]
mod tests {
    use super::sentence;

    #[test]
    fn a_message_of_the_core_reads_as_a_sentence() {
        assert_eq!(sentence("session cap reached"), "Session cap reached.");
        assert_eq!(sentence("Wait."), "Wait.");
        assert_eq!(sentence(""), ".");
    }
}
