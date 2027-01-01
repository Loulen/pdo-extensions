//! « Send to node » (CAN-8, design of CAN-1, decision 9): the Agent nodes a
//! selection may go to, and the send. The browser makes the PNG of the
//! selection (the CLI sends a file); the daemon keeps it in the extension's
//! data folder and lays, in the node's input, a line that gives it,
//! **without** Enter: the person completes the instruction and submits it. A
//! node in a folder of the daemon's machine reads the file by its absolute
//! path; any other may work on another machine, so the line is the command
//! that writes the image there ([`App::sent_image`]). Laying it is the core's
//! gesture, under the Operation `session` × `type`: refused, nothing is laid
//! and the file goes.
//!
//! A send changes no Canvas: nothing is published of `canvas`.

use pdo_extension_kit::Actor;
use serde::Serialize;

use super::nodes::{gesture, NodeView};
use super::{read, App, CanvasError, NodeState};
use crate::domain::send::{fetched_line, file_stem, image_extension, typed_line};
use crate::domain::CanvasState;

/// An Agent node a selection may go to, with the name of its Canvas.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SendTarget {
    #[serde(flatten)]
    pub node: NodeView,
    pub canvas_name: String,
}

/// What a send did: the file kept, and the node it went to.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Sent {
    /// The name of the image's file, by which the node reads it
    /// (`pdo ext canvas image`).
    pub file: String,
    /// Its absolute path on the daemon's machine, as laid in the input of a
    /// node that works there; `None` for any other.
    pub path: Option<String>,
    pub node: NodeView,
}

/// Whether `node` takes a text in its input: the core lays one in a running
/// session only, not in one set aside.
fn takes_text(node: &NodeView) -> bool {
    let set_aside = node.session.as_ref().is_some_and(|s| s.set_aside.is_some());
    matches!(node.state, NodeState::Running | NodeState::AwaitingUser) && !set_aside
}

impl App {
    /// The running Agent nodes of every active Canvas `actor` may read, by
    /// Canvas (the oldest first), then oldest first; not those whose Garde
    /// de pilotage refuses `actor`.
    pub fn send_targets(&self, actor: &Actor) -> Result<Vec<SendTarget>, CanvasError> {
        let canvases: Vec<_> = self
            .store
            .canvases()?
            .into_iter()
            .filter(|c| c.state() == CanvasState::Active)
            .filter(|c| self.allowed(actor, &read(c)))
            .collect();
        let nodes = self.store.nodes(None)?;
        let mut targets = Vec::new();
        for canvas in &canvases {
            for node in nodes.iter().filter(|n| n.canvas_id == canvas.id) {
                // Who may not open a node sends nothing to it.
                if !self.may_pilot(actor, node, canvas) {
                    continue;
                }
                let view = self.node_view(node.clone(), canvas);
                if takes_text(&view) {
                    targets.push(SendTarget {
                        node: view,
                        canvas_name: canvas.name.clone(),
                    });
                }
            }
        }
        Ok(targets)
    }

    /// Sends the image `bytes` to the Agent node `id`: kept as
    /// `<stem of name>-<unique>.<extension>`, its path laid in the node's
    /// input without Enter, or the command that fetches it, on behalf of
    /// `actor`.
    pub async fn send_to_node(
        &self,
        actor: &Actor,
        id: &str,
        name: Option<&str>,
        bytes: &[u8],
    ) -> Result<Sent, CanvasError> {
        let node = self.find_node(id)?;
        let canvas = self.readable(actor, &node.canvas_id)?;
        // Out of reach of « Go to node », as out of the list.
        Self::active(&canvas)?;
        let extension = image_extension(bytes)?;
        self.authorize_pilot(actor, &node, &canvas)?;
        let view = self.node_view(node, &canvas);
        if !takes_text(&view) {
            let set_aside = view.session.as_ref().is_some_and(|s| s.set_aside.is_some());
            return Err(CanvasError::Conflict(if set_aside {
                format!("agent `{}` is set aside: resume it first", view.name)
            } else {
                format!(
                    "agent `{}` is not running: start or relaunch it first",
                    view.name
                )
            }));
        }
        let kept = self
            .sends
            .keep(&view.id, &file_stem(name), extension, bytes)?;
        let path = view.place.on_the_machine().then_some(kept.path);
        let line = match &path {
            Some(path) => typed_line(path),
            None => fetched_line(&view.id, &kept.file),
        };
        if let Err(error) = gesture(self.host.type_in_session(actor, &view.id, &line)).await {
            self.sends.discard(&view.id, &kept.file);
            return Err(error);
        }
        Ok(Sent {
            file: kept.file,
            path,
            node: view,
        })
    }

    /// The image `file` sent to the node `id`, for its agent or whoever may
    /// send to it: who reads its Canvas and passes its Garde de pilotage.
    pub fn sent_image(&self, actor: &Actor, id: &str, file: &str) -> Result<Vec<u8>, CanvasError> {
        let node = self.find_node(id)?;
        let canvas = self.readable(actor, &node.canvas_id)?;
        self.authorize_pilot(actor, &node, &canvas)?;
        self.sends.read(&node.id, file)?.ok_or_else(|| {
            CanvasError::NotFound(format!("no image `{file}` was sent to `{}`", node.name))
        })
    }
}
