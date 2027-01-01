// The board as far as its nodes go: what Board.tsx gives them (NodesContext),
// through a fake API, without Excalidraw.
import { useEffect, useMemo, useState, type ReactNode } from "react";
import type { CanvasNode, HarnessCatalog, Project, RightName } from "../api";
import { NodesContext } from "../NodeCard";
import { defaultFolderOf, formToSend } from "../nodes";
import { placeFormOf } from "../place";
import { useBranches, useRuns } from "../useNodeReads";
import type { FakeApi } from "./fakeApi";

export const catalog: HarnessCatalog = {
  harnesses: [
    { name: "claude", installed: true, models: ["opus", "sonnet"], efforts: ["low", "medium", "high"], hasEffort: true },
    { name: "copilot", installed: true, models: [], efforts: [], hasEffort: false },
  ],
  defaultHarness: "claude",
  defaultModels: { claude: "sonnet" },
};

/** The sentences of the refusals, as an extension of rights says them. */
export const REFUSALS: Partial<Record<RightName, string>> = {
  write: "You can't edit canvases in Project P. Ask a Maintainer of P.",
  choose_folder: "You can't choose a node's folder in Project P. Ask a Maintainer of P.",
};

/** A node not started, as the daemon answers it. */
export const aNode = (extra: Partial<CanvasNode> = {}): CanvasNode => ({
  id: "n1",
  canvas_id: "c1",
  kind: "agent",
  name: "Infra",
  folder: null,
  repository: null,
  branch: null,
  no_repository: false,
  place: { kind: "folder", path: null },
  config: { harness: null, model: null, effort: null, prompt: null },
  state: "not_started",
  session: null,
  link: `pdo-canvas-node:${extra.id ?? "n1"}`,
  created_at: "",
  created_by: "",
  updated_at: "",
  ...extra,
});

/** A session running, as the daemon answers it. */
export const aSession = (extra: Partial<NonNullable<CanvasNode["session"]>> = {}): NonNullable<CanvasNode["session"]> => ({
  id: "pdo-run-1-__session__-iter-1",
  run_id: "run-1",
  cwd: null,
  started_by: null,
  end_reason: null,
  wait_message: null,
  waiting: null,
  set_aside: null,
  outdated: false,
  stopped_by_update: false,
  terminal_zoom: 100,
  started_at: "2026-10-29T10:00:00.000Z",
  updated_at: "2026-10-29T10:00:00.000Z",
  ...extra,
});

export interface NodeBoardProps {
  api: FakeApi;
  /** The Projet of the Canvas. */
  project?: Project | null;
  canWrite?: boolean;
  canChooseFolder?: boolean;
  /** The nodes this browser just posed. */
  posed?: string[];
  details?: string | null;
  showDetails?: (id: string | null) => void;
  /** Hands what says a node changed, as the live connection does. */
  expose?: (set: (node: CanvasNode) => void) => void;
  /** What the board draws over its nodes, given the one in full screen. */
  over?: (full: string | null, leave: () => void) => ReactNode;
  children?: ReactNode;
}

export default function NodeBoard({
  api,
  project = null,
  canWrite = true,
  canChooseFolder = true,
  posed = [],
  details,
  showDetails,
  expose,
  over,
  children,
}: NodeBoardProps) {
  const [nodes, setNodes] = useState<ReadonlyMap<string, CanvasNode>>(() => new Map(api.nodeStore));
  const [full, setFull] = useState<string | null>(null);
  const runs = useRuns(api, nodes);
  const branches = useBranches(api, project, nodes);
  const folders = api.foldersRefused === null;
  const defaultFolder = defaultFolderOf(project);
  const keep = useMemo(
    () => (node: CanvasNode) => {
      setNodes((held) => new Map(held).set(node.id, node));
      return node;
    },
    [],
  );
  useEffect(() => expose?.(keep), [expose, keep]);
  return (
    <NodesContext.Provider
      value={{
        nodes,
        catalog,
        project,
        folders,
        defaultFolder,
        branches,
        runs,
        readScreen: (runId) => api.lastScreen(runId),
        canWrite,
        canChooseFolder,
        refusals: REFUSALS,
        justPosed: new Set(posed),
        fullScreen: full,
        toggleFullScreen: (id) => setFull((current) => (current === id ? null : id)),
        details,
        showDetails,
        start: async (id, values) =>
          keep(await api.startNode(id, formToSend(values, placeFormOf(nodes.get(id)!, project, folders, defaultFolder).kind))),
        rename: async (id, name) => keep(await api.changeNode(id, { name })),
        terminate: async (id) => keep(await api.terminateNode(id)),
        relaunch: async (id) => keep(await api.relaunchNode(id)),
        resume: async (id, answer) => keep(await api.resumeNode(id, answer)),
      }}
    >
      {children}
      {over?.(full, () => setFull(null))}
    </NodesContext.Provider>
  );
}
