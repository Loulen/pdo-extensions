//! The rules of `canvas`, pure: what a Canvas is (its name, its Projet, the
//! Trash), how its scene reconciles, Element by Element, the geometry of its
//! image (ADR-0011), its `.excalidraw` file, its Nodes de canvas (ADR-0014),
//! what is sent to them.

pub mod canvas;
pub mod export;
pub mod image;
pub mod node;
pub mod scene;
pub mod send;

pub use canvas::{Canvas, CanvasState};
pub use node::{CopyChoice, Node, NodeConfig, NodeKind};
pub use scene::{Element, FileMeta, SceneError};

/// A rule of the domain that a request breaks: answered `400`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Invalid(pub String);

impl std::fmt::Display for Invalid {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
