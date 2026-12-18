//! « Send to node » (CAN-8, design of CAN-1, decision 9): the Agent nodes a
//! selection may go to, and the send. The browser makes the PNG of the
//! selection (the CLI sends a file); the daemon keeps it in the extension's
//! data folder and lays, in the node's input, a line giving its absolute
//! path, **without** Enter: the person completes the instruction and submits
//! it. Laying it is the core's gesture, under the Operation `session` ×
//! `type`: refused, nothing is laid and the file goes.
//!
//! A send changes no Canvas: nothing is published of `canvas`.

use pdo_extension_kit::Actor;
use serde::Serialize;

use super::nodes::{gesture, NodeState, NodeView};
use super::{read, App, CanvasError};
use crate::domain::send::{file_stem, image_extension, typed_line};
use crate::domain::{CanvasState, NodeKind};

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
    /// The absolute path of the image, as laid in the node's input.
    pub path: String,
    pub node: NodeView,
}

/// Whether a node of `state` takes a text in its input: the core lays one
/// in a running session only.
fn takes_text(state: NodeState) -> bool {
    matches!(state, NodeState::Running | NodeState::AwaitingUser)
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
                if node.kind != NodeKind::Agent || !self.may_pilot(actor, node, canvas) {
                    continue;
                }
                let view = self.node_view(node.clone());
                if takes_text(view.state) {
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
    /// input without Enter, on behalf of `actor`.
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
        if node.kind != NodeKind::Agent {
            return Err(CanvasError::Invalid(format!(
                "`{}` is a terminal: an image goes to an agent",
                node.name
            )));
        }
        self.authorize_pilot(actor, &node, &canvas)?;
        if !takes_text(self.node_view(node.clone()).state) {
            return Err(CanvasError::Conflict(format!(
                "agent `{}` is not running: start or relaunch it first",
                node.name
            )));
        }
        let path = self.sends.keep(&file_stem(name), extension, bytes)?;
        if let Err(error) = gesture(
            self.host
                .type_in_session(actor, &node.id, &typed_line(&path)),
        )
        .await
        {
            self.sends.discard(&path);
            return Err(error);
        }
        Ok(Sent {
            path,
            node: self.node_view(node),
        })
    }
}
