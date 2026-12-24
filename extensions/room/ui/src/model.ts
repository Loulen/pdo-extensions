import type { Call, Project, Room, Sound } from "./api";

export const isLive = (room: Room) => room.state !== "ended";

/** What Claude does, as its title line and the strip of its pane say it. */
export function claudeState(room: Room): { tone: "running" | "awaiting"; label: string } {
  if (room.first_question || room.waiting || room.state === "awaiting_user") return { tone: "awaiting", label: "Waiting for you" };
  return { tone: "running", label: room.state === "starting" ? "Starting" : "Running" };
}

/** What Claude does in a call, as its line in the list says it. */
export const CLAUDE_IN_CALL: Record<Call["claude"], string> = {
  joining: "Joining…",
  listening: "Listening",
  speaking: "Speaking",
  waiting: "Waiting for you",
  ended: "Call ended",
};

/** The colour of what is not business as usual. */
export const CLAUDE_TONE: Partial<Record<Call["claude"], string>> = { waiting: "text-st-await", ended: "text-st-failed" };

/** How somebody is named where there is little room; their avatar has the whole name. */
export const firstName = (name: string) => name.trim().split(/\s+/)[0];

/** Where the voices of a call go, and with whose rights Claude does what is asked. */
export const accountUsed = ({ mine }: Pick<Room, "mine">) => ({
  label: `Voices go to Anthropic through ${mine ? "your Claude account" : "the Claude account of the person who launched this room"}.`,
  description: `What anyone asks in the call runs with ${mine ? "your" : "their"} rights.`,
});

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
  if (room.sound?.state !== "ready" || room.state === "starting") return "The room is starting.";
  const there = room.call?.participants[0];
  return there ? `${there.name} is in the call. For now, one person at a time.` : null;
}
