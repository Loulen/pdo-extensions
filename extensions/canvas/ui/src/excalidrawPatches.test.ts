// @vitest-environment node
// The ink patches of Excalidraw (CAN-17, ADR-0012), against the bundle the
// build patches (Excalidraw's production build, in node_modules): each finds
// its pattern in one module, the patched code does what the hook says and
// Excalidraw's own thing without it, and the build fails when a pattern is
// gone.
import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";
import { coalescedSamples, desynchronizedInk, patchPlugin, type ExcalidrawPatch } from "../vite.config";
import { INK_HOOK, type InkHook } from "./inkHook";

const PROD = fileURLToPath(new URL("../node_modules/@excalidraw/excalidraw/dist/prod", import.meta.url));
const modules = readdirSync(PROD)
  .filter((f) => f.endsWith(".js"))
  .map((f) => ({ id: join(PROD, f).replaceAll("\\", "/"), code: readFileSync(join(PROD, f), "utf8") }));

/** The modules of Excalidraw a patch rewrites. */
function patched(patch: ExcalidrawPatch) {
  return modules.flatMap((m) => {
    const code = patch.apply(m.code);
    return code === null ? [] : [{ ...m, patched: code }];
  });
}

/** The build of `patch` over `codes`: what `buildEnd` says once every module went through it. */
function build(patch: ExcalidrawPatch, codes: string[]): () => void {
  const plugin = patchPlugin(patch) as unknown as {
    transform(code: string, id: string): unknown;
    buildEnd(error?: Error): void;
  };
  for (const code of codes) plugin.transform(code, "/node_modules/@excalidraw/excalidraw/dist/prod/index.js");
  return () => plugin.buildEnd();
}

const hooked = (hook: Partial<InkHook> | undefined) => {
  const slot = globalThis as unknown as Record<string, unknown>;
  if (hook) slot[INK_HOOK] = hook;
  else delete slot[INK_HOOK];
};

