//! Whether who opens the WebSocket of an Appel is a page of PDO: no browser
//! applies CORS to one, so a page of another site could open it with the
//! person's session, and send or hear sound.
//!
//! The headers do not tell it here. The core replaces `Host` before it relays a
//! request, Chrome does not send `Sec-Fetch-Site` with a WebSocket, and PDO is
//! often open at another address than its Public URL: `localhost`, when that
//! URL has the name of the machine. The core checks the origin itself, but only
//! since 2.137.
//!
//! So a page shows a key, which it reads by a request of its own: that answer,
//! a browser gives it to PDO's origin alone.

use std::sync::LazyLock;

/// Another one each time Room starts: a page reads it for each Appel.
static KEY: LazyLock<String> = LazyLock::new(|| uuid::Uuid::new_v4().simple().to_string());

/// What a page of PDO shows. Never in an answer that allows another origin.
pub fn key() -> &'static str {
    &KEY
}

/// Whether who shows `key` is not a page of PDO.
pub fn is_foreign(key: Option<&str>) -> bool {
    key != Some(&KEY)
}
