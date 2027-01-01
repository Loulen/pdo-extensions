// A fake client of the API of canvas, in memory, with the daemon's rules that
// the page relies on: the lists, the Trash, a Canvas in at most one Projet, the
// nodes posed, started (`waits`: in the line of a Runner), set aside and
// resumed, ended, relaunched and copied, ended with their Canvas moved to the
// Trash, the images sent to a running Agent (`refuseSend`: the core refuses to
// type); and what the core says of a Run, of a repository and of a screen.
import type { Api, Canvas, CanvasNode, HarnessCatalog, NodeForm, Place, Project, RepoBranches, Rights, RunStanding, Scene, SendTarget } from "../api";
import { ApiError } from "../api";
import { FakeSocket } from "./fakeSocket";

const ALL: Rights = { write: true, trash: true, restore: true, purge: true, choose_folder: true };

export class FakeApi implements Api {
  store: Canvas[] = [];
  coreProjects: Project[] = [];
  /** The rights every Canvas gets, unless a test says otherwise. */
  rights: Rights = ALL;
  calls: string[] = [];
  /** The sockets of the page's list (`events`), in order. */
  eventSockets: FakeSocket[] = [];
  /** The live sockets of the open Canvases, in order. */
  liveSockets: FakeSocket[] = [];
  /** The nodes, by id. */
  nodeStore = new Map<string, CanvasNode>();
  /** Why Start, Relaunch and Resume are refused; `null`: they are not. */
  refuseStart: string | null = null;
  /** No Runner has a place: what starts waits for one. */
  waits = false;
  /** Why the host lets no folder be chosen; `null`: one may. */
  foldersRefused: string | null = null;
  /** Where the Runs stand, by id (absent: unreadable). */
  runStore = new Map<string, RunStanding>();
  /** The branches of each repository (absent: unreadable). */
  branchStore = new Map<string, RepoBranches>();
  /** The last screen of each Run (absent: unreadable). */
  screens = new Map<string, string>();
  catalog: HarnessCatalog = { harnesses: [], defaultHarness: null, defaultModels: {} };
  /** The images sent, in order: to which node, named how. */
  sent: { node: string; name: string; image: Blob }[] = [];
  /** Why the core refuses to type in a session; `null`: it types. */
  refuseSend: string | null = null;
  /** Why a creation is refused, by Projet (`""`: outside any); absent: allowed. */
  createRefusals: Record<string, string> = {};
  private next = 1;

  constructor(projects: Project[] = []) {
    this.coreProjects = projects;
  }

  /** A Canvas already there. */
  add(name: string, projectId: string | null = null, extra: Partial<Canvas> = {}): Canvas {
    const id = `c${this.next++}`;
    const canvas: Canvas = {
      id,
      name,
      project_id: projectId,
      project_name: this.coreProjects.find((p) => p.id === projectId)?.name ?? null,
      background: null,
      scene_version: 0,
      created_at: "2026-10-28T10:00:00.000Z",
      created_by: "local-operator",
      updated_at: "2026-10-28T10:00:00.000Z",
      trashed_at: null,
      trashed_by: null,
      link: `#/ext/canvas/topbar/end/${id}`,
      rights: this.rights,
      machine_folder_refused: this.foldersRefused,
      nodes: { active: 0, awaiting: 0 },
      ...extra,
    };
    this.store.push(canvas);
    return canvas;
  }

  private find(id: string): Canvas {
    const canvas = this.store.find((c) => c.id === id);
    if (!canvas) throw new ApiError(`no canvas \`${id}\``, "not_found", 404);
    return canvas;
  }

  private change(id: string, change: Partial<Canvas>): Canvas {
    const canvas = { ...this.find(id), ...change };
    this.store = this.store.map((c) => (c.id === id ? canvas : c));
    return canvas;
  }

