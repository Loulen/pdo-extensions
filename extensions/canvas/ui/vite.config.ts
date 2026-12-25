// The UI bundle of canvas: an ES module, `canvas.js`, the chunks it loads on
// demand (`chunks/`, Excalidraw), and Excalidraw's fonts (`fonts/`), which the
// crate embeds (extensions/canvas/build.rs) and serves under /ext/canvas/ui/.
// React is not in it, nor the core's shared module `@pdo/extension-ui`: the
// bundle imports them by bare specifier, and the core's import map resolves
// them to the front's (ADR-0081 of the core, D11, #32).
import { cpSync, existsSync, readdirSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { defineConfig, type Plugin } from "vitest/config";
import react from "@vitejs/plugin-react";
import tailwindcss from "@tailwindcss/vite";
import { INK_HOOK } from "./src/inkHook.ts";
import { holdsBreakpoint, patchTabletInterface } from "./patches/tabletInterface.ts";

const shim = (file: string) => fileURLToPath(new URL(`./src/shims/${file}`, import.meta.url));

// The core's shared module: never embedded (the core's import map resolves
// it); under Vitest, its test double.
const SHARED_MODULE = "@pdo/extension-ui";

/** What the core's import map gives the bundle. */
const EXTERNAL = ["react", "react-dom", "react/jsx-runtime", "react-dom/client", SHARED_MODULE];

const OUT_DIR = process.env.CANVAS_UI_OUT_DIR ?? "dist";

/** Where Excalidraw's fonts are, in its package. */
const FONTS = fileURLToPath(new URL("./node_modules/@excalidraw/excalidraw/dist/prod/fonts", import.meta.url));

/**
 * Excalidraw's fonts, served by the daemon (`EXCALIDRAW_ASSET_PATH`) rather
 * than fetched from a CDN. Without Xiaolai (13 MB of CJK handwriting): a
 * Chinese, Japanese or Korean text falls back to the system's font.
 */
function excalidrawFonts(): Plugin {
  return {
    name: "canvas-excalidraw-fonts",
    apply: "build",
    closeBundle() {
      if (!existsSync(FONTS)) throw new Error(`no Excalidraw fonts in ${FONTS}`);
      for (const family of readdirSync(FONTS)) {
        if (family === "Xiaolai") continue;
        cpSync(join(FONTS, family), join(OUT_DIR, "fonts", family), { recursive: true });
      }
    },
  };
}

/**
 * Excalidraw falls back to esm.sh for a font it cannot load from its asset
 * path: point that fallback at the daemon too, so that nothing leaves PDO (a
 * missing font answers 404 there).
 */
function noCdnFallback(): Plugin {
  return {
    name: "canvas-no-cdn-fallback",
    apply: "build",
    transform(code, id) {
      if (!id.includes("@excalidraw/excalidraw") || !code.includes("https://esm.sh/")) return null;
      return {
        code: code.replaceAll("`https://esm.sh/", '`${location.origin}/ext/canvas/ui/fallback/'),
        map: null,
      };
    },
  };
}

/** The scheme of a node's link (src/nodes.ts). */
const NODE_LINK = "pdo-canvas-node:";

/**
 * Excalidraw draws a link icon on every element that has a link, an
 * embeddable included, and has no option to skip it: a node's Element (whose
 * link names the node, design of CAN-1) gets none. The build fails if
 * Excalidraw's `renderLinkIcon` is no longer where this looks for it.
 */
function noLinkIconOnNodes(): Plugin {
  // `regularLink: null, elementLink: null }; var renderLinkIcon = (element, …) => { if (element.link &&`
  const pattern =
    /(regularLink:\s*null,\s*elementLink:\s*null\s*\}[;,]?\s*(?:var\s+)?[\w$]+\s*=\s*\(\s*([\w$]+)\s*,[^)]*\)\s*=>\s*\{\s*if\s*\(\s*)\2\.link\s*&&/;
  let patched = false;
  return {
    name: "canvas-no-link-icon-on-nodes",
    apply: "build",
    transform(code, id) {
      if (!id.includes("@excalidraw/excalidraw") || !code.includes("regularLink")) return null;
      const match = pattern.exec(code);
      if (!match) return null;
      patched = true;
      const element = match[2];
      return {
        code: code.replace(pattern, `$1${element}.link&&!String(${element}.link).startsWith(${JSON.stringify(NODE_LINK)})&&`),
        map: null,
      };
    },
    buildEnd(error) {
      if (!error && !patched) throw new Error("Excalidraw's renderLinkIcon was not found: a node would show a link icon");
    },
  };
}

/** The hook the board puts on `window` for the ink patches (src/inkHook.ts). */
const INK = `globalThis.${INK_HOOK}`;

/**
 * An Excalidraw patch (ADR-0012): `apply` rewrites the code of a module of
 * Excalidraw where it finds its pattern (`null` elsewhere), and the build
 * fails if no module had it, saying what would be lost.
 */
export interface ExcalidrawPatch {
  name: string;
  apply(code: string): string | null;
  missing: string;
}

export function patchPlugin(patch: ExcalidrawPatch): Plugin {
  let patched = false;
  return {
    name: patch.name,
    apply: "build",
    transform(code, id) {
      if (!id.includes("@excalidraw/excalidraw")) return null;
      const next = patch.apply(code);
      if (next === null) return null;
      patched = true;
      return { code: next, map: null };
    },
    buildEnd(error) {
      if (!error && !patched) throw new Error(patch.missing);
    },
  };
}

/**
 * Points regroupés (CAN-17): on a move of the freehand tool, every sample
 * the browser grouped since the last move handled, with its pressure, is
 * appended in one mutation (`coalesced` of the hook), instead of one point.
 * Without the hook, or when it answers `undefined`, Excalidraw's own code.
 */
export const coalescedSamples: ExcalidrawPatch = {
  name: "canvas-coalesced-samples",
  // `if(p.type==="freedraw"){let u=p.points,h=n.x-p.x,f=n.y-p.y,b=…;if(!(…)){let T=p.simulatePressure?p.pressures:[...p.pressures,r.pressure];P(p,{points:[...u,z(h,f)],pressures:T},!1),this.setState({newElement:p})}}`
  apply(code) {
    const pattern =
      /if\(([\w$]+)\.type==="freedraw"\)\{(let ([\w$]+)=\1\.points,([\w$]+)=([\w$]+)\.x-\1\.x,([\w$]+)=\5\.y-\1\.y,([\w$]+)=\3\.length>0&&\3\[\3\.length-1\];if\(!\(\7&&\7\[0\]===\4&&\7\[1\]===\6\)\)\{let ([\w$]+)=\1\.simulatePressure\?\1\.pressures:\[\.\.\.\1\.pressures,([\w$]+)\.pressure\];([\w$]+)\(\1,\{points:\[\.\.\.\3,[\w$]+\(\4,\6\)\],pressures:\8\},!1\),this\.setState\(\{newElement:\1\}\)\})\}/;
    const match = pattern.exec(code);
    if (!match) return null;
    const [, element, original, , , at, , , , event, mutate] = match;
    return code.replace(
      pattern,
      () =>
        `if(${element}.type==="freedraw"){let pdoInk=${INK}?.coalesced?.(${event},${at},this.state.zoom.value,${element});` +
        `if(pdoInk!==void 0){pdoInk&&(${mutate}(${element},pdoInk,!1),this.setState({newElement:${element}}))}else{${original}}}`,
    );
  },
  missing: "Excalidraw's freehand move was not found: a stroke would keep one sample per move (CAN-17)",
};

/**
 * The canvas of the Trait en cours (CAN-17, CAN-14 follow-up), drawn by
 * Excalidraw's `_renderNewElementScene` on each render while a stroke is
 * under way. Rewritten so that:
 * - it takes a `desynchronized` 2D context, before Excalidraw asks it the
 *   default one, when the hook says so (« Low-latency ink »);
 * - once cleared it is not cleared again on each render (it stays mounted
 *   between strokes, `keptStrokeCanvas`);
 * - its state is restored after each drawing (Excalidraw saves it and never
 *   restores it: harmless on a canvas thrown away at the lift, a growing
 *   stack on a kept one);
 * - each drawing of a stroke is told to the hook (`drawn`): the first one is
 *   the stroke's first ink (Mesures de latence).
 * Without the hook: Excalidraw's drawing, the state restored.
 */
export const desynchronizedInk: ExcalidrawPatch = {
  name: "canvas-desynchronized-ink",
  // `=({canvas:e,rc:o,newElement:t,elementsMap:r,allElementsMap:n,scale:i,appState:a,renderConfig:l})=>{if(e){let[s,c]=Cs(e,i),m=Is({canvas:e,scale:i,normalizedWidth:s,normalizedHeight:c});m.save(),m.scale(a.zoom.value,a.zoom.value),t&&t.type!=="selection"?dE(t,r,n,o,m,l,a):m.clearRect(0,0,s,c)}}`
  apply(code) {
    const pattern =
      /=\(\{canvas:([\w$]+),rc:([\w$]+),newElement:([\w$]+),elementsMap:([\w$]+),allElementsMap:([\w$]+),scale:([\w$]+),appState:([\w$]+),renderConfig:([\w$]+)\}\)=>\{if\(\1\)\{let\[([\w$]+),([\w$]+)\]=([\w$]+)\(\1,\6\),([\w$]+)=([\w$]+)\(\{canvas:\1,scale:\6,normalizedWidth:\9,normalizedHeight:\10\}\);\12\.save\(\),\12\.scale\(\7\.zoom\.value,\7\.zoom\.value\),\3&&\3\.type!=="selection"\?([\w$]+)\(\3,\4,\5,\2,\12,\8,\7\):\12\.clearRect\(0,0,\9,\10\)\}\}/;
    const match = pattern.exec(code);
    if (!match) return null;
    const [, canvas, rc, element, map, all, scale, state, config, width, height, size, context, bootstrap, render] = match;
    return code.replace(
      pattern,
      () =>
        `=({canvas:${canvas},rc:${rc},newElement:${element},elementsMap:${map},allElementsMap:${all},scale:${scale},appState:${state},renderConfig:${config}})=>{if(${canvas}){` +
        `let pdoInk=${INK},pdoDraw=!!${element}&&${element}.type!=="selection";if(!pdoDraw&&${canvas}.pdoCleared)return;` +
        `pdoInk?.desynchronized&&${canvas}.getContext("2d",{desynchronized:!0});` +
        `let[${width},${height}]=${size}(${canvas},${scale}),${context}=${bootstrap}({canvas:${canvas},scale:${scale},normalizedWidth:${width},normalizedHeight:${height}});` +
        `${context}.save(),${context}.scale(${state}.zoom.value,${state}.zoom.value),pdoDraw?${render}(${element},${map},${all},${rc},${context},${config},${state}):${context}.clearRect(0,0,${width},${height}),${context}.restore();` +
        `${canvas}.pdoCleared=!pdoDraw;pdoDraw&&pdoInk?.drawn?.()}}`,
    );
  },
  missing: "Excalidraw's canvas of the stroke in progress was not found: « Low-latency ink » would do nothing (CAN-17)",
};

/**
 * The canvas of the Trait en cours kept between strokes (CAN-14 follow-up):
 * Excalidraw mounts it when a stroke starts and drops it at the lift, so each
 * press allocates a canvas the size of the window (at the screen's pixel
 * ratio) and its context, before the first ink. With the hook it stays
 * mounted; its `key` (the hook's `canvasKey`) gives a new one when the ink
 * changes, a context's options being fixed once it is created.
 */
export const keptStrokeCanvas: ExcalidrawPatch = {
  name: "canvas-kept-stroke-canvas",
  // `this.state.newElement&&Ie(dT,{appState:this.state,scale:window.devicePixelRatio,rc:this.rc,elementsMap:`
  apply(code) {
    const pattern = /this\.state\.newElement&&([\w$]+)\(([\w$]+),\{(appState:this\.state,scale:window\.devicePixelRatio,rc:this\.rc,elementsMap:)/;
    if (!pattern.test(code)) return null;
    return code.replace(pattern, (_, jsx, component, props) => `(this.state.newElement||${INK})&&${jsx}(${component},{key:${INK}?.canvasKey,${props}`);
  },
  missing: "Excalidraw's mount of the canvas of the stroke in progress was not found: each stroke would create its canvas again",
};

/**
 * The Interface tablette (CAN-18, ADR-0012): Excalidraw's mobile breakpoint
 * behind the board's flag, computed again on a `resize`
 * (patches/tabletInterface.ts). The build fails if Excalidraw's breakpoint or
 * its `onResize` changed shape.
 */
function tabletInterface(): Plugin {
  let patched = false;
  return {
    name: "canvas-tablet-interface",
    apply: "build",
    transform(code, id) {
      if (!id.includes("@excalidraw/excalidraw") || !holdsBreakpoint(code)) return null;
      const next = patchTabletInterface(code);
      if (next === null) return null;
      patched = true;
      return { code: next, map: null };
    },
    buildEnd(error) {
      if (!error && !patched) {
        throw new Error("Excalidraw's isMobileBreakpoint or onResize was not found: « Tablet interface » would do nothing");
      }
    },
  };
}

/**
 * `react-dom`, through a shim that adds what the core's shared module lacks
 * (`unstable_batchedUpdates`, imported by name by Excalidraw); the shim itself
 * imports the shared module.
 */
function sharedReactDom(): Plugin {
  const reactDom = shim("react-dom.ts");
  return {
    name: "canvas-shared-react-dom",
    apply: "build",
    enforce: "pre",
    resolveId(id, importer) {
      if (id === "react-dom" && importer !== reactDom) return reactDom;
      return null;
    },
  };
}

export default defineConfig(({ command }) => ({
  plugins: [sharedReactDom(), react(), tailwindcss(), excalidrawFonts(), noCdnFallback(), noLinkIconOnNodes(), tabletInterface(), patchPlugin(coalescedSamples), patchPlugin(desynchronizedInk), patchPlugin(keptStrokeCanvas)],
  resolve: {
    // CommonJS packages that would `require("react")` in the browser.
    alias: [
      { find: /^use-sync-external-store\/(shim\/)?with-selector(\.js)?$/, replacement: shim("with-selector.ts") },
      { find: /^use-sync-external-store\/shim(\/index\.js)?$/, replacement: shim("use-sync-external-store-shim.ts") },
    ],
  },
  // The bundle runs in the browser, without `process`: the packages that read
  // NODE_ENV take their production branch. Not under Vitest, which tests with
  // React's development build (`act`).
  define: command === "build" ? { "process.env.NODE_ENV": JSON.stringify("production") } : {},
  build: {
    // build.rs sets CANVAS_UI_OUT_DIR to a folder of cargo's OUT_DIR: a cargo
    // build never writes into the source tree.
    outDir: OUT_DIR,
    emptyOutDir: true,
    lib: { entry: "src/index.tsx", formats: ["es"], fileName: () => "canvas.js" },
    rollupOptions: {
      // `react-dom` is external only from its shim (`sharedReactDom`).
      external: (id, importer) =>
        EXTERNAL.includes(id) && (id !== "react-dom" || importer === shim("react-dom.ts")),
      // Imported by a path relative to canvas.js: /ext/canvas/ui/chunks/….
      output: { chunkFileNames: "chunks/[name]-[hash].js", minify: true },
    },
    cssCodeSplit: false,
    minify: true,
  },
  test: {
    environment: "jsdom",
    globals: true,
    setupFiles: ["./src/test/setup.ts"],
    alias: { [SHARED_MODULE]: fileURLToPath(new URL("./src/test/extensionUi.tsx", import.meta.url)) },
    css: false,
    testTimeout: 30_000,
  },
}));
