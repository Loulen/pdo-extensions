// How a Node de canvas stands, outside React (ACD-723): its state, and while
// nothing runs it yet or any more, why. A node waits for a place on a Runner,
// is prepared there, runs, and is set aside when it waits for someone too
// long. Its state is its session's, its place in the line its Run's.
import type { CanvasNode, NodeState, RunStanding } from "./api";

export type NodeStanding = NodeState | "waiting" | "preparing" | "set_aside";

/** How each standing reads in a node's header. */
const LABEL: Record<NodeStanding, string> = {
  not_started: "Not started",
  waiting: "Waiting for a place",
  preparing: "Preparing",
  starting: "Starting",
  running: "Running",
  awaiting_user: "Awaiting you",
  set_aside: "Set aside",
  ended: "Ended",
};

/** What is known of a node's Run: `null` when it cannot be read, `undefined` not read yet. */
export type KnownRun = RunStanding | null | undefined;

/** How `node` stands, `run` being what is known of its Run. */
export function standingOf(node: Pick<CanvasNode, "state" | "session">, run?: KnownRun): NodeStanding {
  const { state, session } = node;
  if (state === "ended" || state === "not_started" || !session) return state;
  if (session.set_aside) return "set_aside";
  if (state !== "starting" || session.run_id === null) return state;
  // Its Run, once read, knows best whether it left the line.
  if (run ? run.status === "waiting_for_runner" : session.waiting) return "waiting";
  return run === undefined || run?.status === "preparing" ? "preparing" : state;
}

/** Whether where the Run of `node` stands is worth reading: it waits in a line, or is prepared. */
export function followsRun(node: Pick<CanvasNode, "state" | "session">): boolean {
  const session = node.session;
  if (!session?.run_id || node.state === "ended") return false;
  return node.state === "starting" || session.set_aside?.phase === "waiting";
}

/** « 1st », « 2nd », « 3rd », « 11th »: a place in the line. */
export function ordinal(rank: number): string {
  const tens = rank % 100;
  const suffix = tens >= 11 && tens <= 13 ? "th" : (["th", "st", "nd", "rd"][rank % 10] ?? "th");
  return `${rank}${suffix}`;
}

const inLine = (rank: number | undefined) => (rank ? ` · ${ordinal(rank)} in line` : "");

/** What the chip of a node says. */
export function standingLabel(node: Pick<CanvasNode, "state" | "session">, run?: KnownRun): string {
  const standing = standingOf(node, run);
  const rank = standing === "waiting" ? run?.queue_rank : undefined;
  return rank ? `${LABEL[standing]} · ${ordinal(rank)}` : LABEL[standing];
}

/** « Waiting for a Runner · 2nd in line ». */
export function waitingTitle(run: KnownRun): string {
  return `Waiting for a Runner${inLine(run?.queue_rank)}`;
}

/** « Preparing on box-1 · cloning atlas-web… »; `repository`: the name of the one it copies. */
export function preparingTitle(run: KnownRun, repository: string | null): string {
  const preparation = run?.preparation;
  if (!preparation) return "Preparing";
  const cloning = preparation.no_repo ? "making its folder" : ["cloning", repository].filter(Boolean).join(" ");
  return `Preparing on ${preparation.runner_name} · ${preparation.phase === "cloning" ? cloning : preparation.phase}…`;
}

/** What the foot of a node set aside says. */
export function setAsideText(node: Pick<CanvasNode, "session">, run: KnownRun): string {
  const aside = node.session?.set_aside;
  const kept = aside?.answered ? " · your answer is kept" : "";
  if (aside?.phase === "waiting") return `Waiting for a Runner to resume${inLine(run?.set_aside?.queue_rank)}${kept}`;
  if (aside?.phase === "resuming") return `Resuming${aside.resuming_on ? ` on ${aside.resuming_on}` : ""}…${kept}`;
  return "Set aside while it waited: its place went to others, its conversation is kept.";
}

/** The escape sequences of a terminal: colours, cursor, titles. */
const ESCAPES = /\u001b(?:\[[0-?]*[ -/]*[@-~]|\][^\u0007\u001b]*(?:\u0007|\u001b\\)?|[()][A-Z0-9]|[=>78cM])/g;

/** A screen the core kept, as text: without its colours nor the empty rows under its last line. */
export function screenText(content: string): string {
  return content
    .replace(ESCAPES, "")
    .split(/\r?\n/)
    .map((row) => row.trimEnd())
    .join("\n")
    .trimEnd();
}
