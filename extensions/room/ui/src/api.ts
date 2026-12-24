// The client of Room's API (`/ext/room/v1`, src/http.rs), and what the page
// reads of the core's (`/projects`).
import { openProbedSocket, type Actor, type ProbedSocket } from "@pdo/extension-ui";

/** What a refusal says when the extension of rights gave no sentence: the core's. */
const GENERIC_REFUSAL = "You don't have the rights to do this.";

/** Where the virtual microphone and speaker of a live Room stand. */
export type Sound =
  | { state: "starting" | "ready" }
  /** Packages to install on the machine that runs PDO. */
  | { state: "missing"; packages: string[]; command: string }
  /** That machine does not run Linux. */
  | { state: "unsupported" }
  /** Its session was launched without one: a relaunch gives it. */
  | { state: "not_given" }
  | { state: "failed"; reason: string };

/** What Claude shows to everyone in a Room. */
export interface Screen {
  /** Grows with each content. */
  revision: number;
  /** The same from a page to its corrections. */
  document: number;
  title: string;
  /** A page Claude wrote, a screen of PDO, a remote site. */
  kind: "page" | "pdo" | "site";
  /** What the frame, and a new tab, open. */
  href: string;
}

/** Somebody, named as in the rest of PDO. */
export interface Person {
  actor: Actor;
  name: string;
  avatar_url: string | null;
}

/** Somebody in a call. */
export interface Participant extends Person {
  id: string;
  muted: boolean;
  talking: boolean;
}

/** The call of a Room. */
export interface Call {
  /** `waiting`: for an answer in its terminal. `ended`: its call is over, or did not start. */
  claude: "joining" | "listening" | "speaking" | "waiting" | "ended";
  /** Who put Claude on pause, for everyone: it hears nobody. */
  paused_by: Person | null;
  /** Empty: Claude's call was left open, by who closed their tab. */
  participants: Participant[];
}

export interface Room {
  /** Its session's: what its terminal is opened by. */
  id: string;
  name: string;
  project_id: string | null;
  project_name: string | null;
  state: "starting" | "running" | "awaiting_user" | "ended";
  /** Claude Code asks if its folder is trusted, before anything else. */
  first_question: boolean;
  /** Claude waits for an answer in its terminal: an approval. */
  waiting: boolean;
  /** Whether « Voice requests while locked » is on in the Claude Code of the Room. */
  voice_requests: "on" | "off" | "unknown";
  /** I launched it: Claude works with my account and my rights. */
  mine: boolean;
  /** Who did, when PDO knows. */
  launched_by: Person | null;
  /** `null` once it is terminated. */
  sound: Sound | null;
  /** `null`: Claude shows nothing. */
  screen: Screen | null;
  /** `null`: nobody is in a call, Claude neither. */
  call: Call | null;
  /** Why I may not make each gesture; `null` when I may. */
  refusals: Record<"call" | "terminate" | "relaunch" | "delete", string | null>;
}

export interface Harness {
  state: "declared" | "missing" | "by_hand";
  /** The instance's harness file. */
  path: string;
  /** What to copy into it by hand. */
  block: string;
  /** Why I may not add it; `null` when I may. */
  refusal: string | null;
}

export interface Project {
  id: string;
  name: string;
}

export class ApiError extends Error {
  readonly slug: string;
  constructor(message: string, slug: string) {
    super(message);
    this.slug = slug;
  }
}

/** What the page calls: an interface, so that a test gives a fake one. */
export interface Api {
  rooms(): Promise<Room[]>;
  open(name: string, projectId: string): Promise<Room>;
  terminate(id: string): Promise<Room>;
  /** Another Room, of the same name, when it had no conversation to go on with. */
  relaunch(id: string): Promise<Room>;
  remove(id: string): Promise<void>;
  /** Looks at its sound again, and sets up what can be. */
  checkSound(id: string): Promise<Room>;
  /** Why I may not open a Room in a Project; `null` when I may. */
  openRefusal(projectId: string): Promise<string | null>;
  harness(): Promise<Harness>;
  addHarness(): Promise<Harness>;
  /** The Projects I may read. */
  projects(): Promise<Project[]>;
  /** Tells when something is to be read again, and how each call changes. */
  events(): ProbedSocket;
}

const BASE = "/ext/room/v1";
const roomPath = (id: string) => `${BASE}/rooms/${encodeURIComponent(id)}`;

async function call<T>(path: string, method = "GET", body?: unknown): Promise<T> {
  const response = await fetch(path, {
    method,
    ...(body !== undefined && { headers: { "Content-Type": "application/json" }, body: JSON.stringify(body) }),
  });
  const text = await response.text();
  if (response.ok) return (text ? JSON.parse(text) : undefined) as T;
  let error: { error?: string; message?: string; sentence?: string } = {};
  try {
    error = JSON.parse(text) ?? {};
  } catch {
    // Not from Room: a proxy, a daemon that stops.
  }
  // A refusal reads as its sentence, never as its technical reason.
  const shown = response.status === 403 ? (error.sentence ?? GENERIC_REFUSAL) : error.message;
  throw new ApiError(shown || `PDO answered with the error ${response.status}.`, error.error ?? "internal");
}

/** The socket that takes part in the call of a Room, with the key Room gives to
 *  PDO's own pages. Fails with the reason when I may not, which a browser does
 *  not say of a socket. */
export async function callSocketPath(id: string): Promise<string> {
  const path = `${roomPath(id)}/call`;
  const { key } = await call<{ key: string }>(path);
  return `${path}?key=${encodeURIComponent(key)}`;
}

export const httpApi: Api = {
  rooms: () => call(`${BASE}/rooms`),
  open: (name, projectId) => call(`${BASE}/rooms`, "POST", { name, project_id: projectId }),
  terminate: (id) => call(`${roomPath(id)}/terminate`, "POST"),
  relaunch: (id) => call(`${roomPath(id)}/relaunch`, "POST"),
  remove: (id) => call(roomPath(id), "DELETE"),
  checkSound: (id) => call(`${roomPath(id)}/sound`, "POST"),
  openRefusal: async (projectId) =>
    (await call<{ open: string | null }>(`${BASE}/rights?project=${encodeURIComponent(projectId)}`)).open,
  harness: () => call(`${BASE}/harness`),
  addHarness: () => call(`${BASE}/harness`, "POST"),
  projects: () => call("/projects"),
  events: () => openProbedSocket(`${BASE}/events`),
};
