//! The scene of a Canvas: its Excalidraw Elements, each versioned, and the
//! binary files its images point to.
//!
//! Elements reconcile one by one, the way Excalidraw does it (ADR-0011): the
//! higher `version` wins; at equal versions, the lower `versionNonce` wins (the
//! same rule on every side, so every side converges). A deleted Element is
//! kept (`isDeleted`), so that an older copy never brings it back.

use std::cmp::Ordering;

use pdo_extension_kit::serde_json::Value;
use serde::Serialize;

/// Excalidraw's background when a scene has none.
pub const DEFAULT_BACKGROUND: &str = "#ffffff";

/// The largest file (an image) a Canvas takes, in bytes.
pub const FILE_MAX: usize = 25 * 1024 * 1024;

/// The highest `version` an Element is kept with: the largest integer a
/// browser counts exactly (`Number.MAX_SAFE_INTEGER`). Past it, Excalidraw's
/// reconciliation no longer tells versions apart, and the daemon could not
/// put a copy above it. A version sent above it is brought down to it, and
/// at the ceiling the last copy saved wins, so that nobody can freeze an
/// Element by sending it there.
pub const MAX_VERSION: i64 = (1 << 53) - 1;

/// What makes an Element unreadable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SceneError(pub String);

impl std::fmt::Display for SceneError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// One Excalidraw Element, as stored: what reconciliation reads, and the whole
/// JSON, kept as Excalidraw wrote it.
#[derive(Debug, Clone, PartialEq)]
pub struct Element {
    pub id: String,
    pub version: i64,
    pub version_nonce: i64,
    /// Excalidraw's fractional index (`index`): the stacking order, bottom
    /// first. `None` for an Element written before Excalidraw had one.
    pub index: Option<String>,
    pub deleted: bool,
    pub data: Value,
}

impl Element {
    /// The Element Excalidraw serialized as `data`: it needs a string `id`
    /// and integer `version` and `versionNonce`.
    pub fn from_json(data: Value) -> Result<Self, SceneError> {
        let id = data
            .get("id")
            .and_then(Value::as_str)
            .filter(|id| !id.is_empty())
            .ok_or_else(|| SceneError("an element needs a string `id`".into()))?
            .to_string();
        let integer = |key: &str| {
            data.get(key)
                .and_then(|v| v.as_i64().or_else(|| v.as_f64().map(|f| f as i64)))
                .ok_or_else(|| SceneError(format!("element `{id}` needs an integer `{key}`")))
        };
        let version = integer("version")?;
        let version_nonce = integer("versionNonce")?;
        let index = data
            .get("index")
            .and_then(Value::as_str)
            .map(str::to_string);
        let deleted = data
            .get("isDeleted")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        Ok(Self {
            id,
            version,
            version_nonce,
            index,
            deleted,
            data,
        })
    }

    /// An Element a client sends: readable as by [`Element::from_json`], its
    /// `version` brought down to [`MAX_VERSION`] when above it.
    pub fn from_sent(data: Value) -> Result<Self, SceneError> {
        let mut element = Self::from_json(data)?;
        if element.version > MAX_VERSION {
            element.version = MAX_VERSION;
            element.data["version"] = Value::from(MAX_VERSION);
        }
        Ok(element)
    }

    /// Whether this copy replaces `stored` (the copy the daemon holds, if
    /// any): a higher version, or the same version with a lower nonce. At
    /// [`MAX_VERSION`], where no copy can go higher, any copy that differs
    /// from the stored one wins.
    pub fn wins_over(&self, stored: Option<&Element>) -> bool {
        match stored {
            None => true,
            Some(stored) if self.version >= MAX_VERSION => stored.data != self.data,
            Some(stored) => match self.version.cmp(&stored.version) {
                Ordering::Greater => true,
                Ordering::Less => false,
                Ordering::Equal => self.version_nonce < stored.version_nonce,
            },
        }
    }
}

/// What the daemon knows of a binary file of a Canvas, without its bytes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FileMeta {
    pub id: String,
    pub mime_type: String,
    /// When Excalidraw created it (ms since the epoch).
    pub created: i64,
}

