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

/** What Claude does in a call, as its line in the list says it. On pause, it
 *  still asks for an approval, or leaves. */
export function claudeInCall({ claude, paused_by }: Call): { label: string; tone: "awaiting" | "failed" | null } {
  if (claude === "ended") return { label: CLAUDE_IN_CALL.ended, tone: "failed" };
  if (claude === "waiting") return { label: CLAUDE_IN_CALL.waiting, tone: "awaiting" };
  if (paused_by) return { label: `Paused by ${firstName(paused_by)}`, tone: "awaiting" };
  return { label: CLAUDE_IN_CALL[claude], tone: null };
}

/** Claude is in its call, and nobody else. */
export const isLeftOpen = (call: Call | null) => call?.participants.length === 0;

/** « Bob » for Bob Leroy; whoever is no person of the instance has no first name. */
export const firstName = ({ actor, name }: Person) => (actor.kind === "identified" ? name.split(" ")[0] : name);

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

/** The address of a Room: its page's, opened on it. */
export const deepLink = (id: string) => `${window.location.origin}/#/ext/room/topbar/end/${encodeURIComponent(id)}`;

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
