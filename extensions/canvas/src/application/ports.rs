//! What the use cases need from the outside: where Canvases and their scenes
//! are kept, what turns the SVG of a scene into pixels, and where the images
//! sent to nodes are kept. The core's mechanisms (authorization, events) come through the
//! API's own port, [`pdo_extension_kit::Host`].

use std::collections::HashSet;

use crate::domain::image::{Frame, Render};
use crate::domain::{Canvas, Element, FileMeta, Node};

/// A failure of the store.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StoreError {
    /// A constraint of the database refused the write.
    Conflict(String),
    Storage(String),
}

impl std::fmt::Display for StoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            StoreError::Conflict(m) | StoreError::Storage(m) => f.write_str(m),
        }
    }
}

/// What a save of a scene changed.
#[derive(Debug, Clone, PartialEq)]
pub struct SaveOutcome {
    /// The Elements that replaced the stored ones (or were new): what the
    /// others present on the Canvas receive.
    pub applied: Vec<Element>,
    /// The stored copies that beat an Element of the save: what its sender
    /// takes in place of its own, to converge.
    pub stale: Vec<Element>,
    /// The background, when the save changed it.
    pub background: Option<String>,
    /// The scene's version after the save: bumped only when something changed.
    pub scene_version: i64,
    /// Whether the save changed the scene (an Element, the background).
    pub changed: bool,
}

/// Where Canvases, their Elements and their files are kept.
pub trait Store: Send + Sync {
    /// Every Canvas, the Trash included, oldest first.
    fn canvases(&self) -> Result<Vec<Canvas>, StoreError>;
    fn canvas(&self, id: &str) -> Result<Option<Canvas>, StoreError>;
    fn insert(&self, canvas: &Canvas) -> Result<(), StoreError>;
    /// Writes everything of `canvas` but its scene.
    fn update(&self, canvas: &Canvas) -> Result<(), StoreError>;
    /// Deletes `id` for good, with its Elements and files.
    fn purge(&self, id: &str) -> Result<(), StoreError>;

    /// The Elements of `canvas_id` in stacking order, bottom first; the deleted
    /// ones only with `include_deleted`.
    fn elements(&self, canvas_id: &str, include_deleted: bool) -> Result<Vec<Element>, StoreError>;
    /// Reconciles `incoming` with the stored Elements, one by one
    /// ([`Element::wins_over`]), sets the background when given, and stamps
    /// `at` on the Canvas when something changed; all in one transaction.
    fn save_scene(
        &self,
        canvas_id: &str,
        incoming: Vec<Element>,
        background: Option<String>,
        at: &str,
    ) -> Result<SaveOutcome, StoreError>;

    fn files(&self, canvas_id: &str) -> Result<Vec<FileMeta>, StoreError>;
    fn file(&self, canvas_id: &str, id: &str) -> Result<Option<(FileMeta, Vec<u8>)>, StoreError>;
    /// Stores a file once: `false` when `canvas_id` already had `meta.id`
    /// (left as it was: a file never changes under its id).
    fn put_file(&self, canvas_id: &str, meta: &FileMeta, bytes: &[u8]) -> Result<bool, StoreError>;

    /// The image of `canvas_id`, if a browser sent one.
    fn render(&self, canvas_id: &str) -> Result<Option<Render>, StoreError>;
    /// The version of the scene the image of `canvas_id` shows, without
    /// reading its SVG.
    fn render_version(&self, canvas_id: &str) -> Result<Option<i64>, StoreError>;
    /// Keeps `render` as the image of `canvas_id` unless the one held shows a
    /// later version of the scene: whether it was kept.
    fn put_render(&self, canvas_id: &str, render: &Render) -> Result<bool, StoreError>;

    /// Every node, oldest first; only those of `canvas_id` when given.
    fn nodes(&self, canvas_id: Option<&str>) -> Result<Vec<Node>, StoreError>;
    fn node(&self, id: &str) -> Result<Option<Node>, StoreError>;
    fn insert_node(&self, node: &Node) -> Result<(), StoreError>;
    /// Writes everything of `node` but its Canvas and its creation.
    fn update_node(&self, node: &Node) -> Result<(), StoreError>;
    /// The ids of the Terminals the update took off the Canvases (ADR-0014):
    /// no Element shows one again.
    fn removed_terminals(&self) -> Result<HashSet<String>, StoreError>;
}

/// What the rasterizer could not do with an SVG.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RasterError(pub String);

/// The SVG of a scene, turned into pixels (ADR-0011: `resvg`, with
/// Excalidraw's fonts).
pub trait Raster: Send + Sync {
    /// The size of `svg` (its width and height, in the Canvas's units), or
    /// why it cannot be read.
    fn size(&self, svg: &str) -> Result<(f64, f64), RasterError>;
    /// The PNG of `frame`, out of `svg`, the image whose top left corner lies
    /// at `origin` in the Canvas.
    fn png(&self, svg: &str, origin: (f64, f64), frame: &Frame) -> Result<Vec<u8>, RasterError>;
    /// `svg` as a file to open anywhere: with the fonts its texts use.
    fn standalone(&self, svg: &str) -> String;
}

/// An image sent to a node, as kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeptImage {
    /// The absolute path of its file, on the daemon's machine.
    pub path: String,
    /// The name of its file, which the node asks it by.
    pub file: String,
}

/// Where the images sent to nodes are kept, those of each node apart: the
/// extension's data folder, out of any repository of the user's. Its failures
/// are a store's ([`StoreError::Storage`]): the daemon could not write.
pub trait Sends: Send + Sync {
    /// Keeps `bytes`, sent to the node `node`, in a new file
    /// `<stem>-<unique>.<extension>`.
    fn keep(
        &self,
        node: &str,
        stem: &str,
        extension: &str,
        bytes: &[u8],
    ) -> Result<KeptImage, StoreError>;
    /// The image `file` sent to the node `node`; `None` when there is none.
    fn read(&self, node: &str, file: &str) -> Result<Option<Vec<u8>>, StoreError>;
    /// Deletes the image `file` sent to `node`, the send having failed.
    fn discard(&self, node: &str, file: &str);
    /// Deletes every image sent to `node`, gone for good.
    fn forget(&self, node: &str);
}
