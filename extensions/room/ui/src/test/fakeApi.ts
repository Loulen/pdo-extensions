// Room's API in memory, with the rules of the daemon the page relies on: names
// are unique, only a terminated Room is deleted.
import { ApiError, type Api, type Harness, type Project, type Room, type Sound } from "../api";
import { FakeSocket } from "./fakeSocket";

export const BLOCK = "harnesses:\n  claude-voice:\n    binary: claude\n";

export class FakeApi implements Api {
  store: Room[] = [];
  projectList: Project[] = [
    { id: "p1", name: "pdo-extensions" },
    { id: "p2", name: "acogni-driver" },
  ];
  harnessNow: Harness = { state: "declared", path: "~/.pdo/harnesses/descriptors.yaml", block: BLOCK, refusal: null };
  /** What « Add it » answers. */
  added: Harness["state"] = "declared";
  openRefusals: Record<string, string> = {};
  /** The next gesture fails with it. */
  failure: Error | null = null;
  socket = new FakeSocket("/ext/room/v1/events");
  /** The Rooms that ended before Claude had a conversation to go on with. */
  speechless = new Set<string>();
  reads = 0;
  calls: string[] = [];

  add(name: string, extra: Partial<Room> = {}): Room {
    const project = this.projectList.find((p) => p.id === (extra.project_id ?? "p1"));
    const room: Room = {
      id: `pdo-hosted-${this.store.length + 1}`,
      name,
      project_id: project?.id ?? null,
      project_name: project?.name ?? null,
      state: "running",
      first_question: false,
      waiting: false,
      voice_requests: "on",
      mine: true,
      launched_by: { actor: { kind: "identified", namespace: "iam", id: "alice" }, name: "Alice Martin", avatar_url: null },
      sound: extra.state === "ended" ? null : { state: "ready" },
      screen: null,
      call: null,
      refusals: { call: null, terminate: null, relaunch: null, delete: null },
      ...extra,
    };
    this.store = [room, ...this.store];
    return room;
  }

  change(id: string, change: Partial<Room>): Room {
    this.store = this.store.map((r) => (r.id === id ? { ...r, ...change } : r));
    return this.store.find((r) => r.id === id)!;
  }

  /** What « Check again » finds. */
  soundFound: Sound = { state: "ready" };

  private gesture(call: string) {
    this.calls.push(call);
    const failure = this.failure;
    this.failure = null;
    if (failure) throw failure;
  }

  rooms = async () => {
    this.reads++;
    return this.store;
  };
  open = async (name: string, projectId: string) => {
    this.gesture(`open ${name} ${projectId}`);
    if (this.store.some((r) => r.name === name)) throw new ApiError("A room already has this name.", "name_taken");
    return this.add(name, { project_id: projectId, first_question: true });
  };
  terminate = async (id: string) => {
    this.gesture(`terminate ${id}`);
    return this.change(id, { state: "ended", sound: null });
  };
  relaunch = async (id: string) => {
    this.gesture(`relaunch ${id}`);
    const room = this.store.find((r) => r.id === id);
    if (!room || !this.speechless.has(id)) return this.change(id, { state: "running", sound: { state: "ready" } });
    this.store = this.store.filter((r) => r.id !== id);
    return this.add(room.name, { id: `${id}-anew`, project_id: room.project_id, first_question: true });
  };
  remove = async (id: string) => {
    this.gesture(`remove ${id}`);
    this.store = this.store.filter((r) => r.id !== id);
  };
  checkSound = async (id: string) => {
    this.gesture(`check sound ${id}`);
    return this.change(id, { sound: this.soundFound });
  };
  openRefusal = async (projectId: string) => this.openRefusals[projectId] ?? null;
  harness = async () => this.harnessNow;
  addHarness = async () => {
    this.gesture("add harness");
    const answer = { ...this.harnessNow, state: this.added };
    if (this.added === "declared") this.harnessNow = answer;
    return answer;
  };
  projects = async () => this.projectList;
  events = () => this.socket;
}
