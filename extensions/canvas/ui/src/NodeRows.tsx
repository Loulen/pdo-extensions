// Nodes a confirmation lists before their sessions end (design of CAN-1,
// decision 10): deleting the Element of a node that holds a session, and
// moving a Canvas with active nodes to the Trash. Each node: its name, its
// state, how long it has run since it was last launched (its journal says when).
import { ConfirmDialog, useHostedSession } from "@pdo/extension-ui";
import type { CanvasNode } from "./api";
import { standingLabel } from "./standing";
import { runningFor, type NodeElement } from "./nodeScene";

/** « Terminate and delete this node? »: each node whose session would end. */
export function ConfirmDeleteNodes({
  asked,
  nodes,
  onConfirm,
  onClose,
}: {
  asked: NodeElement[];
  nodes: ReadonlyMap<string, CanvasNode>;
  onConfirm: () => void;
  onClose: () => void;
}) {
  const listed = [...new Set(asked.map((a) => a.node))].flatMap((id) => nodes.get(id) ?? []);
  const one = listed.length === 1;
  return (
    <ConfirmDialog
      title={one ? "Terminate and delete this node?" : `Terminate and delete these ${listed.length} nodes?`}
      actionLabel="Terminate and delete"
      danger
      onConfirm={onConfirm}
      onClose={onClose}
    >
      <NodeRows nodes={listed} />
      <p className="mt-3 text-sm text-text-2">
        {one ? "Its session ends now and its conversation is forgotten." : "Their sessions end now and their conversations are forgotten."}{" "}
        Ctrl+Z puts {one ? "the node" : "them"} back, not started, with {one ? "its" : "their"} configuration and prompt.
      </p>
    </ConfirmDialog>
  );
}

/** Nodes as a confirmation lists them: name, state, how long they have run. */
export function NodeRows({ nodes }: { nodes: CanvasNode[] }) {
  return (
    <ul className="flex w-full flex-col gap-1" data-testid="node-rows">
      {nodes.map((node) => (
        <NodeRow key={node.id} node={node} />
      ))}
    </ul>
  );
}

function NodeRow({ node }: { node: CanvasNode }) {
  return (
    <li
      className="flex items-center gap-3 rounded border border-line bg-surface-2 px-2 py-1.5"
      data-testid="node-row"
    >
      <span className="min-w-0 flex-1 truncate font-mono text-sm text-text">{node.name}</span>
      <span className="shrink-0 text-xs text-text-3">
        {standingLabel(node).toLowerCase()}
        {node.session && <RunningFor session={node.session} />}
      </span>
    </li>
  );
}

/** How long its session has run since it was last opened or relaunched: its
 *  journal's last such entry, else when it was first opened (the journal not
 *  read yet, or not readable). */
function RunningFor({ session }: { session: NonNullable<CanvasNode["session"]> }) {
  const { events } = useHostedSession(session.id);
  const launched = events.findLast((event) => event.kind === "opened" || event.kind === "relaunched");
  return <>{` · ${runningFor(launched?.at ?? session.started_at)}`}</>;
}
