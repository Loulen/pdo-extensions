// The patch of the Interface tablette (CAN-18, ADR-0012), on the Excalidraw
// the build bundles: both points found and patched, in its production build
// (the one Vite bundles) and its development one; nothing patched, so a
// failed build, once a point changed shape.
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import { holdsBreakpoint, patchTabletInterface } from "./tabletInterface";

const excalidraw = (build: "prod" | "dev") =>
  readFileSync(join(import.meta.dirname, "..", "node_modules/@excalidraw/excalidraw/dist", build, "index.js"), "utf8");

/** Runs Excalidraw's breakpoint, as patched, on a screen of `width` × `height`, with the flag `flag`. */
function breakpoint(code: string, width: number, height: number, flag: boolean | undefined): boolean {
  const g = globalThis as { __pdoTabletInterface?: boolean };
  const start = code.indexOf('"isMobileBreakpoint"');
  const arrow = code.slice(code.indexOf("(", start + 1), code.indexOf("refreshViewportBreakpoints", start));
  // The arrow, up to the `C(this,` / `__publicField(this,` of the next field.
  const fn = arrow.slice(0, arrow.lastIndexOf(")", arrow.lastIndexOf("(")));
  // Excalidraw's constants: MQ_MAX_WIDTH_PORTRAIT 730, MQ_MAX_HEIGHT_LANDSCAPE 500, MQ_MAX_WIDTH_LANDSCAPE 1000.
  const names = [...new Set(fn.match(/\b[A-Za-z_$][\w$]*\b/g) ?? [])].filter(
    (n) => !["return", "globalThis", "__pdoTabletInterface", "true", "width", "height"].includes(n) && !/^[a-z]$/.test(n),
  );
  const [portrait, landscapeHeight, landscapeWidth] = names;
  const before = g.__pdoTabletInterface;
  g.__pdoTabletInterface = flag;
  try {
    const run = new Function(portrait, landscapeHeight, landscapeWidth, `return (${fn.replace(/[;,]\s*$/, "")});`);
    return run(730, 500, 1000)(width, height) as boolean;
  } finally {
    g.__pdoTabletInterface = before;
  }
}

describe("the patch of the Interface tablette", () => {
  for (const build of ["prod", "dev"] as const) {
    describe(`on Excalidraw's ${build} build`, () => {
      const code = excalidraw(build);
      const patched = patchTabletInterface(code);

      it("finds both points, once each", () => {
        expect(holdsBreakpoint(code)).toBe(true);
        expect(patched).not.toBeNull();
        expect(patched!.split("globalThis.__pdoTabletInterface===true||").length - 1).toBe(1);
      });

      it("makes the breakpoint mobile while the flag is true, and Excalidraw's own otherwise", () => {
        expect(breakpoint(patched!, 1280, 800, true)).toBe(true);
        expect(breakpoint(patched!, 1280, 800, false)).toBe(false);
        expect(breakpoint(patched!, 1280, 800, undefined)).toBe(false);
        expect(breakpoint(patched!, 600, 800, false)).toBe(true);
      });

      it("computes the container's breakpoint again on every resize of the window", () => {
        const onResize = patched!.slice(patched!.indexOf('"onResize"'), patched!.indexOf("setState({})", patched!.indexOf('"onResize"')));
        expect(onResize).toMatch(/this\.updateDOMRect\(\)\s*[,;]\s*this\.refreshEditorBreakpoints\(\)/);
        expect(onResize).not.toMatch(/\|\|\s*this\.refreshEditorBreakpoints|if\s*\(\s*!/);
      });
    });
  }

  it("patches nothing when the breakpoint changed shape", () => {
    const code = excalidraw("prod").replace('"isMobileBreakpoint",(', '"isMobileBreakpoint",function(');
    expect(patchTabletInterface(code)).toBeNull();
  });

  it("patches nothing when onResize no longer computes the container's breakpoint", () => {
    const code = excalidraw("prod").replace(/\|\|this\.refreshEditorBreakpoints\(\),this\.setState/, "||0,this.setState");
    expect(patchTabletInterface(code)).toBeNull();
  });
});
