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
    /// No Appel in a Room that is over.
    Terminated,
    /// A page of another site asks to take part in an Appel.
    Foreign,
    /// The Room shows no page Claude wrote.
    NoPage,
    /// What Claude shows could not be written on the disk.
    NotKept(std::io::Error),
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

impl RoomError {
    /// What an agent reads of it.
    pub fn for_an_agent(&self) -> String {
        match self {
            Self::Denied(denied) => denied.for_an_agent(),
            other => other.message(),
        }
    }

    /// What a person reads of it.
    pub fn message(&self) -> String {
        self.parts().2
    }

    /// Its status, its slug and its message.
    fn parts(&self) -> (StatusCode, &'static str, String) {
        match self {
            Self::Denied(denied) => (
                StatusCode::FORBIDDEN,
                pdo_extension_kit::OPERATION_REFUSED,
                denied.sentence().into(),
            ),
            Self::Invalid(message) => (StatusCode::BAD_REQUEST, "invalid", message.clone()),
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
            Self::Terminated => (
                StatusCode::CONFLICT,
                "terminated",
                "This room is terminated.".into(),
            ),
            Self::Foreign => (
                StatusCode::FORBIDDEN,
                "foreign",
                "A call is joined from PDO, not from another site.".into(),
            ),
            Self::NoPage => (
                StatusCode::NOT_FOUND,
                "no_page",
                "Claude shows no page in this room any more.".into(),
            ),
            Self::NotKept(e) => (
                StatusCode::INTERNAL_SERVER_ERROR,
                "not_kept",
                format!("Room could not write it on the disk: {e}."),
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
        }
    }
}

impl IntoResponse for RoomError {
    fn into_response(self) -> Response {
        if let Self::Denied(denied) = self {
            return denied.into_response();
        }
        let (status, slug, message) = self.parts();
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