  async canvases() {
    return this.store.filter((c) => !c.trashed_at);
  }
  async trash() {
    return this.store.filter((c) => c.trashed_at);
  }
  async canvas(id: string) {
    return this.find(id);
  }
  async create(name: string, projectId: string | null) {
    this.calls.push(`create ${name} ${projectId}`);
    return this.add(name, projectId);
  }
  async rename(id: string, name: string) {
    this.calls.push(`rename ${id} ${name}`);
    return this.change(id, { name });
  }
  async attach(id: string, projectId: string | null) {
    this.calls.push(`attach ${id} ${projectId}`);
    return this.change(id, {
      project_id: projectId,
      project_name: this.coreProjects.find((p) => p.id === projectId)?.name ?? null,
    });
  }
  async moveToTrash(id: string) {
    this.calls.push(`trash ${id}`);
    // Its active nodes end with it.
    for (const node of this.nodeStore.values()) {
      if (node.canvas_id === id && ["starting", "running", "awaiting_user"].includes(node.state)) {
        this.nodeStore.set(node.id, { ...node, state: "ended" });
      }
    }
    return this.change(id, { trashed_at: new Date().toISOString(), trashed_by: "local-operator" });
  }
  async restore(id: string) {
    this.calls.push(`restore ${id}`);
    return this.change(id, { trashed_at: null, trashed_by: null });
  }
  async purge(id: string) {
    this.calls.push(`purge ${id}`);
    this.store = this.store.filter((c) => c.id !== id);
  }
  async createRefusal(projectId: string | null) {
    return this.createRefusals[projectId ?? ""] ?? null;
  }
  async scene(id: string): Promise<Scene> {
    return { canvas_id: id, scene_version: 0, background: null, elements: [], files: [], render_version: null };
  }
  async saveScene() {
    return { applied: 0, scene_version: 0, stale: [] };
  }
  async putFile() {}
  async putRender(_id: string, sceneVersion: number) {
    return { kept: true, scene_version: sceneVersion };
  }
  async file(): Promise<Blob> {
    return new Blob([]);
  }
  async projects() {
    return this.coreProjects;
  }
  /** A node already there, on `canvasId`. */
  addNode(canvasId: string, extra: Partial<CanvasNode> = {}): CanvasNode {
    const id = `n${this.next++}`;
    const node: CanvasNode = {
      id,
      canvas_id: canvasId,
      kind: "agent",
      name: `Agent ${this.nodeStore.size + 1}`,
      folder: null,
      repository: null,
      branch: null,
      no_repository: false,
      place: this.placeOf(canvasId, { folder: null, repository: null, branch: null, no_repository: false }),
      config: { harness: null, model: null, effort: null, prompt: null },
      state: "not_started",
      session: null,
      link: `pdo-canvas-node:${id}`,
      created_at: "2026-10-29T10:00:00.000Z",
      created_by: "local-operator",
      updated_at: "2026-10-29T10:00:00.000Z",
      ...extra,
    };
    this.nodeStore.set(id, node);
    return node;
  }

  private node(id: string): CanvasNode {
    const node = this.nodeStore.get(id);
    if (!node) throw new ApiError(`no node \`${id}\``, "not_found", 404);
    return node;
  }

  private changeNodeTo(id: string, change: Partial<CanvasNode>): CanvasNode {
    const node = { ...this.node(id), ...change };
    this.nodeStore.set(id, node);
    return node;
  }

  /** Where the daemon puts a node of `canvasId` that chose so. */
  private placeOf(canvasId: string, node: Pick<CanvasNode, "folder" | "repository" | "branch" | "no_repository">): Place {
    const { folder, repository, branch, no_repository } = node;
    const project = this.store.find((c) => c.id === canvasId)?.project_id ?? null;
    if (folder && !this.foldersRefused) return { kind: "folder", path: folder };
    if (no_repository) return { kind: "empty" };
    if (project && (this.foldersRefused || repository || branch)) return { kind: "copy", repository, branch };
    return this.foldersRefused ? { kind: "empty" } : { kind: "folder", path: null };
  }

  private opened(id: string): Partial<CanvasNode> {
    if (this.refuseStart) throw new ApiError(this.refuseStart, "operation_refused", 409);
    return {
      state: this.waits ? "starting" : "running",
      session: {
        id: `pdo-run-${id}-__session__-iter-1`,
        run_id: `run-${id}`,
        cwd: this.foldersRefused ? null : "/code/app",
        started_by: null,
        end_reason: null,
        wait_message: null,
        waiting: this.waits ? { reason: "Every Runner is full." } : null,
        set_aside: null,
        outdated: false,
        stopped_by_update: false,
        terminal_zoom: 100,
        started_at: "2026-10-29T10:00:00.000Z",
        updated_at: "2026-10-29T10:00:00.000Z",
      },
    };
  }

