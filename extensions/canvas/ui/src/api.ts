// The client of the HTTP API of canvas (`/ext/canvas/v1`,
// extensions/canvas/src/adapters/http.rs, docs/api-v1.md), its WebSockets
// (extensions/canvas/src/adapters/live.rs), and the reads of the core's API it
// needs (`/projects`, `/settings`, the branches of a repository, where the Run of a
// node stands and the last screen of its session).
import { openProbedSocket, type ProbedSocket } from "@pdo/extension-ui";

/** The sentence a refusal shows when the extension of rights gave none: the core's. */
export const GENERIC_REFUSAL = "You don't have the rights to do this.";

/** The rights of a Canvas, by name. */
export type RightName = "write" | "trash" | "restore" | "purge" | "choose_folder";

export interface Rights {
  write: boolean;
  trash: boolean;
  restore: boolean;
  purge: boolean;
  /** Start a node out of the default folder (`canvas/machine` × `choose_folder`). */
  choose_folder: boolean;
  /**
   * For each right refused, the sentence a person reads (what they cannot do
   * and whom to ask): the tooltip of the gesture greyed.
   */
  refusals?: Partial<Record<RightName, string>>;
}

/** Why the caller may not use `right` on `canvas`, as a person reads it; `undefined` when it may. */
export function refusalOf(canvas: Pick<Canvas, "rights">, right: RightName): string | undefined {
  if (canvas.rights[right]) return undefined;
  return canvas.rights.refusals?.[right] ?? GENERIC_REFUSAL;
}

/** How many nodes of a Canvas hold a session, and how many of them wait for someone. */
export interface NodeCounts {
  active: number;
  awaiting: number;
}

/** What a node is: an agent, and nothing else. */
export type NodeKind = "agent";
export type NodeState = "not_started" | "starting" | "running" | "awaiting_user" | "ended";

/** How an Agent is launched: `null`, the instance's default. */
export interface NodeConfig {
  harness: string | null;
  model: string | null;
  effort: string | null;
  prompt: string | null;
}

/** The copy of a repository of the Projet a node works in, where no folder is. */
export interface CopyChoice {
  /** `null`: the primary one. */
  repository: string | null;
  /** The branch its own is cut from; `null`: the default one. */
  branch: string | null;
  /** In an empty folder rather than in a copy. */
  no_repository: boolean;
}

/** Where a node works, or would at its next start. */
export type Place =
  /** A folder of the daemon's machine, used as it is; `null`: the default one. */
  | { kind: "folder"; path: string | null }
  /** Its own copy of a repository (`null`: the primary one), on a branch cut from `branch` (`null`: the default one). */
  | { kind: "copy"; repository: string | null; branch: string | null }
  /** An empty folder of its own. */
  | { kind: "empty" };

/** A session that gave its place back while it waited for someone. */
export interface SetAside {
  since: string;
  /** `waiting`: its resume was asked, no Runner has a place. */
  phase: "set_aside" | "waiting" | "resuming";
  runner_name?: string;
  /** The Runner it resumes on, while `resuming`. */
  resuming_on?: string;
  /** Whether an answer is kept for its agent. */
  answered?: boolean;
  /** Why its last resume was refused. */
  refusal?: string;
}

/** A Node de canvas (`/ext/canvas/v1/nodes/{id}`): its session is the core's. */
export interface CanvasNode extends CopyChoice {
  id: string;
  canvas_id: string;
  kind: NodeKind;
  name: string;
  /** The folder chosen out of the default; `null`: the default one, or none may be chosen. */
  folder: string | null;
  place: Place;
  config: NodeConfig;
  state: NodeState;
  session: {
    /** What its terminal is opened by. */
    id: string;
    /** The Run that executes it; `null` for one of before the nodes were Runs. */
    run_id: string | null;
    /** The folder of the daemon's machine it works in; `null` anywhere else. */
    cwd: string | null;
    started_by: unknown;
    end_reason: "terminated" | "exited" | null;
    wait_message: string | null;
    /** Why it has no place yet: to start, or to resume once set aside. */
    waiting: { reason: string; remedy?: string } | null;
    set_aside: SetAside | null;
    /** It ended, and its relaunch opens a new conversation where the host now puts it. */
    outdated: boolean;
    /** It ended because of the update that made the nodes Runs. */
    stopped_by_update: boolean;
    terminal_zoom: number;
    /** When it was opened: how long it has been running. */
    started_at: string;
    updated_at: string;
  } | null;
  /** The link of its Element: `pdo-canvas-node:<id>`. */
  link: string;
  created_at: string;
  created_by: string;
  updated_at: string;
}

/** An Agent node a selection may go to (`GET /v1/send-targets`): a running one of a readable Canvas. */
export type SendTarget = CanvasNode & { canvas_name: string };