describe("the patch of the coalesced samples", () => {
  const [module] = patched(coalescedSamples);

  it("finds Excalidraw's freehand move, in one module, once", () => {
    expect(patched(coalescedSamples)).toHaveLength(1);
    expect(module.patched.match(new RegExp(`${INK_HOOK}\\?\\.coalesced`, "g"))).toHaveLength(1);
  });

  /**
   * The freehand branch of Excalidraw's move, patched, as a function of the
   * names it uses in the bundle: the Element, the position in the scene, the
   * event, the mutation and `pointFrom`.
   */
  function freehandMove() {
    const start = module.patched.indexOf('.type==="freedraw"){let pdoInk=');
    const from = module.patched.lastIndexOf("if(", start);
    const element = module.patched.slice(from + 3, start);
    // The branch ends where its original code ends: `this.setState({newElement:p})}}}`.
    const close = `this.setState({newElement:${element}})}}}`;
    const end = module.patched.indexOf(close, start) + close.length;
    const branch = module.patched.slice(from, end);
    const names = /let pdoInk=globalThis\.__pdoCanvasInk\?\.coalesced\?\.\(([\w$]+),([\w$]+),this\.state\.zoom\.value,[\w$]+\);.*?pdoInk&&\(([\w$]+)\(/.exec(branch)!;
    const pointFrom = /points:\[\.\.\.[\w$]+,([\w$]+)\(/.exec(branch)![1];
    const [, event, at, mutate] = names;
    return new Function(element, at, event, mutate, pointFrom, branch) as (
      element: unknown,
      at: unknown,
      event: unknown,
      mutate: unknown,
      pointFrom: unknown,
    ) => void;
  }

  function stroke(simulatePressure = false) {
    const element = { type: "freedraw", x: 10, y: 20, points: [[0, 0]] as [number, number][], pressures: simulatePressure ? [] : [0.4], simulatePressure };
    const mutations: unknown[] = [];
    const states: unknown[] = [];
    const run = freehandMove();
    const move = (event: object, at: { x: number; y: number }) =>
      run.call(
        { state: { zoom: { value: 2 } }, setState: (s: unknown) => states.push(s) },
        element,
        at,
        event,
        (target: typeof element, update: Partial<typeof element>) => {
          mutations.push(update);
          Object.assign(target, update);
        },
        (x: number, y: number) => [x, y],
      );
    return { element, mutations, states, move };
  }

  it("appends every sample the hook gives, with its pressure, in one mutation", () => {
    const seen: unknown[] = [];
    hooked({
      coalesced: (event, at, zoom, element) => {
        seen.push({ event, at, zoom, points: element.points.length });
        return { points: [...element.points, [1, 1], [2, 2], [3, 3]], pressures: [...element.pressures, 0.5, 0.6, 0.7] };
      },
    });
    const { element, mutations, states, move } = stroke();
    const event = { pressure: 0.9, clientX: 50, clientY: 60 };
    move(event, { x: 13, y: 23 });
    hooked(undefined);
    expect(seen).toEqual([{ event, at: { x: 13, y: 23 }, zoom: 2, points: 1 }]);
    expect(mutations).toHaveLength(1);
    expect(element.points).toEqual([[0, 0], [1, 1], [2, 2], [3, 3]]);
    expect(element.pressures).toEqual([0.4, 0.5, 0.6, 0.7]);
    expect(states).toEqual([{ newElement: element }]);
  });

  it("changes nothing when the hook has nothing new", () => {
    hooked({ coalesced: () => null });
    const { element, mutations, states, move } = stroke();
    move({ pressure: 0.9 }, { x: 13, y: 23 });
    hooked(undefined);
    expect(mutations).toEqual([]);
    expect(states).toEqual([]);
    expect(element.points).toEqual([[0, 0]]);
  });

  it("is Excalidraw's own move without the hook, or when it answers undefined: one point per move", () => {
    for (const hook of [undefined, {}, { coalesced: () => undefined }]) {
      hooked(hook);
      const { element, mutations, move } = stroke();
      move({ pressure: 0.9 }, { x: 13, y: 23 });
      move({ pressure: 0.8 }, { x: 13, y: 23 });
      expect(mutations).toHaveLength(1);
      expect(element.points).toEqual([[0, 0], [3, 3]]);
      expect(element.pressures).toEqual([0.4, 0.9]);
    }
    hooked(undefined);
  });
});

describe("the patch of the low-latency ink", () => {
  const [module] = patched(desynchronizedInk);

  it("finds the canvas of the stroke in progress, in one module, once", () => {
    expect(patched(desynchronizedInk)).toHaveLength(1);
    expect(module.patched.match(new RegExp(`${INK_HOOK}\\?\\.desynchronized`, "g"))).toHaveLength(1);
  });

  /** Excalidraw's renderer of the stroke in progress, patched, up to its first use of the canvas. */
  function renderer() {
    const at = module.patched.indexOf(`${INK_HOOK}?.desynchronized`);
    const head = module.patched.slice(module.patched.lastIndexOf("=({canvas:", at) + 1, at);
    const tail = module.patched.slice(at, module.patched.indexOf(";", at) + 1);
    // `({canvas:e,…})=>{if(e){` then the patch: run up to it, the rest of the renderer left out.
    return new Function(`return ${head}${tail}}}`)() as (config: { canvas: object }) => void;
  }

  function canvas() {
    const asked: unknown[] = [];
    return { asked, getContext: (...args: unknown[]) => asked.push(args) };
  }

  it("asks the canvas a desynchronized 2D context when the hook says so", () => {
    const c = canvas();
    hooked({ desynchronized: true });
    renderer()({ canvas: c });
    hooked(undefined);
    expect(c.asked).toEqual([["2d", { desynchronized: true }]]);
  });

  it("asks nothing when the hook says no, or without it: Excalidraw's own context", () => {
    for (const hook of [undefined, { desynchronized: false }]) {
      const c = canvas();
      hooked(hook);
      renderer()({ canvas: c });
      expect(c.asked).toEqual([]);
    }
    hooked(undefined);
  });
});

describe("the build", () => {
  for (const patch of [coalescedSamples, desynchronizedInk]) {
    it(`passes when ${patch.name} found its pattern`, () => {
      expect(build(patch, modules.map((m) => m.code))).not.toThrow();
    });

    it(`fails when ${patch.name} no longer finds its pattern`, () => {
      const gone = modules.map((m) => m.code.replaceAll('"freedraw"', '"freehand"').replaceAll("allElementsMap:", "everyElement:"));
      expect(build(patch, gone)).toThrow(patch.missing);
    });
  }
});
