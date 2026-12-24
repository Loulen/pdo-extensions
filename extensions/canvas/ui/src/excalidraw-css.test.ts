// The dressing of Excalidraw (`excalidraw.css`), applied to the DOM Excalidraw
// renders: in the page, and in the portal of its dialogs, which it attaches to
// `<body>`, outside the canvas page.
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { afterEach, beforeEach, describe, expect, it } from "vitest";

const SHEET = readFileSync(join(import.meta.dirname, "..", "excalidraw.css"), "utf8");

/** A dialog of Excalidraw, as its portal renders it. */
function dialog(content: string, dark = false): HTMLElement {
  const portal = document.createElement("div");
  portal.className = `excalidraw excalidraw-modal-container${dark ? " theme--dark" : ""}`;
  portal.innerHTML = `<div class="Modal"><div class="Modal__content">${content}</div></div>`;
  document.body.appendChild(portal);
  return portal;
}

describe("Excalidraw in PDO's surfaces", () => {
  beforeEach(() => {
    const style = document.createElement("style");
    style.textContent = SHEET;
    document.head.appendChild(style);
  });
  afterEach(() => {
    document.head.innerHTML = "";
    document.body.innerHTML = "";
  });

  it("hides the links to excalidraw.com of the Help dialog, rendered outside the page", () => {
    const portal = dialog(
      `<div class="HelpDialog"><div class="HelpDialog__header"><a class="HelpDialog__btn" href="https://docs.excalidraw.com">Documentation</a></div><h3>Keyboard shortcuts</h3></div>`,
    );
    expect(getComputedStyle(portal.querySelector(".HelpDialog__header")!).display).toBe("none");
    expect(getComputedStyle(portal.querySelector("h3")!).display).not.toBe("none");
  });

  it("dresses the dialogs in the core's surfaces and primary, in both themes", () => {
    for (const dark of [false, true]) {
      const portal = dialog("<p>Save to disk</p>", dark);
      const style = getComputedStyle(portal);
      expect(style.getPropertyValue("--island-bg-color").trim()).toBe("var(--surface-2)");
      expect(style.getPropertyValue("--color-primary").trim()).toBe("var(--primary)");
      expect(style.getPropertyValue("--ui-font").trim()).toBe("var(--font-ui)");
      portal.remove();
    }
  });

  it("gives the cards of « Save to » the core's primary, over Excalidraw's inline colour", () => {
    const portal = dialog(`<div class="Card" style="--card-color: #74b816; --card-color-darker: #66a80f"><button>Save to file</button></div>`);
    const card = getComputedStyle(portal.querySelector(".Card")!);
    expect(card.getPropertyValue("--card-color").trim()).toBe("var(--primary)");
    expect(card.getPropertyValue("--card-color-darker").trim()).toBe("var(--primary-hi)");
  });

  it("dresses the board in the page the same way", () => {
    const page = document.createElement("div");
    page.className = "pdo-canvas";
    page.innerHTML = `<div class="excalidraw theme--dark"><button class="default-sidebar-trigger">Library</button></div>`;
    document.body.appendChild(page);
    const board = page.querySelector<HTMLElement>(".excalidraw")!;
    expect(getComputedStyle(board).getPropertyValue("--color-primary").trim()).toBe("var(--primary)");
    expect(getComputedStyle(page.querySelector(".default-sidebar-trigger")!).display).toBe("none");
  });

  it("stops the bottom bar of the Interface tablette before the node drawer, and only that one", () => {
    const page = document.createElement("div");
    page.className = "pdo-canvas";
    page.innerHTML = `<div class="excalidraw excalidraw--mobile"><div class="App-bottom-bar" id="tablet"></div></div><div class="excalidraw"><div class="App-bottom-bar" id="desktop"></div></div>`;
    document.body.appendChild(page);
    expect(getComputedStyle(page.querySelector("#tablet")!).right).toBe("var(--pdo-canvas-drawer-width, 0px)");
    expect(getComputedStyle(page.querySelector("#desktop")!).right).not.toContain("--pdo-canvas-drawer-width");
  });

  // ACD-413: the board already cancels the core's UI scale (Board.tsx); the core's
  // unzoom of its terminal would cancel it a second time, and xterm would select
  // rows away from the pointer.
  it("leaves a node's terminal out of the core's unzoom inside the board, and only there", () => {
    const unzoom = document.createElement("style");
    unzoom.textContent = ".pdo-unzoom { zoom: 0.8333; }";
    document.head.prepend(unzoom);
    document.body.innerHTML = `
      <div class="pdo-canvas-board"><div class="pdo-node-terminal"><div class="ri-term-screen pdo-unzoom" id="in"></div></div></div>
      <div class="pdo-node-terminal"><div class="pdo-unzoom" id="out"></div></div>`;
    expect(getComputedStyle(document.getElementById("in")!).zoom).toBe("1");
    expect(getComputedStyle(document.getElementById("out")!).zoom).toBe("0.8333");
    expect(SHEET).not.toMatch(/(^|[},])\s*\.pdo-unzoom\s*[{,]/m);
  });

  // ACD-413: the card's frame cancels Excalidraw's scale for xterm; the
  // terminal's bar takes the card's zoom back, and stays at 1 in full screen.
  it("scales a node terminal's bar with the card", () => {
    document.body.innerHTML = `
      <div class="pdo-canvas-board">
        <div class="pdo-node-terminal"><div style="--pdo-node-zoom: 1.5"><div class="ri-term-bar" id="card"></div></div></div>
        <div class="pdo-node-terminal"><div class="ri-term-bar" id="full"></div></div>
      </div>`;
    // jsdom does not resolve `var()`: the bar's zoom is the card's variable,
    // which reaches it from the frame, and none in full screen (1).
    const card = getComputedStyle(document.getElementById("card")!);
    expect(card.zoom).toBe("var(--pdo-node-zoom, 1)");
    expect(card.getPropertyValue("--pdo-node-zoom").trim()).toBe("1.5");
    const full = getComputedStyle(document.getElementById("full")!);
    expect(full.zoom).toBe("var(--pdo-node-zoom, 1)");
    expect(full.getPropertyValue("--pdo-node-zoom")).toBe("");
  });
});