/** What a send did: the image kept, how to read it waiting in the node's prompt. */
export interface Sent {
  file: string;
  /** Its path, for a node that works on the daemon's machine; `null`: read by a command. */
  path: string | null;
  node: CanvasNode;
}

/** What a node's form sends: each field given replaces the stored one. */
export interface NodeForm extends Partial<CopyChoice> {
  name?: string;
  /** `null`: the default folder. */
  folder?: string | null;
  harness?: string | null;
  model?: string | null;
  effort?: string | null;
  prompt?: string | null;
}

/** A harness of the instance, as the core's settings describe it (`GET /settings`). */
export interface Harness {
  name: string;
  installed: boolean;
  models: string[];
  efforts: string[];
  hasEffort: boolean;
}

/** The harnesses of the instance, and its defaults. */
export interface HarnessCatalog {
  harnesses: Harness[];
  /** The instance's default harness; `null` when unknown. */
  defaultHarness: string | null;
  /** The default model of each harness. */
  defaultModels: Record<string, string>;
}

export interface Canvas {
  id: string;
  name: string;
  project_id: string | null;
  project_name: string | null;
  background: string | null;
  scene_version: number;
  created_at: string;
  created_by: string;
  updated_at: string;
  trashed_at: string | null;
  trashed_by: string | null;
  link: string;
  rights: Rights;
  /**
   * Why no node works in a folder of the daemon's machine; `null`: one may.
   * It then works in its own copy of a repository, or in an empty folder.
   */
  machine_folder_refused: string | null;
  nodes: NodeCounts;
}

export interface FileMeta {
  id: string;
  mime_type: string;
  created: number;
}

/** An Excalidraw Element as the daemon stores it: its JSON, kept whole. */
export type StoredElement = Record<string, unknown> & { id: string; version: number; versionNonce: number };

export interface Scene {
  canvas_id: string;
  scene_version: number;
  background: string | null;
  elements: StoredElement[];
  files: FileMeta[];
  /** The version of the scene its image shows; `null` without one. */
  render_version: number | null;
}

/** What the daemon did with an image: kept, or not (it holds a later one). */
export interface RenderOutcome {
  kept: boolean;
  scene_version: number;
}

/** What a save answers: the stored copies that beat Elements it sent. */
export interface Saved {
  applied: number;
  scene_version: number;
  stale: StoredElement[];
}

/** A Projet of the core (`GET /projects`), what canvas reads of it. */
export interface Project {
  id: string;
  name: string;
  /** The paths of its repositories. */
  members: string[];
  primary_repo?: string;
  /** The branch its Runs start from, by repository that fixes one. */
  source_branches?: { path: string; branch: string }[];
}

/** The branches of a repository, and the one a copy is cut from when none is named. */
export interface RepoBranches {
  branches: { name: string; kind: "local" | "remote" }[];
  default_source?: {
    /** `origin/main`, or a local branch. */
    name: string;
    /** The local branch of the same name, if there is one. */
    local: string | null;
  } | null;
}

/** Where the Run of a node stands (`GET /runs/{id}`), what canvas reads of it. */
export interface RunStanding {
  status: string;
  /** Its place in the line of a Runner, `1` the next to start. */
  queue_rank?: number;
  /** What its Runner does before its agent starts. */
  preparation?: { runner_name: string; phase: "cloning" | "provisioning"; no_repo?: boolean } | null;
  /** Its place in the line to resume once set aside. */
  set_aside?: { queue_rank?: number } | null;
}

/** An error answer of the API: its slug and its message. */
export class ApiError extends Error {
  readonly slug: string;
  readonly status: number;
  constructor(message: string, slug: string, status: number) {
    super(message);
    this.slug = slug;
    this.status = status;
  }
}

const BASE = "/ext/canvas/v1";

async function call<T>(path: string, init?: RequestInit): Promise<T> {
  const response = await fetch(path, init);
  const text = await response.text();
  let body: unknown = null;
  try {
    body = text ? JSON.parse(text) : null;
  } catch {
    body = null;
  }
  if (!response.ok) {
    // A refusal reads as its sentence, never as its technical reason.
    const error = (body ?? {}) as { error?: string; message?: string; sentence?: string };
    const refused = error.error === "operation_refused" || response.status === 403;
    const shown = refused ? (error.sentence ?? GENERIC_REFUSAL) : (error.message ?? (text || `HTTP ${response.status}`));
    throw new ApiError(shown, error.error ?? "internal", response.status);
  }
  return body as T;
}

function json(method: string, body: unknown): RequestInit {
  return { method, headers: { "Content-Type": "application/json" }, body: JSON.stringify(body) };
}

