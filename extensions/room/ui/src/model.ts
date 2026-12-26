import type { Call, Person, Project, Room, Sound } from "./api";

export const isLive = (room: Room) => room.state !== "ended";

/** What Claude does, as its title line and the strip of its pane say it. */
export function claudeState(room: Room): { tone: "running" | "awaiting"; label: string } {
  if (room.first_question || room.waiting || room.state === "awaiting_user") return { tone: "awaiting", label: "Waiting for you" };
  return { tone: "running", label: room.state === "starting" ? "Starting" : "Running" };
}

const CLAUDE_IN_CALL: Record<Call["claude"], string> = {
  joining: "Joining…",
  listening: "Listening",
  speaking: "Speaking",
  waiting: "Waiting for you",
  ended: "Call ended",
};

/** The colour of what is not business as usual. */
const TONE: Partial<Record<Call["claude"], string>> = { waiting: "text-st-await", ended: "text-st-failed" };

/** What Claude does in a call, and its colour, as the list and the bar say it.
 *  On pause, it still asks for an approval, or leaves. */
export function claudeInCall({ claude, paused_by }: Pick<Call, "claude" | "paused_by">): { label: string; tone: string } {
  if (paused_by && claude !== "ended" && claude !== "waiting") {
    return { label: `Paused by ${firstName(paused_by)}`, tone: "text-st-await" };
  }
  return { label: CLAUDE_IN_CALL[claude], tone: TONE[claude] ?? "text-text-3" };
}

/** Claude is in its call, and nobody else. */
export const isLeftOpen = (call: Call | null) => call?.participants.length === 0;

/** « Bob » for Bob Leroy, where there is little room; whoever is no person of
 *  the instance has no first name. */
export const firstName = ({ actor, name }: Person) => (actor.kind === "identified" ? name.trim().split(/\s+/)[0] : name);

/** Whose account hears a call, and with whose rights Claude does what is asked. */
export function accountUsed({ mine, launched_by: by }: Pick<Room, "mine" | "launched_by">): { label: string; description: string } {
  if (mine) {
    return {
      label: "Voices go to Anthropic through your Claude account.",
      description: "What anyone asks in the call runs with your rights.",
    };
  }
  return {
    label: `Your voice goes to Anthropic through ${by ? `${by.name}'s Claude account` : "the Claude account of the person who launched this room"}.`,
    description: `What you ask runs with ${by ? `${firstName(by)}'s` : "their"} rights.`,
  };
}

export interface Group extends Project {
  rooms: Room[];
}

/** One group per Project, in the core's order, then those only a Room names. */
export function groupRooms(rooms: Room[], projects: Project[]): Group[] {
  const groups = new Map<string, Group>(projects.map(({ id, name }) => [id, { id, name, rooms: [] }]));
  for (const room of rooms) {
    const id = room.project_id ?? "";
    let group = groups.get(id);
    if (!group) groups.set(id, (group = { id, name: room.project_name ?? id, rooms: [] }));
    group.rooms.push(room);
  }
  return [...groups.values()];
}

/** The page of a Room, within PDO. */
export const roomLink = (id: string) => `#/ext/room/topbar/end/${encodeURIComponent(id)}`;

/** The address of a Room: its page's, opened on it. */
export const deepLink = (id: string) => `${window.location.origin}/${roomLink(id)}`;

const KEYBOARD = "Until then, work with Claude in the terminal.";

export interface SoundProblem {
  title: string;
  text: string;
  /** What installs what is missing. */
  command?: string;
  /** Looking again may find it solved. */
  canCheck: boolean;
}

/** Why a live Room has no sound; `null` when it has one, or soon will. */
export function soundProblem(sound: Sound): SoundProblem | null {
  switch (sound.state) {
    case "missing": {
      const packages = sound.packages.length === 1 ? "a package is" : "two packages are";
      return {
        title: `No sound: ${packages} missing on the machine that runs PDO`,
        text: `${sound.command}. ${KEYBOARD}`,
        command: sound.command,
        canCheck: true,
      };
    }
    case "failed":
      return { title: "No sound: it did not start on the machine that runs PDO", text: `${sound.reason} ${KEYBOARD}`, canCheck: true };
    case "not_given":
      return { title: "No sound: this room was launched without it", text: `Terminate it, then relaunch it. ${KEYBOARD}`, canCheck: false };
    case "unsupported":
      return { title: "No sound on this machine: Room needs Linux", text: "Work with Claude in the terminal.", canCheck: false };
    default:
      return null;
  }
}

/** Why a live Room takes no call from me now; `null` when it does. */
export function callRefusal(room: Room): string | null {
  const problem = room.sound && soundProblem(room.sound);
  if (problem) return `${problem.title}.`;
  if (room.first_question) return "Claude asks a question first. Answer it in its terminal, then call.";
  return room.sound?.state !== "ready" || room.state === "starting" ? "The room is starting." : null;
}