  /** The node `id`, running, waits for someone long enough to be set aside. */
  setAside(id: string, question: string | null, extra: Partial<NonNullable<NonNullable<CanvasNode["session"]>["set_aside"]>> = {}) {
    const session = { ...this.node(id).session!, wait_message: question, set_aside: { since: "2026-10-29T11:00:00.000Z", phase: "set_aside" as const, ...extra } };
    return this.changeNodeTo(id, { state: "awaiting_user", session });
  }

  async nodes(canvasId: string) {
    return [...this.nodeStore.values()].filter((n) => n.canvas_id === canvasId);
  }
  async createNode(canvasId: string, form: NodeForm) {
    this.calls.push(`createNode ${canvasId}`);
    return this.addNode(canvasId, form.name ? { name: form.name } : {});
  }
  private applied(id: string, form: NodeForm): Partial<CanvasNode> {
    const node = this.node(id);
    const { name = node.name, folder = node.folder, repository = node.repository, branch = node.branch } = form;
    const { no_repository = node.no_repository } = form;
    const { harness, model, effort, prompt } = { ...node.config, ...form };
    const where = { folder, repository, branch, no_repository };
    return { name, ...where, place: this.placeOf(node.canvas_id, where), config: { harness, model, effort, prompt } };
  }
  async changeNode(id: string, form: NodeForm) {
    this.calls.push(`changeNode ${id} ${JSON.stringify(form)}`);
    return this.changeNodeTo(id, this.applied(id, form));
  }
  async startNode(id: string, form: NodeForm) {
    this.calls.push(`startNode ${id} ${JSON.stringify(form)}`);
    const opened = this.opened(id);
    return this.changeNodeTo(id, { ...this.applied(id, form), ...opened });
  }
  async terminateNode(id: string) {
    this.calls.push(`terminateNode ${id}`);
    const node = this.node(id);
    return this.changeNodeTo(id, {
      state: "ended",
      session: node.session && { ...node.session, end_reason: "terminated" },
    });
  }
  async relaunchNode(id: string) {
    this.calls.push(`relaunchNode ${id}`);
    return this.changeNodeTo(id, this.opened(id));
  }
  async resumeNode(id: string, answer: string | null) {
    this.calls.push(`resumeNode ${id} ${JSON.stringify(answer)}`);
    return this.changeNodeTo(id, this.opened(id));
  }
  async branches(repository: string, fixed?: string) {
    this.calls.push(["branches", repository, fixed].filter(Boolean).join(" "));
    return this.branchStore.get(repository) ?? null;
  }
  async run(runId: string) {
    return this.runStore.get(runId) ?? null;
  }
  async lastScreen(runId: string) {
    return this.screens.get(runId) ?? null;
  }
  async copyNode(id: string, canvasId: string) {
    this.calls.push(`copyNode ${id} ${canvasId}`);
    const { name, folder, repository, branch, no_repository, config } = this.node(id);
    return this.addNode(canvasId, { name: `${name} (copy)`, folder, repository, branch, no_repository, config });
  }
  async sendTargets(): Promise<SendTarget[]> {
    const live = this.store.filter((c) => !c.trashed_at);
    return [...this.nodeStore.values()]
      .filter((n) => !n.session?.set_aside && (n.state === "running" || n.state === "awaiting_user"))
      .flatMap((n) => {
        const canvas = live.find((c) => c.id === n.canvas_id);
        return canvas ? [{ ...n, canvas_name: canvas.name }] : [];
      });
  }
  async sendToNode(id: string, image: Blob, name: string) {
    this.calls.push(`sendToNode ${id} ${name}`);
    if (this.refuseSend) throw new ApiError(this.refuseSend, "operation_refused", 403);
    this.sent.push({ node: id, name, image });
    return { file: `${name}-${this.sent.length}.png`, path: null, node: this.node(id) };
  }
  async harnesses() {
    return this.catalog;
  }
  live(id: string) {
    const socket = new FakeSocket(`live ${id}`);
    this.liveSockets.push(socket);
    return socket;
  }
  events() {
    const socket = new FakeSocket("events");
    this.eventSockets.push(socket);
    return socket;
  }
}
