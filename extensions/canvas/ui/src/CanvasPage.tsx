// The page of canvas, opened by its icon of the top bar (`topbar/end`). The
// core renders it in its FullWindowShell, without a rail: it keeps the header
// (icon, title, breadcrumb, actions, ✕, Escape); canvas puts its breadcrumb
// (Projet › Canvas) and « Copy link » there, then its sidebar and the Canvas
// open, or the Trash. Its deep link: `#/ext/canvas/topbar/end/<canvas id>`,
// `…/trash`. Opened from its icon (no path), it reopens the last Canvas this
// browser showed; with no Canvas open, its sidebar always shows.
import { lazy, Suspense, useCallback, useEffect, useMemo, useRef, useState } from "react";
import { ChevronLeft, ChevronRight, Copy, NotebookPen, RotateCcw } from "lucide-react";
import { Button, ConfirmDialog, IconButton, Tooltip, copyToClipboard, toast } from "@pdo/extension-ui";
import { ApiError, httpApi, refusalOf, type Api, type Canvas, type CanvasNode, type Project } from "./api";
import { deepLink, groupCanvases, initialScreen, pathOf, restoredScreen, screenOf, type Screen } from "./model";
import { flushBoard } from "./flush";
import Sidebar from "./Sidebar";
import { cn } from "./cn";
import NewCanvasDialog from "./NewCanvasDialog";
import Trash from "./Trash";
import { NodeRows } from "./NodeRows";
import { isActive } from "./nodes";

const Board = lazy(() => import("./Board"));

/** How long the lists wait after a change of a Canvas before they are read again, in ms. */
const LIST_RELOAD_DELAY = 150;

/** What the core's shell lets a `topbar/end` page do (API 0.7). */
export interface PageShell {
  setBreadcrumb(items: string[]): void;
  setActions(node: React.ReactNode): void;
  close(): void;
}

export interface CanvasPageProps {
  extension?: { id: string; name: string };
  /** The context the core gives a page: `path`, what follows `#/ext/canvas/topbar/end/`. */
  context?: { path?: string };
  /** Given by the core: shows another path of the page (an entry of history). */
  navigate?: (path: string) => void;
  shell?: PageShell;
  /** For the tests: a fake client of the API. */
  api?: Api;
  /** For the tests: what renders an open Canvas, in place of Excalidraw. */
  board?: (props: {
    api: Api;
    canvas: Canvas;
    onError: (message: string) => void;
    onOpenCanvas: (id: string) => void;
  }) => React.ReactNode;
}

/** Where this browser remembers the sidebar hidden. */
const SIDEBAR_KEY = "pdo-canvas-sidebar";

/** Where this browser remembers the last Canvas it showed. */
export const LAST_CANVAS_KEY = "pdo-canvas-last";

/** The browser's localStorage, when it is usable. */
function storage(): Storage | null {
  try {
    return typeof localStorage !== "undefined" && typeof localStorage.getItem === "function" ? localStorage : null;
  } catch {
    return null;
  }
}

/** Reaches the storage: full or refused, the memory is silently off. */
function safely<T>(use: (s: Storage) => T): T | null {
  try {
    const s = storage();
    return s ? use(s) : null;
  } catch {
    return null;
  }
}

/** The last Canvas this browser showed. */
const lastCanvas = () => safely((s) => s.getItem(LAST_CANVAS_KEY));
const rememberLastCanvas = (id: string) => void safely((s) => s.setItem(LAST_CANVAS_KEY, id));
const forgetLastCanvas = () => void safely((s) => s.removeItem(LAST_CANVAS_KEY));

const message = (e: unknown) => (e instanceof ApiError || e instanceof Error ? e.message : String(e));

