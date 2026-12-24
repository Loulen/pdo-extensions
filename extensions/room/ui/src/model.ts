import type { Project, Room, Sound } from "./api";

export const isLive = (room: Room) => room.state !== "ended";

/** What Claude does, as its title line and the strip of its pane say it. */
export function claudeState(room: Room): { tone: "running" | "awaiting"; label: string } {
  if (room.first_question || room.state === "awaiting_user") return { tone: "awaiting", label: "Waiting for you" };
  return { tone: "running", label: room.state === "starting" ? "Starting" : "Running" };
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

/** Why I may not call in a live Room. */
export function callRefusal(room: Room): string {
  const problem = room.sound && soundProblem(room.sound);
  return problem ? `${problem.title}.` : "Calls from the browser are not available yet.";
}
