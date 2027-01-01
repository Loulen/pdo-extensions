// A Canvas open: Excalidraw (MIT), whole, without what calls an external
// service (design of CAN-1, decision 14): no collaboration nor excalidraw.com
// links, no Excalidraw+, no AI, no library, no Web Embed, no theme toggle (the
// mode follows PDO). Its main menu: Open, Export, Save as image, Find, Help,
// Reset canvas, the background colour.
//
// The daemon keeps the scene (ADR-0011): loaded once, then the changes are
// saved as they come (at most every SAVE_INTERVAL ms), the changed Elements
// only, and the images once. Live: what the others save comes back through
// the Canvas's connection and is reconciled the way Excalidraw does it; their
// named pointers, selections and avatars are Excalidraw's own collaborators.
// The Trait en cours stays local (ADR-0013, stroke.ts): from the press to the
// lift of a stroke drawn by hand, nothing is saved nor reconciled, the work
// of each change waits; at the lift the stroke is saved whole, then what the
// others saved meanwhile is reconciled. A stroke held 10 s is saved anyway.
// The image of the scene (an SVG, for `pdo ext canvas view` and `export`) is
// drawn at rest, a few seconds after the last save or stroke, and when the
// Canvas is left (render.ts).
// Who may only read looks in Excalidraw's view mode; a pill top right says
// so, the sentence of the refusal in its tooltip.
//
// Its Nodes de canvas (CAN-5): the Agent tool in Excalidraw's bar
// (NodeTools.tsx); a press and a release on the canvas draw a node's
// frame (the daemon creates it, not started) as an `embeddable` Element whose
// link names it, the only embeddables Excalidraw shows here; Excalidraw renders each with NodeCard
// (its form, the core's session terminal), moves and resizes it as a shape.
// Their state comes with them, then live through the Canvas's connection;
// where the Runs of those that wait stand is read while they do, as are the
// branches their copies come from (useNodeReads.ts).
//
// Their comfort (CAN-6): under 50 % of zoom a node shows its name and state
// only, off screen it holds no terminal (NodeCard); its header puts it in
// full screen on the board (NodeFullScreen), the detail drawer (CAN-7) at its
// right. An Element showing a node it was
// not known to show (pasted, duplicated, from another Canvas) gets a new node
// of the same configuration, not started (nodeScene.ts): never a second
// session. Deleting the Element of a node holding a session asks first, then
// terminates it, and the daemon forgets its conversation once saved; Ctrl+Z
// (or the toast's Undo) brings it back, not started.
//
// « Send to node… » (CAN-8): at the top of Excalidraw's context menu
// (SendMenuItem.tsx) or Ctrl+Shift+Enter, for a selection that holds more
// than nodes; its PNG, light, goes to a running Agent of any readable Canvas
// (SendToNode.tsx). « Go to node » opens the node's Canvas, centres the node
// and activates its terminal. A node renamed draws the image of the scene
// again: `view` shows its new name.
//
// The settings of this browser (CAN-14): the group « This browser » of the ☰
// menu (BrowserSettingsItems.tsx). « Latency measures » (CAN-15) measures each
// Trait en cours (latencyProbe.ts) and shows the pill of its Mesures de
// latence (LatencyPill.tsx).
// « Tablet interface » (CAN-18) imposes Excalidraw's mobile interface, the
// Interface tablette, whatever the size of the screen (tabletInterface.ts).
// The ink (CAN-17): two patches of Excalidraw at the build (vite.config.ts,
// ADR-0012) ask the hook the board puts on `window` (inkHook.ts): every sample
// of the pen goes into the stroke, the stroke's canvas stays mounted between
// strokes, and « Low-latency ink », on once a pen drew in this browser, draws
// the stroke in progress in a desynchronized canvas with the points the
// browser predicts at its tip (never saved).
// Loaded in its own chunk: the page and its tests never load Excalidraw.
import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState, type CSSProperties } from "react";
import {
  CaptureUpdateAction,
  Excalidraw,
  Footer,
  MainMenu,
  exportToBlob,
  exportToSvg,
  getCommonBounds,
  newElementWith,
  reconcileElements,
  restoreElements,
  sceneCoordsToViewportCoords,
  useDevice,
  viewportCoordsToSceneCoords,
} from "@excalidraw/excalidraw";
import type { ExcalidrawImperativeAPI, BinaryFiles, AppState, BinaryFileData } from "@excalidraw/excalidraw/types";
import type { OrderedExcalidrawElement } from "@excalidraw/excalidraw/element/types";
import type { RemoteExcalidrawElement } from "@excalidraw/excalidraw/data/reconcile";
import { Lock } from "lucide-react";
import { toast, Tooltip } from "@pdo/extension-ui";
import { GENERIC_REFUSAL, refusalOf, type Api, type Canvas, type CanvasNode, type HarnessCatalog, type Project, type StoredElement } from "./api";
import { blobToDataUrl, dataUrlToBytes } from "./model";
import { SceneSaver, sendPending, type HeldFile } from "./saver";
import { IMAGE_PADDING, SceneRenderer, forImage, imageOrigin, sceneToDraw } from "./render";
import { StrokeGate } from "./stroke";
import { registerFlush } from "./flush";
import { useTheme } from "./theme";
import { tameDialogs } from "./dialogs";
import { collaborators, LiveLink, selectedIds, type Presence } from "./live";
import NodeCard, { NodesContext, pilotRefusal, type NodeRights } from "./NodeCard";
import NodeFullScreen from "./NodeFullScreen";
import { ConfirmDeleteNodes } from "./NodeRows";
import NodeTools, { useToolbarSlot } from "./NodeTools";
import NodeDrawer, { DRAWER_WIDTH } from "./NodeDrawer";
import { activatedByClick, centeredScroll, defaultFolderOf, elementId, formToSend, isNodeElement, nodeIdOf, nodeLink, posedRect } from "./nodes";
import { placeFormOf } from "./place";
import { useBranches, useRuns } from "./useNodeReads";
import { deletionsRefused, deletionsToConfirm, isCompact, onScreen, unknownElements, type NodeElement } from "./nodeScene";
import SendMenuItem, { useContextMenuSlot } from "./SendMenuItem";
import SendToNode, { type Selection } from "./SendToNode";
import { canSend, isSendShortcut, onNodeFocus, requestNodeFocus, selectionToSend, takeNodeFocus } from "./send";
import type { SendTarget } from "./api";
import { detectPen, readSetting, useBrowserSetting, useLowLatencyInk } from "./browserSettings";
import BrowserSettingsItems from "./BrowserSettingsItems";
import LatencyPanel from "./LatencyPill";
import { startLatencyProbe, type LatencyProbe } from "./latencyProbe";
import { installInk } from "./inkHook";
import { useTabletInterface } from "./tabletInterface";

/** A node's Element as the board last saw it (Excalidraw's JSON). */
type SeenElement = { id: string; type: string; link?: string | null; isDeleted: boolean };

/** The custom tool of Excalidraw a node is posed with. */
const NODE_TOOL = "pdo-node";

/** The padding around a selection sent to a node, in canvas units. */
const SEND_PADDING = 16;

/** The longest a change waits before it is saved, in ms: the others see it about that late. */
const SAVE_INTERVAL = 150;

interface Loaded {
  sceneVersion: number;
  renderVersion: number | null;
  elements: StoredElement[];
  files: BinaryFiles;
  background: string | null;
  saver: SceneSaver;
}