export default function CanvasPage({ context, navigate, shell, api = httpApi, board }: CanvasPageProps) {
  const [canvases, setCanvases] = useState<Canvas[] | null>(null);
  const [trash, setTrash] = useState<Canvas[] | null>(null);
  const [projects, setProjects] = useState<Project[]>([]);
  const [initial] = useState(() =>
    initialScreen(context?.path ?? "", lastCanvas()),
  );
  const [screen, setScreen] = useState<Screen>(initial.screen);
  /** The last Canvas, reopened from the icon, until the list says it is still there. */
  const [restoring, setRestoring] = useState<string | null>(initial.restoring);
  /** The Canvas open, read on its own: a Canvas of the Trash, or one gone. */
  const [opened, setOpened] = useState<Canvas | null | "missing">(null);
  const [creating, setCreating] = useState<{ project: string | null } | null>(null);
  /** A Canvas to move to the Trash once its active nodes are confirmed. */
  const [trashing, setTrashing] = useState<{ canvas: Canvas; nodes: CanvasNode[] } | null>(null);
  /** Whether the sidebar shows: folded by its chevron, remembered by this browser. */
  const [sidebar, setSidebar] = useState(() => safely((s) => s.getItem(SIDEBAR_KEY)) !== "hidden");
  const toggleSidebar = useCallback(() => {
    setSidebar((shown) => {
      safely((s) => (shown ? s.setItem(SIDEBAR_KEY, "hidden") : s.removeItem(SIDEBAR_KEY)));
      return !shown;
    });
  }, []);

  // What happened, in the core's toast stack, with « Undo » when there is one.
  const say = useCallback(
    (text: string, undo?: () => void) => toast(text, "info", undo ? { actionLabel: "Undo", onAction: undo } : undefined),
    [],
  );
  const fail = useCallback((e: unknown) => toast(message(e), "error"), []);
  // One for the life of the page: the board reads its nodes again when it changes.
  const sayError = useCallback((text: string) => void toast(text, "error"), []);

  // Why a creation is refused, by Projet (`""`: outside any), asked of the
  // daemon for each target the page offers; unknown, the gesture stays
  // offered (the daemon refuses anyway).
  const [createRefusals, setCreateRefusals] = useState<ReadonlyMap<string, string | null>>(new Map());
  const targets = useMemo(() => ["", ...projects.map((p) => p.id)], [projects]);
  const targetsKey = targets.join("\u0000");
  // Read again when the Projets change, not at each reading of their list.
  useEffect(() => {
    let live = true;
    const asked = targetsKey.split("\u0000");
    void Promise.all(asked.map(async (t) => [t, await api.createRefusal(t || null)] as const)).then(
      (answers) => live && setCreateRefusals(new Map(answers)),
      () => {},
    );
    return () => {
      live = false;
    };
  }, [api, targetsKey]);
  const createRefusal = useCallback(
    (projectId: string | null) => createRefusals.get(projectId ?? "") ?? undefined,
    [createRefusals],
  );
  // Refused everywhere: « New canvas » is greyed, with the refusal outside any Projet.
  const newRefusal =
    createRefusals.size === targets.length && targets.every((t) => createRefusals.get(t))
      ? (createRefusals.get("") ?? undefined)
      : undefined;

  const load = useCallback(async () => {
    const [list, trashed, core] = await Promise.all([api.canvases(), api.trash(), api.projects()]);
    setCanvases(list);
    setTrash(trashed);
    setProjects(core);
  }, [api]);

  /** The first reading of the lists failed. */
  const [listFailed, setListFailed] = useState(false);
  useEffect(() => {
    void load().catch((e) => {
      setListFailed(true);
      fail(e);
    });
  }, [load, fail]);

  // The lists follow the changes of the Canvases, wherever they come from
  // (another browser, the CLI, an agent): read again a moment after the last
  // one, and after the connection dropped (what it missed).
  useEffect(() => {
    const socket = api.events();
    let timer: ReturnType<typeof setTimeout> | null = null;
    let dropped = false;
    const reload = () => {
      if (timer) clearTimeout(timer);
      timer = setTimeout(() => {
        timer = null;
        void load().catch(() => {});
      }, LIST_RELOAD_DELAY);
    };
    const offMessage = socket.onMessage(reload);
    const offState = socket.onState((state) => {
      if (state !== "ouvert") dropped = true;
      else if (dropped) reload();
    });
    return () => {
      if (timer) clearTimeout(timer);
      offMessage();
      offState();
      socket.close();
    };
  }, [api, load]);

  // Back on the page: read the lists again (a Canvas created by the CLI, an agent).
  useEffect(() => {
    const onBack = () => {
      if (document.visibilityState !== "hidden") void load().catch(() => {});
    };
    window.addEventListener("focus", onBack);
    document.addEventListener("visibilitychange", onBack);
    return () => {
      window.removeEventListener("focus", onBack);
      document.removeEventListener("visibilitychange", onBack);
    };
  }, [load]);

  // The address follows the screen, and the screen the address (a deep link,
  // « Back »).
  // Only a change of the address: at mount, the screen is already the
  // address's, or the last Canvas reopened.
  const path = context?.path ?? "";
  const shownPath = useRef(path);
  useEffect(() => {
    if (shownPath.current === path) return;
    shownPath.current = path;
    setRestoring(null);
    setScreen(screenOf(path));
  }, [path]);
  const show = useCallback(
    (next: Screen) => {
      // What the operator opens wins over a restore still waiting for the list.
      setRestoring(null);
      shownPath.current = pathOf(next);
      setScreen(next);
      navigate?.(pathOf(next));
    },
    [navigate],
  );

  // The last Canvas reopened: kept if listed, else (gone, or in the Trash) the
  // home, silently, and forgotten. The list unread, the restore gives up for
  // the home, the Canvas still remembered.
  useEffect(() => {
    if (!restoring) return;
    if (listFailed && canvases === null) {
      setScreen({ kind: "home" });
      setRestoring(null);
      return;
    }
    const settled = restoredScreen(restoring, canvases);
    if (!settled) return;
    if (settled.kind === "home") {
      forgetLastCanvas();
      setScreen(settled);
    }
    setRestoring(null);
  }, [restoring, canvases, listFailed]);

  // The Canvas open: from the list, or read on its own (a deep link to a
  // Canvas of the Trash, or one that no longer exists).
  const openId = screen.kind === "canvas" ? screen.id : null;
  const listed = openId ? (canvases?.find((c) => c.id === openId) ?? null) : null;
  useEffect(() => {
    setOpened(null);
    if (!openId || listed || canvases === null || restoring) return;
    let live = true;
    api.canvas(openId).then(
      (c) => live && setOpened(c),
      () => live && setOpened("missing"),
    );
    return () => {
      live = false;
    };
  }, [api, openId, listed, canvases, restoring]);
  const current = listed ?? (opened && opened !== "missing" ? opened : null);
  const boardShown = !!current && !current.trashed_at;

  // The Canvas whose board shows is the one the icon reopens next time.
  const shownId = boardShown ? current.id : null;
  useEffect(() => {
    if (shownId) rememberLastCanvas(shownId);
  }, [shownId]);

  // No Canvas open (the home, a Canvas in the Trash or gone): the sidebar is
  // the way to one, so it shows, without its chevron; the folded state stays
  // remembered for the next Canvas. The Trash keeps it.
  const noCanvas = screen.kind === "home" || (screen.kind === "canvas" && (!!current?.trashed_at || opened === "missing"));

  // The core's header: the breadcrumb Projet › Canvas, and « Copy link ».
  const crumbs = useMemo(() => {
    if (screen.kind === "trash") return ["Trash"];
    if (!current) return [];
    const project = current.project_id
      ? (projects.find((p) => p.id === current.project_id)?.name ?? current.project_name ?? null)
      : null;
    return [project, current.name].filter((x): x is string => !!x);
  }, [screen, current, projects]);
  const crumbKey = crumbs.join("\u0000");
  useEffect(() => {
    shell?.setBreadcrumb(crumbKey ? crumbKey.split("\u0000") : []);
  }, [shell, crumbKey]);
  const copyLink = useCallback(
    (canvas: Canvas) => {
      void copyToClipboard(deepLink(pathOf({ kind: "canvas", id: canvas.id }))).then((ok) =>
        say(ok ? `Link to “${canvas.name}” copied` : "Could not copy the link to the clipboard."),
      );
    },
    [say],
  );
  useEffect(() => {
    if (!shell) return;
    shell.setActions(
      current ? (
        <>
          <IconButton icon={Copy} label="Copy link" onClick={() => copyLink(current)} data-testid="canvas-copy-link" />
        </>
      ) : null,
    );
    return () => shell.setActions(null);
  }, [shell, current, copyLink]);

  // Escape: Excalidraw's (a tool, a selection, a dialog) and the page's own
  // layers close first; the shell closes the page only from elsewhere. Heard
  // in capture, before the shell, which skips a key already handled
  // (`defaultPrevented`); Excalidraw handles it all the same.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape" || e.defaultPrevented) return;
      const target = e.target as HTMLElement | null;
      if (target?.closest?.("[data-canvas-escape='local'], .pdo-canvas-board, .excalidraw")) {
        e.preventDefault();
        return;
      }
      // A menu or a dialog of the shared design system closes itself.
      if (document.querySelector(".d-pop, [role='menu'], dialog[open], [role='dialog']")) {
        e.preventDefault();
      }
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, []);

  const replace = (canvas: Canvas) =>
    setCanvases((list) => (list ?? []).map((c) => (c.id === canvas.id ? canvas : c)));

  const create = async (name: string, projectId: string | null) => {
    const canvas = await api.create(name, projectId);
    setCreating(null);
    setCanvases((list) => [...(list ?? []), canvas]);
    show({ kind: "canvas", id: canvas.id });
  };
  const rename = (canvas: Canvas, name: string) =>
    void api.rename(canvas.id, name).then(replace, fail);
  const attach = (canvas: Canvas, projectId: string | null) =>
    void api.attach(canvas.id, projectId).then(replace, fail);
  const restore = (canvas: Canvas) =>
    void api.restore(canvas.id).then((restored) => {
      setTrash((list) => (list ?? []).filter((c) => c.id !== canvas.id));
      setCanvases((list) => [...(list ?? []).filter((c) => c.id !== canvas.id), restored]);
      say(`“${restored.name}” is back`);
    }, fail);
  // What the open board still has waiting is saved first: in the Trash, the
  // Canvas takes no drawing.
  const moveToTrash = (canvas: Canvas) =>
    void flushBoard(canvas.id)
      .then(() => api.moveToTrash(canvas.id))
      .then((trashed) => {
        setCanvases((list) => (list ?? []).filter((c) => c.id !== canvas.id));
        setTrash((list) => [trashed, ...(list ?? [])]);
        if (openId === canvas.id) show({ kind: "home" });
        say(`“${canvas.name}” moved to the trash`, () => restore(trashed));
      }, fail);
  // A Canvas with active nodes: they are listed first, their sessions end with it.
  const askToTrash = (canvas: Canvas) =>
    void api.nodes(canvas.id).then((nodes) => {
      const active = nodes.filter((n) => isActive(n.state));
      if (active.length === 0) moveToTrash(canvas);
      else setTrashing({ canvas, nodes: active });
    }, fail);
  const purge = (canvas: Canvas) =>
    void api.purge(canvas.id).then(() => {
      setTrash((list) => (list ?? []).filter((c) => c.id !== canvas.id));
      say(`“${canvas.name}” deleted for good`);
    }, fail);

  const groups = useMemo(() => groupCanvases(canvases ?? [], projects), [canvases, projects]);
  const renderBoard = board ?? ((props) => <Board {...props} />);
  const initialProject = creating?.project ?? null;

  return (
    <div className="pdo-canvas relative flex h-full min-h-0 w-full min-w-0 flex-1 bg-surface-0" data-testid="canvas-page">
      {(sidebar || noCanvas) && <Sidebar
        groups={groups}
        projects={projects}
        activeId={openId}
        trashOpen={screen.kind === "trash"}
        trashCount={trash?.length ?? 0}
        onOpen={(id) => show({ kind: "canvas", id })}
        onOpenTrash={() => show({ kind: "trash" })}
        onNew={(project) =>
          setCreating({ project: project === undefined ? (current?.project_id ?? null) : project })
        }
        createRefusal={createRefusal}
        newRefusal={newRefusal}
        onRename={rename}
        onAttach={attach}
        onCopyLink={copyLink}
        onTrash={askToTrash}
      />}
      {!noCanvas && <SidebarFold shown={sidebar} onToggle={toggleSidebar} />}
      <main className="relative flex min-h-0 min-w-0 flex-1 flex-col" aria-label="Canvas">
        {screen.kind === "trash" ? (
          <Trash canvases={trash} onRestore={restore} onPurge={purge} />
        ) : current && boardShown ? (
          <Suspense fallback={<Loading />}>
            {/* One board per Canvas: switching remounts it, its scene with it. */}
            <BoardSlot key={current.id}>{renderBoard({
                api,
                canvas: current,
                onError: sayError,
                onOpenCanvas: (id) => show({ kind: "canvas", id }),
              })}</BoardSlot>
          </Suspense>
        ) : current?.trashed_at ? (
          <Absent
            title={`“${current.name}” is in the trash`}
            detail="Restore it to open it again, its elements intact."
            action={
              <Button icon={RotateCcw} disabledReason={refusalOf(current, "restore")} onClick={() => restore(current)}>
                Restore
              </Button>
            }
          />
        ) : openId && opened === "missing" ? (
          <Absent title="This canvas no longer exists" detail="It may have been deleted for good. Pick a canvas in the sidebar." />
        ) : openId ? (
          <Loading />
        ) : (
          <Home
            onNew={() => setCreating({ project: null })}
            refusal={newRefusal}
            empty={canvases !== null && canvases.length === 0}
          />
        )}
      </main>
      {trashing && (
        <ConfirmDialog
          title={`Move “${trashing.canvas.name}” to the trash?`}
          actionLabel="Terminate and move to trash"
          danger
          onConfirm={() => {
            setTrashing(null);
            moveToTrash(trashing.canvas);
          }}
          onClose={() => setTrashing(null)}
        >
          <p className="mb-2 text-sm text-text-2">
            {trashing.nodes.length === 1 ? "Its active node is terminated:" : `Its ${trashing.nodes.length} active nodes are terminated:`}
          </p>
          <NodeRows nodes={trashing.nodes} />
          <p className="mt-3 text-sm text-text-2">
            Restoring the canvas brings {trashing.nodes.length === 1 ? "it" : "them"} back, ended.
          </p>
        </ConfirmDialog>
      )}
      {creating && (
        <NewCanvasDialog
          projects={projects}
          initialProject={initialProject}
          refusal={createRefusal}
          onCreate={create}
          onClose={() => setCreating(null)}
        />
      )}
    </div>
  );
}

