import type { Project, Room } from "./api";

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