/** What the page calls: an interface, so that a test gives a fake one. */
export interface Api {
  canvases(): Promise<Canvas[]>;
  trash(): Promise<Canvas[]>;
  canvas(id: string): Promise<Canvas>;
  create(name: string, projectId: string | null): Promise<Canvas>;
  rename(id: string, name: string): Promise<Canvas>;
  attach(id: string, projectId: string | null): Promise<Canvas>;
  moveToTrash(id: string): Promise<Canvas>;
  restore(id: string): Promise<Canvas>;
  purge(id: string): Promise<void>;
  /** Why the caller may not create a Canvas in `projectId` (`null`: none), as a person reads it; `null` when it may. */
  createRefusal(projectId: string | null): Promise<string | null>;
  /** The scene, its deleted Elements included (the reconciliation needs them). */
  scene(id: string): Promise<Scene>;
  /**
   * `keepalive`: sent even if the page is leaving (a small body only).
   * `session`: the live session of this browser, which the relay skips.
   */
  saveScene(
    id: string,
    elements: unknown[],
    background: string | null,
    keepalive?: boolean,
    session?: string | null,
  ): Promise<Saved>;
  putFile(id: string, fileId: string, mimeType: string, bytes: Uint8Array<ArrayBuffer>): Promise<void>;
  /** The image of the version `sceneVersion` of the scene, its top left corner at (`x`, `y`). */
  putRender(id: string, sceneVersion: number, x: number, y: number, svg: string): Promise<RenderOutcome>;

  file(id: string, fileId: string): Promise<Blob>;
  projects(): Promise<Project[]>;
  /** The nodes of a Canvas. */
  nodes(canvasId: string): Promise<CanvasNode[]>;
  /** Poses a node, not started. */
  createNode(canvasId: string, form: NodeForm): Promise<CanvasNode>;
  changeNode(id: string, form: NodeForm): Promise<CanvasNode>;
  /** Starts a node, its form applied first. */
  startNode(id: string, form: NodeForm): Promise<CanvasNode>;
  terminateNode(id: string): Promise<CanvasNode>;
  relaunchNode(id: string): Promise<CanvasNode>;
  /** Resumes a node set aside, its agent told `answer` when there is one. */
  resumeNode(id: string, answer: string | null): Promise<CanvasNode>;
  /** Poses on `canvasId` a copy of the node `id`: not started, of the same configuration. */
  copyNode(id: string, canvasId: string): Promise<CanvasNode>;
  /** The running Agent nodes of every Canvas the caller may read. */
  sendTargets(): Promise<SendTarget[]>;
  /** Sends an image to an Agent node: how to read it waits in the node's prompt, not submitted. */
  sendToNode(id: string, image: Blob, name: string): Promise<Sent>;
  /** The harnesses of the instance (the core's settings); none when unreadable. */
  harnesses(): Promise<HarnessCatalog>;
  /** The branches of `repository`, whose default one is `fixed` when the Projet fixes it; `null` when unreadable. */
  branches(repository: string, fixed?: string): Promise<RepoBranches | null>;
  /** Where a node's Run stands; `null` when unreadable. */
  run(runId: string): Promise<RunStanding | null>;
  /** The last screen of a node's session, its terminal gone; `null` when unreadable. */
  lastScreen(runId: string): Promise<string | null>;
  /** The live connection of an open Canvas. */
  live(id: string): ProbedSocket;
  /** The changes of the Canvases the caller may read. */
  events(): ProbedSocket;
}

const canvasPath = (id: string) => `${BASE}/canvases/${encodeURIComponent(id)}`;
const nodePath = (id: string) => `${BASE}/nodes/${encodeURIComponent(id)}`;

const runPath = (id: string) => `/runs/${encodeURIComponent(id)}`;

/** The one node of the Run of a session, as the core names it. */
const SESSION_NODE = "__session__";

/** A read of the core it guards, or that a later core may refuse: `fallback` then. */
async function readOr<T>(read: () => Promise<T>, fallback: T): Promise<T> {
  try {
    return await read();
  } catch {
    return fallback;
  }
}

/** What canvas reads of the core's settings (`GET /settings`). */
interface CoreSettings {
  default_harness?: { effective?: string | null };
  default_harness_model?: { effective?: Record<string, string> };
  harness_descriptors?: {
    names?: string[];
    harnesses?: { name: string; installed?: boolean; models?: string[]; efforts?: string[]; has_effort?: boolean }[];
  };
}

/** The harnesses the core's settings describe. */
export function harnessCatalog(settings: CoreSettings): HarnessCatalog {
  const descriptors = settings.harness_descriptors;
  const listed = descriptors?.harnesses ?? (descriptors?.names ?? []).map((name) => ({ name }));
  return {
    harnesses: listed.map((h) => {
      const item = h as { name: string; installed?: boolean; models?: string[]; efforts?: string[]; has_effort?: boolean };
      return {
        name: item.name,
        installed: item.installed ?? true,
        models: item.models ?? [],
        efforts: item.efforts ?? [],
        hasEffort: item.has_effort ?? (item.efforts ?? []).length > 0,
      };
    }),
    defaultHarness: settings.default_harness?.effective ?? null,
    defaultModels: settings.default_harness_model?.effective ?? {},
  };
}