/**
 * The chevron that folds the sidebar: a tab at the middle of its edge, pointing
 * in; folded, the tab stays at the edge of the page, pointing out.
 */
function SidebarFold({ shown, onToggle }: { shown: boolean; onToggle: () => void }) {
  const label = shown ? "Hide sidebar" : "Show sidebar";
  return (
    <Tooltip label={label} side="top">
      <button
        type="button"
        onClick={onToggle}
        aria-label={label}
        aria-expanded={shown}
        className={cn(
          "absolute top-1/2 z-10 grid h-10 w-4 -translate-y-1/2 place-items-center border border-line bg-surface-1 text-text-3 hover:bg-hover hover:text-text",
          shown ? "left-[248px] -translate-x-full rounded-l border-r-0" : "left-0 rounded-r border-l-0",
        )}
        data-testid="canvas-sidebar-fold"
      >
        {shown ? <ChevronLeft size={12} /> : <ChevronRight size={12} />}
      </button>
    </Tooltip>
  );
}

function BoardSlot({ children }: { children: React.ReactNode }) {
  return <div className="flex min-h-0 min-w-0 flex-1 flex-col">{children}</div>;
}

function Loading() {
  return (
    <div className="flex flex-1 items-center justify-center text-sm text-text-3">
      Loading…
    </div>
  );
}

function Home({ onNew, refusal, empty }: { onNew: () => void; refusal?: string; empty: boolean }) {
  return (
    <div className="flex flex-1 flex-col items-center justify-center gap-3 text-md text-text-3" data-testid="canvas-home">
      <NotebookPen size={28} className="text-text-3" />
      <div className="text-text-2">{empty ? "No canvas yet" : "No canvas open"}</div>
      <div className="max-w-sm text-center text-text-3">
        {empty
          ? "A canvas is an infinite surface to draw, write and lay out your work. Attach it to a project to share it with its members."
          : "Pick a canvas in the sidebar, or create one."}
      </div>
      <Button tone="primary" disabledReason={refusal} onClick={onNew}>
        New canvas
      </Button>
    </div>
  );
}

function Absent({ title, detail, action }: { title: string; detail: string; action?: React.ReactNode }) {
  return (
    <div className="flex flex-1 flex-col items-center justify-center gap-3 px-8 text-md text-text-3" data-testid="canvas-absent">
      <NotebookPen size={28} className="text-text-3" />
      <div className="text-text-2">{title}</div>
      <div className="max-w-md text-center text-text-3">{detail}</div>
      {action}
    </div>
  );
}