/// Whether `mime_type` is a file a Canvas takes: an image.
pub fn accepts_file(mime_type: &str) -> bool {
    let essence = mime_type.split(';').next().unwrap_or_default().trim();
    essence.starts_with("image/") && essence.len() > "image/".len()
}

/// Whether `id` can name a file: Excalidraw's ids are hashes or nanoids.
pub fn valid_file_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

#[cfg(test)]
mod tests {
    use super::*;
    use pdo_extension_kit::serde_json::json;

    fn element(version: i64, nonce: i64) -> Element {
        Element::from_json(json!({
            "id": "e1", "type": "rectangle", "version": version, "versionNonce": nonce,
            "index": "a0",
        }))
        .unwrap()
    }

    #[test]
    fn reads_what_reconciliation_needs_and_keeps_the_rest() {
        let e = Element::from_json(json!({
            "id": "e1", "type": "text", "version": 3, "versionNonce": 99,
            "index": "a1", "isDeleted": true, "text": "hello",
        }))
        .unwrap();
        assert_eq!((e.id.as_str(), e.version, e.version_nonce), ("e1", 3, 99));
        assert_eq!(e.index.as_deref(), Some("a1"));
        assert!(e.deleted);
        assert_eq!(e.data["text"], "hello");
        assert!(Element::from_json(json!({ "version": 1, "versionNonce": 1 })).is_err());
        assert!(Element::from_json(json!({ "id": "x", "versionNonce": 1 })).is_err());
    }

    #[test]
    fn a_sent_element_keeps_its_version_within_what_a_browser_counts() {
        let sent = |version: i64| {
            Element::from_sent(json!({
                "id": "e1", "type": "rectangle", "version": version, "versionNonce": 1,
            }))
        };
        assert_eq!(sent(MAX_VERSION).unwrap().version, MAX_VERSION);
        for above in [MAX_VERSION + 1, i64::MAX] {
            let e = sent(above).unwrap();
            assert_eq!(
                (e.version, &e.data["version"]),
                (MAX_VERSION, &json!(MAX_VERSION))
            );
        }
        // What the daemon already holds still reads.
        assert!(Element::from_json(json!({
            "id": "e1", "version": MAX_VERSION + 1, "versionNonce": 1,
        }))
        .is_ok());
    }

    #[test]
    fn the_higher_version_wins_then_the_lower_nonce() {
        assert!(element(1, 5).wins_over(None));
        assert!(element(2, 9).wins_over(Some(&element(1, 1))));
        assert!(!element(1, 1).wins_over(Some(&element(2, 9))));
        assert!(element(2, 3).wins_over(Some(&element(2, 4))));
        assert!(!element(2, 4).wins_over(Some(&element(2, 3))));
        // The same copy changes nothing.
        assert!(!element(2, 4).wins_over(Some(&element(2, 4))));
    }

    #[test]
    fn at_the_highest_version_the_last_copy_wins() {
        let at = |nonce: i64, text: &str| {
            Element::from_json(json!({
                "id": "e1", "version": MAX_VERSION, "versionNonce": nonce, "text": text,
            }))
            .unwrap()
        };
        assert!(at(9, "b").wins_over(Some(&at(1, "a"))));
        assert!(!at(1, "a").wins_over(Some(&at(1, "a"))));
        // Whatever the daemon holds above it, a copy at it wins.
        let beyond = Element::from_json(json!({
            "id": "e1", "version": MAX_VERSION + 5, "versionNonce": 1,
        }))
        .unwrap();
        assert!(at(9, "b").wins_over(Some(&beyond)));
    }

    #[test]
    fn a_canvas_takes_images_only() {
        assert!(accepts_file("image/png"));
        assert!(accepts_file("image/svg+xml; charset=utf-8"));
        assert!(!accepts_file("text/html"));
        assert!(!accepts_file("image/"));
        assert!(valid_file_id("4d2f9a_b-c"));
        assert!(!valid_file_id("../etc"));
        assert!(!valid_file_id(""));
    }
}