export const httpApi: Api = {
  canvases: () => call(`${BASE}/canvases`),
  trash: () => call(`${BASE}/trash`),
  canvas: (id) => call(canvasPath(id)),
  create: (name, projectId) => call(`${BASE}/canvases`, json("POST", { name, project_id: projectId })),
  rename: (id, name) => call(canvasPath(id), json("PATCH", { name })),
  attach: (id, projectId) => call(`${canvasPath(id)}/project`, json("PUT", { project_id: projectId })),
  moveToTrash: (id) => call(`${canvasPath(id)}/trash`, { method: "POST" }),
  restore: (id) => call(`${canvasPath(id)}/restore`, { method: "POST" }),
  purge: (id) => call(canvasPath(id), { method: "DELETE" }),
  createRefusal: async (projectId) => {
    const query = projectId ? `?project=${encodeURIComponent(projectId)}` : "";
    const rights = await call<{ create: boolean; refusals?: { create?: string } }>(`${BASE}/rights${query}`);
    return rights.create ? null : (rights.refusals?.create ?? GENERIC_REFUSAL);
  },
  scene: (id) => call(`${canvasPath(id)}/scene?deleted=true`),
  saveScene: (id, elements, background, keepalive, session) => {
    const init = json("POST", { elements, background });
    const headers: Record<string, string> = { "Content-Type": "application/json" };
    if (session) headers["X-Canvas-Session"] = session;
    // A keepalive request carries 64 KB at most.
    return call(`${canvasPath(id)}/scene`, {
      ...init,
      headers,
      keepalive: !!keepalive && String(init.body).length < 60_000,
    });
  },
  putFile: async (id, fileId, mimeType, bytes) => {
    await call(`${canvasPath(id)}/files/${encodeURIComponent(fileId)}`, {
      method: "PUT",
      headers: { "Content-Type": mimeType },
      body: new Blob([bytes], { type: mimeType }),
    });
  },
  putRender: (id, sceneVersion, x, y, svg) =>
    call(`${canvasPath(id)}/render`, json("PUT", { scene_version: sceneVersion, x, y, svg })),
  file: async (id, fileId) => {
    const response = await fetch(`${canvasPath(id)}/files/${encodeURIComponent(fileId)}`);
    if (!response.ok) throw new ApiError(`file ${fileId}: HTTP ${response.status}`, "not_found", response.status);
    return response.blob();
  },
  nodes: (canvasId) => call(`${canvasPath(canvasId)}/nodes`),
  createNode: (canvasId, form) => call(`${canvasPath(canvasId)}/nodes`, json("POST", form)),
  changeNode: (id, form) => call(nodePath(id), json("PATCH", form)),
  startNode: (id, form) => call(`${nodePath(id)}/start`, json("POST", form)),
  terminateNode: (id) => call(`${nodePath(id)}/terminate`, { method: "POST" }),
  relaunchNode: (id) => call(`${nodePath(id)}/relaunch`, { method: "POST" }),
  resumeNode: (id, answer) => call(`${nodePath(id)}/resume`, json("POST", { answer })),
  copyNode: (id, canvasId) => call(`${nodePath(id)}/copy`, json("POST", { canvas_id: canvasId })),
  sendTargets: () => call(`${BASE}/send-targets`),
  sendToNode: (id, image, name) =>
    call(`${nodePath(id)}/send?name=${encodeURIComponent(name)}`, {
      method: "POST",
      headers: { "Content-Type": image.type || "image/png" },
      body: image,
    }),
  // The core's settings: a read the core guards, an error reads as none.
  harnesses: () =>
    readOr(async () => harnessCatalog(await call<CoreSettings>("/settings")), {
      harnesses: [],
      defaultHarness: null,
      defaultModels: {},
    }),
  branches: (repository, fixed) => {
    const query = new URLSearchParams({ path: repository, ...(fixed ? { fixed } : {}) });
    return readOr<RepoBranches | null>(() => call(`/repos/branches?${query}`), null);
  },
  run: (runId) => readOr<RunStanding | null>(() => call(runPath(runId)), null),
  lastScreen: (runId) =>
    readOr(async () => {
      const pane = await call<{ content: string; source: string }>(`${runPath(runId)}/nodes/${SESSION_NODE}/pane?iter=1`);
      return pane.source === "unavailable" ? null : pane.content;
    }, null),
  live: (id) => openProbedSocket(`${canvasPath(id)}/live`),
  events: () => openProbedSocket(`${BASE}/events`),
  // The core's Projets: a read the core guards, an error reads as none.
  projects: () => readOr<Project[]>(() => call("/projects"), []),
};