export default function Board({
  api,
  canvas,
  onError,
  onOpenCanvas,
}: {
  api: Api;
  canvas: Canvas;
  onError: (message: string) => void;
  /** Opens another Canvas (« Go to node » to a node of it). */
  onOpenCanvas?: (id: string) => void;
}) {
  const [loaded, setLoaded] = useState<Loaded | null>(null);
  const [failed, setFailed] = useState<string | null>(null);
  const theme = useTheme();
  /** Why the live connection says this browser only looks, as a person reads it; `null` when it draws. */
  const [liveReadOnly, setLiveReadOnly] = useState<string | null>(null);
  const readOnlyWhy = liveReadOnly ?? refusalOf(canvas, "write");
  const readOnly = readOnlyWhy !== undefined;
  const [excalidraw, setExcalidraw] = useState<ExcalidrawImperativeAPI | null>(null);
  const apiRef = useRef<ExcalidrawImperativeAPI | null>(null);
  const [connected, setConnected] = useState(false);
  const link = useRef<LiveLink | null>(null);
  // The nodes of the Canvas, by id; the harnesses of the instance; its Projet.
  const [nodes, setNodes] = useState<ReadonlyMap<string, CanvasNode>>(new Map());
  const [catalog, setCatalog] = useState<HarnessCatalog | null>(null);
  const [project, setProject] = useState<Project | null>(null);
  const runs = useRuns(api, nodes);
  const branches = useBranches(api, project, nodes);
  const [justPosed, setJustPosed] = useState<ReadonlySet<string>>(new Set());
  const [placing, setPlacing] = useState(false);
  const placingRef = useRef(false);
  placingRef.current = placing;
  /** The frame being drawn with the node tool, in pixels of the board. */
  const [drawing, setDrawing] = useState<CSSProperties | null>(null);
  const [root, setRoot] = useState<HTMLDivElement | null>(null);
  const toolbarSlot = useToolbarSlot(readOnly ? null : root);
  const names = useRef(new Map<string, string>());
  /** The node whose detail the drawer shows (CAN-7). */
  const [details, setDetails] = useState<string | null>(null);
  const closeDetails = useCallback(() => setDetails(null), []);
  /** Whether the nodes of the Canvas were read once. */
  const [nodesLoaded, setNodesLoaded] = useState(false);
  /** The selection being sent to a node. */
  const [sending, setSending] = useState<Selection | null>(null);
  /** The node whose terminal Excalidraw activated last. */
  const activated = useRef<string | null>(null);
  names.current = new Map([...nodes.values()].map((n) => [n.id, n.name]));
  /** The nodes as last known, at once (a change of the scene reads them before a render). */
  const nodesRef = useRef(nodes);
  /** The node each Element of the scene rightly shows: any other is a copy to make. */
  const shown = useRef(new Map<string, string>());
  /** Each node's Element as last seen: a new deletion asks first, one gone is put back meanwhile. */
  const seen = useRef(new Map<string, SeenElement>());
  /** The Elements whose copy of a node is under way. */
  const copying = useRef(new Set<string>());
  /** What the caller may do on the nodes, at once (a change of the scene reads it before a render). */
  const rights = useMemo<NodeRights>(
    () => ({
      canWrite: !readOnly,
      canChooseFolder: canvas.rights.choose_folder,
      refusals: { ...canvas.rights.refusals, ...(readOnlyWhy ? { write: readOnlyWhy } : {}) },
    }),
    [canvas.rights, readOnly, readOnlyWhy],
  );
  const rightsRef = useRef(rights);
  rightsRef.current = rights;
  /** The deletions waiting for a confirmation: their Elements are back meanwhile. */
  const [confirming, setConfirming] = useState<NodeElement[] | null>(null);
  /** The node in full screen on the board. */
  const [fullScreen, setFullScreen] = useState<string | null>(null);
  const fullScreenRef = useRef(fullScreen);
  fullScreenRef.current = fullScreen;
  /** « Latency measures », chosen in this browser: each stroke measured, its pill shown. */
  const measuring = useBrowserSetting("latencyMeasures") === true;
  /** What measures the strokes while « Latency measures » is on; it hears what the board does meanwhile. */
  const probe = useRef<LatencyProbe | null>(null);
  /** « Low-latency ink » as it applies: read by the patched Excalidraw at each stroke. */
  const lowLatencyInk = useRef(false);
  lowLatencyInk.current = useLowLatencyInk().on;
  // « Tablet interface », chosen in this browser: Excalidraw's mobile interface, whatever the size.
  useTabletInterface(useBrowserSetting("tabletInterface") === true);

  /** A node as the daemon now says it is: replaces the one held. */
  const keepNode = useCallback((node: CanvasNode) => {
    if (node.canvas_id !== canvas.id) return;
    nodesRef.current = new Map(nodesRef.current).set(node.id, node);
    setNodes((held) => new Map(held).set(node.id, node));
  }, [canvas.id]);
  /** The Elements of nodes seen in the scene, as they are: none is a copy or a deletion of this browser. */
  const knowElements = useCallback((elements: readonly SeenElement[]) => {
    for (const e of elements) {
      if (!isNodeElement(e)) continue;
      shown.current.set(e.id, nodeIdOf(e.link)!);
      seen.current.set(e.id, e);
    }
  }, []);
  /** An Element of a node, seen now deleted or not (before Excalidraw says so). */
  const seenAs = (id: string, isDeleted: boolean) => {
    const e = seen.current.get(id);
    if (e) seen.current.set(id, { ...e, isDeleted });
  };
  const loadNodes = useCallback(() => {
    void api.nodes(canvas.id).then(
      (list) => {
        nodesRef.current = new Map(list.map((n) => [n.id, n]));
        setNodes(nodesRef.current);
        setNodesLoaded(true);
      },
      (e: unknown) => onError(`The nodes of the canvas could not load: ${e instanceof Error ? e.message : String(e)}`),
    );
  }, [api, canvas.id, onError]);

  useEffect(loadNodes, [loadNodes]);
  useEffect(() => {
    let live = true;
    void api.harnesses().then((c) => live && setCatalog(c));
    void api.projects().then((projects) => {
      if (live) setProject(projects.find((p) => p.id === canvas.project_id) ?? null);
    });
    return () => {
      live = false;
    };
  }, [api, canvas.project_id]);

  // Load the scene and its images, once per Canvas (the page keys this
  // component by its id).
  useEffect(() => {
    let live = true;
    (async () => {
      const scene = await api.scene(canvas.id);
      const files: BinaryFiles = {};
      await Promise.all(
        scene.files.map(async (f) => {
          try {
            const dataURL = await blobToDataUrl(await api.file(canvas.id, f.id));
            files[f.id] = { id: f.id, mimeType: f.mime_type, dataURL, created: f.created } as BinaryFiles[string];
          } catch {
            // An image that cannot load shows as Excalidraw's broken image.
          }
        }),
      );
      if (!live) return;
      knowElements(scene.elements as unknown as SeenElement[]);
      setLoaded({
        sceneVersion: scene.scene_version,
        renderVersion: scene.render_version,
        elements: scene.elements,
        files,
        background: scene.background,
        saver: new SceneSaver(
          scene.elements,
          scene.files.map((f) => f.id),
          scene.background,
        ),
      });
    })().catch((e: unknown) => {
      if (live) setFailed(e instanceof Error ? e.message : String(e));
    });
    return () => {
      live = false;
    };
  }, [api, canvas.id, knowElements]);

  // The save: the latest scene Excalidraw gave, sent a moment after the last
  // change, one save at a time.
  const latest = useRef<{ elements: readonly OrderedExcalidrawElement[]; files: BinaryFiles; background: string } | null>(null);
  const timer = useRef<ReturnType<typeof setTimeout> | null>(null);
  const saving = useRef<Promise<void> | null>(null);
  const reported = useRef(false);

  const renderer = useRef<SceneRenderer | null>(null);
  /** The Trait en cours: what the others save waits there until its lift. */
  const gate = useRef(new StrokeGate<StoredElement>());
  /** The save of a stroke held too long (the guard). */
  const guardTimer = useRef<ReturnType<typeof setTimeout> | null>(null);

  // What the others saved, reconciled into the scene Element by Element
  // (Excalidraw's rule: the higher version, then the lower nonce; an Element
  // being edited here stays). The copies kept are saved already; the images
  // they show are fetched.
  const fetching = useRef(new Set<string>());
  const applyRemote = useCallback(
    (remote: StoredElement[], background: string | null) => {
      if (!loaded || !excalidraw) return;
      const started = performance.now();
      const merged = reconcileElements(
        excalidraw.getSceneElementsIncludingDeleted(),
        remote as unknown as RemoteExcalidrawElement[],
        excalidraw.getAppState(),
      );
      const kept = new Map(merged.map((e) => [e.id, e]));
      // The others' nodes, as the scene now has them: no copy nor deletion of this browser.
      knowElements(remote.flatMap((r) => kept.get(r.id) ?? []) as SeenElement[]);
      loaded.saver.acknowledge(
        remote.filter((r) => {
          const e = kept.get(r.id);
          return e?.version === r.version && e.versionNonce === r.versionNonce;
        }),
        background,
      );
      excalidraw.updateScene({
        elements: merged,
        appState: background ? { viewBackgroundColor: background } : undefined,
        captureUpdate: CaptureUpdateAction.NEVER,
      });
      const held = excalidraw.getFiles();
      for (const e of merged) {
        if (e.isDeleted || e.type !== "image" || !e.fileId) continue;
        const fileId = e.fileId;
        if (held[fileId] || fetching.current.has(fileId)) continue;
        fetching.current.add(fileId);
        void api
          .file(canvas.id, fileId)
          .then(async (blob) => {
            const file = { id: fileId, mimeType: blob.type, dataURL: await blobToDataUrl(blob), created: Date.now() };
            excalidraw.addFiles([file as BinaryFileData]);
          })
          // An image that cannot load shows as Excalidraw's broken image.
          .catch(() => {})
          .finally(() => fetching.current.delete(fileId));
      }
      probe.current?.work("reconcile", started);
    },
    [api, canvas.id, excalidraw, knowElements, loaded],
  );

  /**
   * Saves what changed. During a stroke only when `force`d (its guard, the
   * Canvas left), from the scene as Excalidraw holds it: its changes wait
   * meanwhile. `leaving`: the page goes, the request outlives it.
   */
  const save = useCallback(async ({ leaving = false, force = false }: { leaving?: boolean; force?: boolean } = {}) => {
    if (!loaded || readOnly) return;
    if (gate.current.holding) {
      if (!force) return;
      const excalidraw = apiRef.current;
      if (excalidraw && mounted.current) {
        latest.current = {
          elements: excalidraw.getSceneElementsIncludingDeleted(),
          files: excalidraw.getFiles(),
          background: excalidraw.getAppState().viewBackgroundColor,
        };
      }
    }
    if (!latest.current) return;
    if (saving.current) {
      await saving.current;
      return save({ leaving, force });
    }
    const started = performance.now();
    const { elements, files, background } = latest.current;
    // A copy of a node under way waits for its own node: the scene is saved
    // once its Element shows it (that change saves again).
    if (elements.some((e) => !e.isDeleted && isNodeElement(e) && shown.current.get(e.id) !== nodeIdOf(e.link))) return;
    const pending = loaded.saver.pending(
      elements as unknown as StoredElement[],
      files as unknown as Record<string, HeldFile>,
      background,
    );
    if (SceneSaver.empty(pending)) return;
    const run = (async () => {
      const sent = await sendPending(loaded.saver, pending, {
        file: (file) => {
          const { mimeType, bytes } = dataUrlToBytes(file.dataURL);
          return api.putFile(canvas.id, file.id, file.mimeType || mimeType, bytes);
        },
        scene: (elements, background) =>
          api.saveScene(canvas.id, elements, background, leaving, link.current?.session),
      });
      // A new version of the scene is saved: the copies of the daemon that
      // beat ours take their place.
      reported.current = false;
      // Saved by the guard of a stroke: they wait for its lift.
      if (sent.stale.length > 0 && !gate.current.receive(sent.stale)) applyRemote(sent.stale, null);
      for (const reason of sent.refused) onError(`An image could not be saved: ${reason}`);
      // The one place a new version of the scene is known saved.
      if (sent.sceneVersion !== null) renderer.current?.sceneSaved(sent.sceneVersion);
    })();
    saving.current = run;
    probe.current?.work("save", started);
    try {
      await run;
    } catch (e) {
      // Kept for the next change; said once until a save goes through.
      if (!reported.current) {
        reported.current = true;
        onError(`The canvas could not be saved: ${e instanceof Error ? e.message : String(e)}`);
      }
    } finally {
      saving.current = null;
    }
  }, [api, applyRemote, canvas.id, loaded, onError, readOnly]);

  /**
   * The scene with `change` made to the Elements `ids`, through Excalidraw;
   * one gone from it (a file opened in its place) comes back as last seen.
   */
  const changeElements = useCallback(
    (ids: ReadonlySet<string>, change: { isDeleted?: boolean; link?: string }, capture: boolean) => {
      const excalidraw = apiRef.current;
      if (!excalidraw || !mounted.current) return;
      const scene = excalidraw.getSceneElementsIncludingDeleted();
      const present = new Set(scene.map((e) => e.id));
      const back = [...ids].flatMap((id) => (present.has(id) ? [] : (seen.current.get(id) ?? [])));
      excalidraw.updateScene({
        elements: [...scene, ...(back as unknown as typeof scene)].map((e) =>
          ids.has(e.id) ? newElementWith(e, change as never) : e,
        ),
        captureUpdate: capture ? CaptureUpdateAction.IMMEDIATELY : CaptureUpdateAction.NEVER,
      });
    },
    [],
  );

  // Deleting the Element of a node that holds a session (Delete, the menu,
  // cut, the eraser) ends it: the Element comes back at once, unsaved, and the
  // board asks. The Element of a node the caller may not open comes back as
  // well, its refusal said: the daemon would refuse the save. Whether it
  // held the deletion.
  const askBeforeDeleting = useCallback(
    (elements: readonly OrderedExcalidrawElement[]) => {
      const refused = deletionsRefused(elements, seen.current, nodesRef.current, (n) => pilotRefusal(rightsRef.current, n));
      if (refused.length > 0) {
        for (const r of refused) seenAs(r.element, false);
        changeElements(new Set(refused.map((r) => r.element)), { isDeleted: false }, false);
        toast(refused[0].refusal, "error");
        return true;
      }
      const asked = deletionsToConfirm(elements, seen.current, nodesRef.current);
      for (const e of elements) if (isNodeElement(e)) seen.current.set(e.id, e as unknown as SeenElement);
      // Its node gone from every Element (another browser deleted it): no full screen left.
      const full = fullScreenRef.current;
      if (full && !asked.some((a) => a.node === full)) {
        if (!elements.some((e) => !e.isDeleted && nodeIdOf(e.link) === full)) setFullScreen(null);
      }
      if (asked.length === 0) return false;
      for (const a of asked) seenAs(a.element, false);
      changeElements(new Set(asked.map((a) => a.element)), { isDeleted: false }, false);
      setConfirming((held) => [...(held ?? []), ...asked.filter((a) => !held?.some((h) => h.element === a.element))]);
      return true;
    },
    [changeElements],
  );

  // A copy of a node (pasted, duplicated, from another Canvas): the daemon
  // poses a new node of the same configuration, not started, and the Element
  // shows it. Refused, the Element goes.
  const copyNode = useCallback(
    (copy: NodeElement, elements: readonly OrderedExcalidrawElement[]) => {
      const only = new Set([copy.element]);
      // Brought back by a redo with the link it had before its copy: its
      // copy, never started nor shown elsewhere, is still its own.
      const before = shown.current.get(copy.element);
      const orphan = before ? nodesRef.current.get(before) : undefined;
      if (
        orphan?.state === "not_started" &&
        !elements.some((e) => e.id !== copy.element && !e.isDeleted && nodeIdOf(e.link) === orphan.id)
      ) {
        changeElements(only, { link: nodeLink(orphan.id) }, false);
        return;
      }
      copying.current.add(copy.element);
      void api
        .copyNode(copy.node, canvas.id)
        .then(
          (node) => {
            keepNode(node);
            shown.current.set(copy.element, node.id);
            changeElements(only, { link: nodeLink(node.id) }, false);
          },
          (e: unknown) => {
            onError(`The node could not be copied: ${e instanceof Error ? e.message : String(e)}`);
            shown.current.set(copy.element, copy.node);
            seenAs(copy.element, true);
            changeElements(only, { isDeleted: true }, false);
          },
        )
        .finally(() => copying.current.delete(copy.element));
    },
    [api, canvas.id, changeElements, keepNode, onError],
  );

  // Confirmed: the sessions end, then their Elements go, and the daemon forgets
  // their conversations (Ctrl+Z, or Undo, brings them back, not started).
  const deleteConfirmed = useCallback(
    async (asked: NodeElement[]) => {
      setConfirming(null);
      const ended = await Promise.all(
        asked.map((a) =>
          api.terminateNode(a.node).then(
            (node) => {
              keepNode(node);
              return a;
            },
            (e: unknown) => {
              onError(`The node could not be terminated: ${e instanceof Error ? e.message : String(e)}`);
              return null;
            },
          ),
        ),
      );
      const gone = ended.filter((a): a is NodeElement => a !== null);
      if (gone.length === 0) return;
      const ids = new Set(gone.map((a) => a.element));
      for (const id of ids) seenAs(id, true);
      changeElements(ids, { isDeleted: true }, true);
      setFullScreen((id) => (id && gone.some((a) => a.node === id) ? null : id));
      const name = names.current.get(gone[0].node) ?? "The node";
      toast(gone.length === 1 ? `“${name}” terminated and deleted` : `${gone.length} nodes terminated and deleted`, "info", {
        actionLabel: "Undo",
        onAction: () => changeElements(ids, { isDeleted: false }, true),
      });
    },
    [api, changeElements, keepNode, onError],
  );

  // The keys to a node's terminal, after Excalidraw let the pointer in.
  const focusTerminal = useCallback(
    (id: string) => {
      if (!root) return;
      setTimeout(() => {
        root
          .querySelector<HTMLElement>(`[data-node="${CSS.escape(id)}"] .xterm-helper-textarea`)
          ?.focus({ preventScroll: true });
      }, 150);
    },
    [root],
  );

  const changed = useCallback(
    (elements: readonly OrderedExcalidrawElement[], appState: AppState, files: BinaryFiles) => {
      link.current?.selection(selectedIds(appState.selectedElementIds));
      // Another tool picked: no node to pose.
      if (placingRef.current && !(appState.activeTool.type === "custom" && appState.activeTool.customType === NODE_TOOL)) {
        setPlacing(false);
      }
      // A node's terminal activated (Excalidraw's « Click to interact »): the
      // keys go to it at once, not after a second click.
      const active = appState.activeEmbeddable;
      const activeId = active?.state === "active" ? nodeIdOf(active.element.link) : null;
      if (activeId !== activated.current) {
        activated.current = activeId;
        if (activeId) focusTerminal(activeId);
      }
      // Nodes alone selected: no style panel, no link (excalidraw.css).
      if (root) {
        const selected = elements.filter((e) => appState.selectedElementIds[e.id]);
        root.dataset.nodesOnly = String(selected.length > 0 && selected.every(isNodeElement));
      }
      if (readOnly) return;
      if (askBeforeDeleting(elements)) return;
      const unknown = unknownElements(elements, shown.current, copying.current, nodesRef.current);
      for (const own of unknown.owned) shown.current.set(own.element, own.node);
      for (const copy of unknown.copies) copyNode(copy, elements);
      latest.current = { elements, files, background: appState.viewBackgroundColor };
      if (timer.current) return;
      timer.current = setTimeout(() => {
        timer.current = null;
        void save();
      }, SAVE_INTERVAL);
    },
    [askBeforeDeleting, copyNode, focusTerminal, readOnly, root, save],
  );
  // Excalidraw's `onChange`; a stroke being measured hears how long it took.
  // During a Trait en cours it does nothing: its lift does it once.
  const onChange = useCallback(
    (elements: readonly OrderedExcalidrawElement[], appState: AppState, files: BinaryFiles) => {
      if (gate.current.holding) return;
      const started = performance.now();
      try {
        changed(elements, appState, files);
      } finally {
        probe.current?.work("onChange", started);
      }
    },
    [changed],
  );

  /** The lift of the stroke under way (`strokeEnded`, below), as a listener that stays the same. */
  const liftRef = useRef<() => void>(() => {});
  const [cancelStroke] = useState(() => () => liftRef.current());
  // A Trait en cours (ADR-0013): the press of the freehand tool. What waits
  // for a save waits for the lift, the image too; a stroke held STROKE_GUARD
  // ms is saved anyway, and again every STROKE_GUARD ms.
  const strokeStarted = useCallback(() => {
    if (readOnly || gate.current.holding) return;
    gate.current.penDown(performance.now());
    renderer.current?.strokeStarted();
    if (timer.current) clearTimeout(timer.current);
    timer.current = null;
    const guard = () => {
      const now = performance.now();
      const wait = gate.current.guardIn(now);
      if (wait === null) return;
      if (wait === 0) {
        gate.current.guarded(now);
        void saveRef.current({ force: true });
      }
      guardTimer.current = setTimeout(guard, gate.current.guardIn(performance.now()) ?? 0);
    };
    guardTimer.current = setTimeout(guard, gate.current.guardIn(performance.now()) ?? 0);
    // A stroke the browser takes back (a gesture of its own): no lift to wait for.
    window.addEventListener("pointercancel", cancelStroke, { capture: true, once: true });
  }, [cancelStroke, readOnly]);
  // Its lift (or its cancel): Excalidraw ends the Element in the same event,
  // so the board catches up a task later, from the scene as Excalidraw holds
  // it. The stroke's save goes at once, then what the others saved meanwhile
  // is reconciled.
  const strokeEnded = useCallback(() => {
    if (!gate.current.holding) return;
    window.removeEventListener("pointercancel", cancelStroke, { capture: true });
    setTimeout(() => {
      // Cancelled, then lifted: caught up once.
      if (!gate.current.holding) return;
      if (guardTimer.current) clearTimeout(guardTimer.current);
      guardTimer.current = null;
      const held = gate.current.penUp();
      const excalidraw = apiRef.current;
      if (excalidraw && mounted.current) {
        changed(excalidraw.getSceneElementsIncludingDeleted(), excalidraw.getAppState(), excalidraw.getFiles());
      }
      if (timer.current) {
        clearTimeout(timer.current);
        timer.current = null;
        void saveRef.current();
      }
      if (held) {
        if (held.elements.length > 0 || held.background !== null) applyRemoteRef.current(held.elements, held.background);
        if (held.version !== null) renderer.current?.known(held.version);
      }
      renderer.current?.strokeEnded();
    }, 0);
  }, [cancelStroke, changed]);
  liftRef.current = strokeEnded;

  // Posing a node: the tool picked, a press then a release on the canvas draw
  // its frame, as Excalidraw draws a rectangle (posedRect). A node is posed not
  // started, selected, its form focused.
  const pick = useCallback(() => {
    setPlacing(true);
    excalidraw?.setActiveTool({ type: "custom", customType: NODE_TOOL });
  }, [excalidraw]);
  const pose = useCallback(
    async ({ x, y, width, height }: { x: number; y: number; width: number; height: number }) => {
      if (!excalidraw) return;
      setPlacing(false);
      excalidraw.setActiveTool({ type: "selection" });
      let node: CanvasNode;
      try {
        node = await api.createNode(canvas.id, {});
      } catch (e) {
        onError(`The node could not be posed: ${e instanceof Error ? e.message : String(e)}`);
        return;
      }
      keepNode(node);
      setJustPosed((posed) => new Set(posed).add(node.id));
      const [element] = restoreElements(
        [
          {
            type: "embeddable",
            id: elementId(),
            x,
            y,
            width,
            height,
            link: nodeLink(node.id),
            strokeColor: "transparent",
            backgroundColor: "transparent",
            fillStyle: "solid",
            strokeWidth: 1,
            roughness: 0,
            roundness: null,
          } as never,
        ],
        null,
      );
      shown.current.set(element.id, node.id);
      seen.current.set(element.id, element as unknown as SeenElement);
      excalidraw.updateScene({
        elements: [...excalidraw.getSceneElementsIncludingDeleted(), element],
        appState: { selectedElementIds: { [element.id]: true } },
        captureUpdate: CaptureUpdateAction.IMMEDIATELY,
      });
    },
    [api, canvas.id, excalidraw, keepNode, onError],
  );
  // The press of the node tool: its frame follows the pointer until the release.
  const drawNode = useCallback(
    (from: { x: number; y: number }) => {
      const at = (e: PointerEvent) => {
        const state = apiRef.current?.getAppState();
        return state ? posedRect(from, viewportCoordsToSceneCoords(e, state)) : null;
      };
      const onMove = (e: PointerEvent) => {
        const state = apiRef.current?.getAppState();
        const rect = at(e);
        if (!state || !rect) return;
        const corner = sceneCoordsToViewportCoords({ sceneX: rect.x, sceneY: rect.y }, state);
        setDrawing({
          left: corner.x - state.offsetLeft,
          top: corner.y - state.offsetTop,
          width: rect.width * state.zoom.value,
          height: rect.height * state.zoom.value,
        });
      };
      const onUp = (e: PointerEvent) => {
        window.removeEventListener("pointermove", onMove);
        window.removeEventListener("pointerup", onUp);
        setDrawing(null);
        const rect = at(e);
        if (rect) void pose(rect);
      };
      window.addEventListener("pointermove", onMove);
      window.addEventListener("pointerup", onUp);
    },
    [pose],
  );

  // « Go to node »: the node centred in what the drawer leaves of the view,
  // selected, its terminal activated (the keys go to it).
  const goTo = useCallback(
    (id: string) => {
      const api = apiRef.current;
      const element = api?.getSceneElements().find((e) => nodeIdOf(e.link) === id);
      if (!api || !element) {
        onError("This node is no longer on the canvas.");
        return;
      }
      const state = api.getAppState();
      const view = { width: state.width, height: state.height, zoom: state.zoom.value };
      api.updateScene({
        appState: {
          ...centeredScroll(element, view, details ? DRAWER_WIDTH : 0),
          selectedElementIds: { [element.id]: true },
          activeEmbeddable: { element, state: "active" },
        },
        captureUpdate: CaptureUpdateAction.NEVER,
      });
      // Already active, Excalidraw changes nothing: the focus is given here.
      focusTerminal(id);
    },
    [details, focusTerminal, onError],
  );

  // What the nodes' cards do: through the daemon, the answer kept.
  const folders = canvas.machine_folder_refused === null;
  const defaultFolder = defaultFolderOf(project);
  const nodesContext = useMemo<NodesContext>(
    () => ({
      nodes,
      catalog,
      project,
      folders,
      defaultFolder,
      branches,
      runs,
      readScreen: (runId) => api.lastScreen(runId),
      ...rights,
      justPosed,
      fullScreen,
      toggleFullScreen: (id) => setFullScreen((current) => (current === id ? null : id)),
      details,
      showDetails: setDetails,
      start: async (id, values) => {
        const node = nodes.get(id);
        // What its form showed of its place is what it sends.
        const place = node && placeFormOf(node, project, folders, defaultFolder).kind;
        const started = await api.startNode(id, formToSend(values, place ?? "folder"));
        keepNode(started);
        return started;
      },
      rename: async (id, name) => {
        const renamed = await api.changeNode(id, { name });
        keepNode(renamed);
        return renamed;
      },
      terminate: async (id) => {
        const ended = await api.terminateNode(id);
        keepNode(ended);
        return ended;
      },
      relaunch: async (id) => {
        const relaunched = await api.relaunchNode(id);
        keepNode(relaunched);
        return relaunched;
      },
      resume: async (id, answer) => {
        const resumed = await api.resumeNode(id, answer);
        keepNode(resumed);
        return resumed;
      },
    }),
    [api, branches, catalog, defaultFolder, details, folders, fullScreen, justPosed, keepNode, nodes, project, rights, runs],
  );

  // The live connection, once the scene shows: the others' saves and
  // presence come in, this browser's pointer and selection go out.
  const presences = useRef(new Map<string, Presence>());
  const applyRemoteRef = useRef(applyRemote);
  applyRemoteRef.current = applyRemote;
  const onErrorRef = useRef(onError);
  onErrorRef.current = onError;
  const keepNodeRef = useRef(keepNode);
  keepNodeRef.current = keepNode;
  const loadNodesRef = useRef(loadNodes);
  loadNodesRef.current = loadNodes;
  useEffect(() => {
    if (!loaded || !excalidraw) return;
    const others = presences.current;
    let welcomed = false;
    const showOthers = () => excalidraw.updateScene({ collaborators: collaborators(others) });
    const live = new LiveLink(
      api.live(canvas.id),
      {
        welcome: (_session, readOnly, sentence) => {
          setLiveReadOnly(readOnly ? (sentence ?? GENERIC_REFUSAL) : null);
          setConnected(true);
          // Back after a drop: what the nodes did meanwhile.
          if (welcomed) loadNodesRef.current();
          welcomed = true;
        },
        node: (node) => keepNodeRef.current(node),
        // During a Trait en cours they wait for its lift.
        scene: (scene) => {
          if (gate.current.receive(scene.elements, scene.background, scene.scene_version)) return;
          applyRemoteRef.current(scene.elements, scene.background);
          renderer.current?.known(scene.scene_version);
        },
        elements: (elements, background, version) => {
          if (gate.current.receive(elements, background, version)) return;
          applyRemoteRef.current(elements, background);
          if (Number.isFinite(version)) renderer.current?.known(version);
        },
        presence: (presence) => {
          others.set(presence.session, presence);
          showOthers();
        },
        left: (session) => {
          others.delete(session);
          showOthers();
        },
        down: () => {
          setConnected(false);
          others.clear();
          showOthers();
        },
      },
      loaded.sceneVersion,
    );
    link.current = live;
    return () => {
      link.current = null;
      live.close();
      others.clear();
    };
  }, [api, canvas.id, excalidraw, loaded]);

  // Leaving the Canvas (another one, the Trash, closing the page) saves what
  // is still waiting, a stroke under way included; so does leaving the page
  // (reload, tab closed or hidden), with a request that outlives it, and the
  // image of the scene follows.
  const saveRef = useRef(save);
  saveRef.current = save;
  useEffect(() => {
    const now = (leaving: boolean) => {
      if (timer.current) clearTimeout(timer.current);
      timer.current = null;
      return saveRef.current({ leaving, force: true });
    };
    const away = () => void now(true).finally(() => renderer.current?.flush());
    const onHide = () => {
      if (document.visibilityState === "hidden") away();
    };
    const onPageHide = away;
    document.addEventListener("visibilitychange", onHide);
    window.addEventListener("pagehide", onPageHide);
    const unregister = registerFlush(canvas.id, () => now(false));
    return () => {
      document.removeEventListener("visibilitychange", onHide);
      window.removeEventListener("pagehide", onPageHide);
      window.removeEventListener("pointercancel", cancelStroke, { capture: true });
      if (guardTimer.current) clearTimeout(guardTimer.current);
      guardTimer.current = null;
      unregister();
      void now(false);
    };
  }, [canvas.id, cancelStroke]);

  // Out of the core's UI scale (a CSS `zoom` on its root): Excalidraw maps a
  // pointer to the scene from screen pixels, and under a zoom it would put a
  // shape, a node, or the click that activates a node's terminal, away from
  // the pointer. Excalidraw has its own zoom.
  useEffect(() => {
    if (!root) return;
    const unzoom = () => {
      const zoom = (root.parentElement as (HTMLElement & { currentCSSZoom?: number }) | null)?.currentCSSZoom ?? 1;
      root.style.zoom = zoom && zoom !== 1 ? String(1 / zoom) : "";
    };
    unzoom();
    window.addEventListener("resize", unzoom);
    const observer = new MutationObserver(unzoom);
    observer.observe(document.documentElement, { attributes: true, attributeFilter: ["style", "class"] });
    return () => {
      window.removeEventListener("resize", unzoom);
      observer.disconnect();
    };
  }, [root]);

  // Excalidraw's container never scrolls: a focus inside a node partly out
  // of view (its form, its terminal) would scroll it, the whole UI shifted
  // with the scene.
  useEffect(() => {
    const container = root?.querySelector<HTMLElement>(".excalidraw-container");
    if (!container) return;
    const back = () => {
      if (container.scrollTop !== 0 || container.scrollLeft !== 0) container.scrollTo(0, 0);
    };
    container.addEventListener("scroll", back);
    return () => container.removeEventListener("scroll", back);
  }, [root, excalidraw]);

  // When and how the last pointer went down on the board: what tells a click
  // that activates a node's terminal (Excalidraw's pointer state has neither).
  const pressed = useRef({ at: 0, modifiers: false, down: false });
  useEffect(() => {
    if (!root) return;
    const down = (e: PointerEvent) => {
      pressed.current = { at: e.timeStamp, modifiers: e.altKey || e.shiftKey || e.metaKey || e.ctrlKey, down: true };
    };
    const up = () => {
      pressed.current.down = false;
    };
    root.addEventListener("pointerdown", down, true);
    window.addEventListener("pointerup", up, true);
    return () => {
      root.removeEventListener("pointerdown", down, true);
      window.removeEventListener("pointerup", up, true);
    };
  }, [root]);

  // Its dialogs: no link out of PDO, the focus kept (Escape closes them).
  useEffect(() => tameDialogs(document), []);

  // « Latency measures » on: each Trait en cours drawn here is measured,
  // closed at its lift (latencyProbe.ts).
  useEffect(() => {
    if (!measuring || !root) return;
    const current = startLatencyProbe(root, {
      freehand: () => apiRef.current?.getAppState().activeTool.type === "freedraw",
      strokeElement: () => {
        const drawn = apiRef.current?.getAppState().newElement;
        return drawn?.type === "freedraw" ? drawn.id : null;
      },
      pointsOf: (id) => {
        const element = apiRef.current?.getSceneElementsIncludingDeleted().find((e) => e.id === id);
        return element && !element.isDeleted && element.type === "freedraw" ? element.points.length : null;
      },
      context: () => ({
        ui: root.querySelector(".excalidraw.excalidraw--mobile") ? "tablet" : "desktop",
        ink: lowLatencyInk.current ? "low-latency" : "default",
        width: window.innerWidth,
        height: window.innerHeight,
        ratio: window.devicePixelRatio || 1,
      }),
    });
    probe.current = current;
    return () => {
      current.stop();
      if (probe.current === current) probe.current = null;
    };
  }, [measuring, root]);

  // The ink of who may draw (CAN-17): every sample of the stroke, and the
  // low-latency canvas and the predicted tip when « Low-latency ink » applies. A pen pressed here
  // turns it on by default (« auto ») from this very stroke: the press is
  // heard before Excalidraw's, which creates the stroke's canvas.
  useEffect(() => {
    if (readOnly || !root) return;
    const remove = installInk(window, {
      desynchronized: () => lowLatencyInk.current,
      predicted: () => lowLatencyInk.current,
      drawn: () => probe.current?.drawn(),
    });
    const onDown = (e: PointerEvent) => {
      if (e.pointerType !== "pen") return;
      detectPen();
      lowLatencyInk.current = readSetting("lowLatencyInk") ?? true;
    };
    root.addEventListener("pointerdown", onDown, true);
    return () => {
      remove();
      root.removeEventListener("pointerdown", onDown, true);
    };
  }, [readOnly, root]);

  // Whether Excalidraw is still there: once gone, its scene is empty.
  const mounted = useRef(true);
  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);

  // The image of the scene, drawn by a browser that may draw: the one that
  // saves. A Canvas opened without an image of its last version gets one.
  useEffect(() => {
    if (!loaded || readOnly) return;
    const current = new SceneRenderer({
      produce: async () => {
        const started = performance.now();
        try {
          return await produceImage();
        } finally {
          probe.current?.work("image", started);
        }
      },
      send: (version, image) => api.putRender(canvas.id, version, image.x, image.y, image.svg),
      onError: (message) => console.warn(`canvas: the image of the scene could not be sent: ${message}`),
    });
    /** The image of the scene, an SVG, and where it starts in the scene. */
    async function produceImage() {
      const excalidraw = apiRef.current;
      const scene = sceneToDraw(
        latest.current,
        mounted.current && excalidraw
          ? () => ({
              elements: excalidraw.getSceneElements(),
              files: excalidraw.getFiles(),
              background: excalidraw.getAppState().viewBackgroundColor,
            })
          : null,
      );
      if (!scene) return null;
      const elements = forImage(scene.elements, names.current);
      const origin = imageOrigin(getCommonBounds(elements), IMAGE_PADDING);
      if (!origin) return null;
      const svg = await exportToSvg({
        elements,
        files: scene.files,
        exportPadding: IMAGE_PADDING,
        // The daemon has the fonts: no subsetting at each save.
        skipInliningFonts: true,
        // Light, at its size, without the scene inside.
        appState: {
          viewBackgroundColor: scene.background,
          exportBackground: true,
          exportWithDarkMode: false,
          exportScale: 1,
          exportEmbedScene: false,
        },
      });
      return { svg: svg.outerHTML, ...origin };
    }
    renderer.current = current;
    current.known(loaded.sceneVersion);
    if (loaded.renderVersion === null || loaded.renderVersion < loaded.sceneVersion) {
      current.sceneSaved(loaded.sceneVersion);
    }
    return () => {
      // Leaving: the last save (started by the cleanup above) and its image
      // still go, from the scene this board held.
      void Promise.resolve(saving.current)
        .catch(() => {})
        .then(() => current.flush())
        .finally(() => {
          current.dispose();
          if (renderer.current === current) renderer.current = null;
        });
    };
  }, [api, canvas.id, loaded, readOnly]);
  // The names of the nodes are on the image, not in the scene (F8 of CAN-5): a
  // node renamed, here or elsewhere, draws the image again. Opened, a Canvas
  // with nodes draws it once too: a node may have been renamed while no
  // browser had it open.
  const drawnNames = useRef<ReadonlyMap<string, string> | null>(null);
  useEffect(() => {
    if (!loaded || readOnly || !nodesLoaded) return;
    const now = new Map([...nodes.values()].map((n) => [n.id, n.name]));
    const before = drawnNames.current;
    drawnNames.current = now;
    const renamed = before
      ? [...now].some(([id, name]) => before.has(id) && before.get(id) !== name)
      : now.size > 0;
    if (renamed) renderer.current?.redraw();
  }, [loaded, readOnly, nodesLoaded, nodes]);

  // « Send to node… »: the selection, when it holds more than nodes, and its
  // image (a PNG, light, nodes drawn as their frame).
  const sendable = useCallback(() => {
    const excalidraw = apiRef.current;
    return !!excalidraw && canSend(excalidraw.getSceneElements(), excalidraw.getAppState().selectedElementIds);
  }, []);
  const openSend = useCallback(() => {
    const excalidraw = apiRef.current;
    if (!excalidraw) return;
    const appState = excalidraw.getAppState();
    const elements = excalidraw.getSceneElements();
    if (!canSend(elements, appState.selectedElementIds)) return;
    // Out of Excalidraw's context menu, if it was open.
    excalidraw.updateScene({ appState: { contextMenu: null } as never });
    const shown = forImage(selectionToSend(elements, appState.selectedElementIds), names.current);
    setSending({
      count: elements.filter((e) => appState.selectedElementIds[e.id]).length,
      image: exportToBlob({
        elements: shown,
        files: excalidraw.getFiles(),
        mimeType: "image/png",
        exportPadding: SEND_PADDING,
        appState: {
          viewBackgroundColor: appState.viewBackgroundColor,
          exportBackground: true,
          exportWithDarkMode: false,
          exportScale: 1,
        },
      }),
    });
  }, []);
  const closeSend = useCallback(() => setSending(null), []);
  const menuSlot = useContextMenuSlot(root, sendable);

  // Ctrl+Shift+Enter on the board, not in a node's terminal or form.
  useEffect(() => {
    if (!root) return;
    const onKey = (e: KeyboardEvent) => {
      if (!isSendShortcut(e)) return;
      const target = e.target as HTMLElement | null;
      const onBoard = !target || target === document.body || root.contains(target);
      if (!onBoard || target?.closest?.("[data-node], input, textarea, [contenteditable='true']")) return;
      if (!sendable()) return;
      e.preventDefault();
      e.stopPropagation();
      openSend();
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [root, sendable, openSend]);

  // « Go to node »: its Canvas opened, the node centred and its terminal
  // active (`onChange` focuses it). On this board as soon as it holds the
  // node: asked from here, or before this Canvas opened.
  // The toast outlives this board: the page opens the node's Canvas, whichever is open by then.
  const goToTarget = useCallback(
    (target: SendTarget) => {
      requestNodeFocus(target.canvas_id, target.id);
      onOpenCanvas?.(target.canvas_id);
    },
    [onOpenCanvas],
  );
  useEffect(() => {
    if (!loaded || !excalidraw) return;
    let timer: ReturnType<typeof setTimeout> | null = null;
    const centre = (nodeId: string, tries: number) => {
      const element = excalidraw.getSceneElements().find((e) => e.link === nodeLink(nodeId));
      if (!element) {
        // The scene may still be settling: a few more tries; a node posed by
        // the CLI has no place until a browser puts it.
        if (tries > 0) timer = setTimeout(() => centre(nodeId, tries - 1), 200);
        else onErrorRef.current("This node has no place on the canvas yet: it was posed from the CLI.");
        return;
      }
      excalidraw.scrollToContent(element, { animate: true, duration: 300 });
      excalidraw.updateScene({
        appState: { selectedElementIds: { [element.id]: true }, activeEmbeddable: { element, state: "active" } },
      });
    };
    const take = () => {
      const nodeId = takeNodeFocus(canvas.id);
      // After Excalidraw's own first scroll (`scrollToContent` of the initial data).
      if (nodeId) timer = setTimeout(() => centre(nodeId, 10), 100);
    };
    take();
    const stop = onNodeFocus(take);
    return () => {
      stop();
      if (timer) clearTimeout(timer);
    };
  }, [canvas.id, excalidraw, loaded]);

  const initialData = useMemo(
    () =>
      loaded && {
        elements: loaded.elements as never,
        files: loaded.files,
        appState: loaded.background ? { viewBackgroundColor: loaded.background } : {},
        // Centred on the content at its zoom (`fitToContent` gives a NaN zoom).
        scrollToContent: true,
      },
    [loaded],
  );

  if (failed) {
    return (
      <div className="flex flex-1 items-center justify-center text-md text-st-failed" role="alert">
        The canvas could not load: {failed}
      </div>
    );
  }
  if (!initialData) {
    return (
      <div className="flex flex-1 items-center justify-center text-sm text-text-3">
        Loading the canvas…
      </div>
    );
  }
  return (
    <NodesContext.Provider value={nodesContext}>
    <div
      ref={setRoot}
      className="pdo-canvas-board relative min-h-0 min-w-0 flex-1"
      // What the drawer hides at the right: the full screen stops before it.
      style={details ? ({ "--pdo-canvas-drawer-width": `${DRAWER_WIDTH}px` } as CSSProperties) : undefined}
      data-testid="canvas-board"
    >
      <NodeTools slot={toolbarSlot} placing={placing} onPick={pick} />
      <SendMenuItem slot={menuSlot} onSend={openSend} />
      {drawing && (
        <div
          className="pointer-events-none absolute z-[3] rounded border border-dashed border-primary bg-primary/5"
          style={drawing}
          data-testid="canvas-node-drawing"
        />
      )}
      {sending && (
        <SendToNode api={api} canvasId={canvas.id} selection={sending} onGoTo={goToTarget} onClose={closeSend} />
      )}
      <Excalidraw
        excalidrawAPI={(a) => {
          apiRef.current = a;
          setExcalidraw(a);
        }}
        initialData={initialData}
        onChange={onChange}
        isCollaborating={connected}
        onPointerUpdate={({ pointer, button }) => link.current?.pointer(pointer, button)}
        renderTopRightUI={() => (readOnlyWhy ? <ReadOnlyPill why={readOnlyWhy} /> : null)}
        theme={theme}
        name={canvas.name}
        viewModeEnabled={readOnly}
        // The board fills the page: its keys (Space to pan, the tools'
        // shortcuts) work before a first click in it, as on excalidraw.com.
        // Excalidraw leaves the keys typed in an input, a terminal included.
        handleKeyboardGlobally
        aiEnabled={false}
        // The nodes are the only embeddables shown: nothing from outside PDO.
        validateEmbeddable={(url) => nodeIdOf(url) !== null}
        renderEmbeddable={(element, appState) => {
          const id = nodeIdOf(element.link);
          if (!id) return null;
          // A copy waiting for its own node shows none (never the session it copies).
          if (shown.current.get(element.id) !== id) return <CopyingNode />;
          const zoom = appState.zoom.value;
          return <NodeCard nodeId={id} view={{ zoom, compact: isCompact(zoom), onScreen: onScreen(element, appState) }} />;
        }}
        // Alt+drag leaves the duplicate where the node was and moves the
        // node: the one left keeps its session, the one moved is the copy.
        onDuplicate={(next, prev) => {
          if (!pressed.current.down) return;
          const before = new Set(prev.map((e) => e.id));
          for (const e of next) {
            const id = !before.has(e.id) && isNodeElement(e) ? nodeIdOf(e.link) : null;
            const moved = id ? prev.find((p) => p.link === e.link && shown.current.get(p.id) === id) : undefined;
            if (!id || !moved) continue;
            shown.current.set(e.id, id);
            seen.current.set(e.id, e as unknown as SeenElement);
            shown.current.delete(moved.id);
          }
        }}
        onPointerDown={(tool, state) => {
          if (tool.type === "freedraw") strokeStarted();
          if (placingRef.current && tool.type === "custom" && tool.customType === NODE_TOOL) {
            drawNode({ x: state.origin.x, y: state.origin.y });
          }
        }}
        // A short click anywhere in a node's body activates its terminal,
        // selected or not: Excalidraw only does it in the central third, and
        // its own activation there stays (the early return below keeps it a
        // no-op). A short click on a resize handle stays inert.
        onPointerUp={(tool, state) => {
          strokeEnded();
          const api = apiRef.current;
          if (!api || tool.type !== "selection") return;
          const selected = api.getSceneElements().filter((e) => api.getAppState().selectedElementIds[e.id]);
          const element = state.hit.element ?? (selected.length === 1 ? selected[0] : null);
          const click = {
            element,
            at: state.origin,
            dragged: state.drag.hasOccurred,
            ms: performance.now() - pressed.current.at,
            modifiers: pressed.current.modifiers,
            resizing: Boolean(state.resize.handleType),
          };
          if (!element || !activatedByClick(click)) return;
          const active = api.getAppState().activeEmbeddable;
          if (active?.element.id === element.id && active.state === "active") return;
          api.updateScene({
            appState: { activeEmbeddable: { element, state: "active" }, selectedElementIds: { [element.id]: true } },
          });
        }}
        UIOptions={{
          canvasActions: {
            toggleTheme: false,
            saveToActiveFile: false,
            loadScene: !readOnly,
            clearCanvas: !readOnly,
            changeViewBackgroundColor: !readOnly,
            export: { saveFileToDisk: true },
            saveAsImage: true,
          },
        }}
      >
        <MainMenu>
          {!readOnly && <MainMenu.DefaultItems.LoadScene />}
          <MainMenu.DefaultItems.Export />
          <MainMenu.DefaultItems.SaveAsImage />
          <MainMenu.DefaultItems.SearchMenu />
          <MainMenu.DefaultItems.Help />
          {!readOnly && <MainMenu.DefaultItems.ClearCanvas />}
          <MainMenu.Separator />
          <BrowserSettingsItems Group={MainMenu.Group} Item={MainMenu.ItemCustom} readOnly={readOnly} />
          {!readOnly && <MainMenu.Separator />}
          {!readOnly && <MainMenu.DefaultItems.ChangeCanvasBackground />}
        </MainMenu>
        {measuring && <LatencyDock />}
      </Excalidraw>
      {fullScreen && <NodeFullScreen nodeId={fullScreen} onLeave={() => setFullScreen(null)} />}
      {details && (
        <NodeDrawer nodeId={details} canvasName={canvas.name} onClose={closeDetails} onGoTo={goTo} onFullScreen={setFullScreen} />
      )}
      {confirming && (
        <ConfirmDeleteNodes
          asked={confirming}
          nodes={nodes}
          onConfirm={() => void deleteConfirmed(confirming)}
          onClose={() => setConfirming(null)}
        />
      )}
    </div>
    </NodesContext.Provider>
  );
}

/** « Read only », and in its tooltip why the board does not draw: the sentence of the refusal. */
function ReadOnlyPill({ why }: { why: string }) {
  return (
    <Tooltip label="Read only" description={why}>
      <div
        className="flex max-w-[220px] items-center gap-2 rounded-lg border border-line-strong bg-surface-2 px-3 py-1.5 text-sm text-text-2"
        tabIndex={0}
        aria-label={`Read only. ${why}`}
        data-testid="canvas-read-only"
      >
        <Lock size={12} className="shrink-0 text-text-3" />
        <span>Read only</span>
      </div>
    </Tooltip>
  );
}

/**
 * Where the pill of the Mesures de latence sits: right of the zoom and undo
 * islands in Excalidraw's desktop interface (its footer), above the bottom
 * bar in its mobile one (the Interface tablette); under Excalidraw's menus in
 * both.
 */
function LatencyDock() {
  const device = useDevice();
  if (!device.editor.isMobile) {
    // Anchored at the footer's bottom edge: the history unfolds upwards,
    // over the board, and leaves Excalidraw's islands where they are.
    return (
      <Footer>
        <div className="relative ml-2 min-w-0 flex-1" data-testid="latency-dock">
          <div className="absolute bottom-0 left-0 max-w-full">
            <LatencyPanel />
          </div>
        </div>
      </Footer>
    );
  }
  return <MobileLatencyDock />;
}

/** The pill above Excalidraw's bottom bar, at its left edge, as high as the bar is. */
function MobileLatencyDock() {
  const ref = useRef<HTMLDivElement>(null);
  const [place, setPlace] = useState<CSSProperties | null>(null);
  useLayoutEffect(() => {
    const container = ref.current?.closest<HTMLElement>(".excalidraw");
    const bar = container?.querySelector<HTMLElement>(".App-bottom-bar > .Island");
    if (!container || !bar) return;
    const measure = () => {
      const box = container.getBoundingClientRect();
      const island = bar.getBoundingClientRect();
      setPlace({ left: island.left - box.left, right: box.right - island.right, bottom: box.bottom - island.top + 8 });
    };
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(bar);
    observer.observe(container);
    return () => observer.disconnect();
  }, []);
  return (
    <div
      ref={ref}
      className="pdo-latency-dock pointer-events-none absolute z-[4] flex"
      style={place ?? { visibility: "hidden" }}
      data-testid="latency-dock"
    >
      <div className="pointer-events-auto min-w-0 max-w-full">
        <LatencyPanel />
      </div>
    </div>
  );
}

/** An Element pasted or duplicated, while its own node is being posed. */
function CopyingNode() {
  return (
    <div
      className="flex h-full w-full items-center justify-center rounded border border-dashed border-line-strong bg-surface-0 text-sm text-text-3"
      data-testid="node-copying"
    >
      Copying the node…
    </div>
  );
}
