// The latency bench of Canvas (CAN-15): against a running PDO with Canvas
// installed, it seeds a Canvas of about 2,000 Elements through the HTTP API,
// opens it in Chrome with « Latency measures » on, opens a second browser
// context that edits the same Canvas (a save every 150 ms, its pointer
// moving), draws pen strokes at 240 Hz through the Chrome DevTools Protocol,
// and prints a Markdown table of the Mesures de latence. It reads the numbers
// the panel shows: each stroke closed sends them on `window`
// (src/latencyProbe.ts), computed by src/latency.ts.
//
//   pnpm run bench --url http://127.0.0.1:5172 [options]
//
// Options:
//   --url <url>          the PDO (default: $PDO_BENCH_URL, else http://127.0.0.1:5172)
//   --token <token>      a personal token, when the PDO asks for one (default: $PDO_BENCH_TOKEN)
//   --elements <n>       Elements seeded (default 2000)
//   --strokes <n>        strokes per pass (default 10)
//   --passes <n>         passes per run (default 2: the spread between them is printed)
//   --rate <hz>          pen samples per second (default 240)
//   --with <settings>    one more run per setting of this browser turned on, comma-separated:
//                        tabletInterface, lowLatencyInk (the run « default » has them all off)
//   --no-editor          no second client
//   --ui <dir>           serve this build of the screen (`dist/`) instead of the PDO's
//   --chrome <path>      the Chrome to drive (default: the installed Google Chrome)
//   --headed             show the windows
//   --keep               keep the Canvas (default: moved to the Trash at the end)
//   --json               the strokes' measures as JSON after the table
import { existsSync, readFileSync, statSync } from "node:fs";
import { extname, join, resolve } from "node:path";
import { parseArgs } from "node:util";
import { chromium, type Browser, type BrowserContext, type CDPSession, type Page } from "playwright-core";
import { LATENCY_EVENT, formatRatio, percentile, type NumberedMeasure } from "../src/latency.ts";
import { settingKey, type BrowserSetting } from "../src/browserSettings.ts";

// pnpm 11 hands a `--` written after the script's name on to the script, npm does not: drop it, so
// that `pnpm run bench -- --url …` and `npm run bench -- --url …` both work.
const args = process.argv.slice(2);
if (args[0] === "--") args.shift();

const { values: options } = parseArgs({
  args,
  options: {
    url: { type: "string", default: process.env.PDO_BENCH_URL ?? "http://127.0.0.1:5172" },
    token: { type: "string", default: process.env.PDO_BENCH_TOKEN },
    elements: { type: "string", default: "2000" },
    strokes: { type: "string", default: "10" },
    passes: { type: "string", default: "2" },
    rate: { type: "string", default: "240" },
    with: { type: "string", default: "" },
    "no-editor": { type: "boolean", default: false },
    ui: { type: "string" },
    chrome: { type: "string" },
    headed: { type: "boolean", default: false },
    keep: { type: "boolean", default: false },
    json: { type: "boolean", default: false },
  },
});

const BASE = options.url.replace(/\/+$/, "");
const ELEMENTS = Number(options.elements);
const STROKES = Number(options.strokes);
const PASSES = Number(options.passes);
const RATE = Number(options.rate);
const VIEWPORT = { width: 1280, height: 800 };
/** How long a stroke lasts, in ms: a word written by hand. */
const STROKE_MS = 1500;
/** The second client saves at most this often, as a board does (SAVE_INTERVAL of Board.tsx). */
const EDIT_EVERY = 150;
const SETTINGS: BrowserSetting[] = ["tabletInterface", "lowLatencyInk"];

const headers: Record<string, string> = options.token ? { Authorization: `Bearer ${options.token}` } : {};

async function api<T>(method: string, path: string, body?: unknown): Promise<T> {
  const response = await fetch(`${BASE}/ext/canvas/v1${path}`, {
    method,
    headers: { ...headers, ...(body === undefined ? {} : { "Content-Type": "application/json" }) },
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  if (!response.ok) throw new Error(`${method} ${path}: ${response.status} ${await response.text()}`);
  return (await response.json()) as T;
}

// --- The Canvas: about 2,000 Elements, handwriting and boxes ----------------

const DIGITS = "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
/** The `i`-th fractional index, in order (Excalidraw's `index`). */
function fractionalIndex(i: number): string {
  if (i < 62) return `a${DIGITS[i]}`;
  const j = i - 62;
  return `b${DIGITS[Math.floor(j / 62) % 62]}${DIGITS[j % 62]}`;
}

function element(i: number, fields: Record<string, unknown>) {
  return {
    id: `bench-${i}`,
    angle: 0,
    strokeColor: "#1e1e1e",
    backgroundColor: "transparent",
    fillStyle: "solid",
    strokeWidth: 2,
    strokeStyle: "solid",
    roughness: 1,
    opacity: 100,
    groupIds: [],
    frameId: null,
    roundness: null,
    seed: i + 1,
    version: 1,
    versionNonce: i + 1,
    isDeleted: false,
    boundElements: null,
    updated: 1,
    link: null,
    locked: false,
    index: fractionalIndex(i),
    ...fields,
  };
}

/** A word written by hand: a freehand line of 40 points. */
function word(i: number, x: number, y: number) {
  const points: [number, number][] = [];
  for (let k = 0; k < 40; k++) points.push([k * 3, 10 * Math.sin((k + i) / 2.5) + 4 * Math.sin(k * 1.7)]);
  const ys = points.map(([, py]) => py);
  return element(i, {
    type: "freedraw",
    x,
    y,
    width: 117,
    height: Math.max(...ys) - Math.min(...ys),
    points,
    pressures: [],
    simulatePressure: true,
    lastCommittedPoint: null,
  });
}

function scene(count: number) {
  const elements: unknown[] = [];
  const columns = 25;
  for (let i = 0; i < count; i++) {
    const x = (i % columns) * 150;
    const y = Math.floor(i / columns) * 40;
    elements.push(i % 5 === 4 ? element(i, { type: "rectangle", x, y: y - 12, width: 130, height: 34 }) : word(i, x, y));
  }
  return elements;
}

/** The Element the second client edits. */
const EDITED = "bench-edited";

async function seed(): Promise<{ id: string }> {
  const canvas = await api<{ id: string }>("POST", "/canvases", { name: `Latency bench ${new Date().toISOString()}` });
  const elements = scene(ELEMENTS);
  elements.push(element(ELEMENTS, { id: EDITED, type: "rectangle", x: -200, y: -200, width: 120, height: 60 }));
  for (let at = 0; at < elements.length; at += 500) {
    await api("POST", `/canvases/${canvas.id}/scene`, { elements: elements.slice(at, at + 500) });
  }
  return canvas;
}

// --- The browsers -----------------------------------------------------------

const TYPES: Record<string, string> = { ".js": "text/javascript", ".css": "text/css", ".woff2": "font/woff2", ".ttf": "font/ttf" };

/** The screen served from `dir` instead of the PDO's (`--ui`). */
async function serveUi(context: BrowserContext, dir: string) {
  await context.route(`${BASE}/ext/canvas/ui/**`, async (route) => {
    const path = new URL(route.request().url()).pathname.replace(/^\/ext\/canvas\/ui\//, "");
    const file = join(dir, path);
    if (!file.startsWith(dir) || !existsSync(file) || !statSync(file).isFile()) return route.continue();
    await route.fulfill({ body: readFileSync(file), contentType: TYPES[extname(file)] ?? "application/octet-stream" });
  });
}

async function open(browser: Browser, canvasId: string, settings: Partial<Record<BrowserSetting, boolean>>): Promise<{ context: BrowserContext; page: Page }> {
  const context = await browser.newContext({ viewport: VIEWPORT, deviceScaleFactor: 1, extraHTTPHeaders: headers });
  if (options.ui) await serveUi(context, resolve(options.ui));
  const stored = Object.fromEntries(Object.entries(settings).map(([name, on]) => [settingKey(name as BrowserSetting), String(on)]));
  await context.addInitScript((entries) => {
    for (const [key, value] of Object.entries(entries)) localStorage.setItem(key, value);
  }, stored);
  const page = await context.newPage();
  await page.goto(`${BASE}/#/ext/canvas/topbar/end/${canvasId}`);
  await page.locator("canvas.excalidraw__canvas.interactive").waitFor({ timeout: 30_000 });
  // The scene loaded, its first image drawn.
  await page.waitForTimeout(2000);
  // A PDO never toured is welcomed by its tour: « Later ».
  const later = page.locator("[data-testid='tour-welcome-later']");
  if (await later.isVisible()) {
    await later.click();
    await later.waitFor({ state: "hidden" });
  }
  return { context, page };
}

/** The second client: a save of the edited Element every 150 ms, its pointer moving. */
async function edit(page: Page, canvasId: string): Promise<() => Promise<void>> {
  await page.evaluate(
    ({ path, id, every }) => {
      let version = 1000;
      const timer = setInterval(() => {
        version += 1;
        void fetch(path, {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({
            elements: [
              {
                id,
                type: "rectangle",
                x: -200 + (version % 50),
                y: -200,
                width: 120,
                height: 60,
                angle: 0,
                strokeColor: "#1971c2",
                backgroundColor: "transparent",
                fillStyle: "solid",
                strokeWidth: 2,
                strokeStyle: "solid",
                roughness: 1,
                opacity: 100,
                groupIds: [],
                frameId: null,
                roundness: null,
                seed: 7,
                version,
                versionNonce: Math.floor(Math.random() * 2 ** 31),
                isDeleted: false,
                boundElements: null,
                updated: Date.now(),
                link: null,
                locked: false,
              },
            ],
          }),
        });
      }, every);
      (window as unknown as { benchStop: () => void }).benchStop = () => clearInterval(timer);
    },
    { path: `/ext/canvas/v1/canvases/${canvasId}/scene`, id: EDITED, every: EDIT_EVERY },
  );
  let moving = true;
  const pointer = (async () => {
    for (let k = 0; moving; k++) {
      await page.mouse.move(300 + 200 * Math.cos(k / 10), 400 + 150 * Math.sin(k / 10));
      await new Promise((r) => setTimeout(r, 50));
    }
  })().catch(() => {});
  return async () => {
    moving = false;
    await pointer;
    await page.evaluate(() => (window as unknown as { benchStop: () => void }).benchStop());
  };
}

/** Waits until `due` (`performance.now()`), letting the CDP messages out meanwhile. */
async function until(due: number) {
  while (performance.now() < due - 1) await new Promise((r) => setTimeout(r, 0));
  while (performance.now() < due) await new Promise((r) => setImmediate(r));
}

/** Where the strokes go: the board's canvas, in pixels of the page. */
type Area = { x: number; y: number; width: number; height: number };

/** A pen stroke: a line of handwriting across the board, `RATE` samples a second. */
async function penStroke(cdp: CDPSession, area: Area, row: number) {
  const samples = Math.round((STROKE_MS * RATE) / 1000);
  // Right of Excalidraw's style panel, under its toolbar.
  const x0 = area.x + area.width * 0.3;
  const span = area.width * 0.6;
  const y0 = area.y + area.height * 0.3 + (row % 6) * area.height * 0.08;
  const epoch = Date.now();
  const t0 = performance.now();
  const sent: Promise<unknown>[] = [];
  for (let i = 0; i < samples; i++) {
    const due = t0 + (i * 1000) / RATE;
    await until(due);
    const type = i === 0 ? "mousePressed" : i === samples - 1 ? "mouseReleased" : "mouseMoved";
    sent.push(
      cdp.send("Input.dispatchMouseEvent", {
        type,
        x: x0 + (i * span) / samples,
        y: y0 + 18 * Math.sin(i / 9) + 6 * Math.sin(i / 2.3),
        button: "left",
        buttons: type === "mouseReleased" ? 0 : 1,
        clickCount: type === "mouseMoved" ? 0 : 1,
        pointerType: "pen",
        force: 0.5 + 0.3 * Math.sin(i / 20),
        timestamp: (epoch + (due - t0)) / 1000,
      }),
    );
  }
  await Promise.all(sent);
}

interface Run {
  name: string;
  settings: Partial<Record<BrowserSetting, boolean>>;
}

interface Result {
  run: string;
  pass: number;
  strokes: NumberedMeasure[];
}

async function measure(browser: Browser, canvasId: string, run: Run, pass: number): Promise<Result> {
  const drawer = await open(browser, canvasId, { latencyMeasures: true, ...run.settings });
  const editor = options["no-editor"] ? null : await open(browser, canvasId, {});
  const stopEditing = editor ? await edit(editor.page, canvasId) : null;
  const { page } = drawer;
  await page.evaluate((event) => {
    const heard: unknown[] = [];
    (window as unknown as { benchHeard: unknown[] }).benchHeard = heard;
    window.addEventListener(event, (e) => heard.push((e as CustomEvent).detail));
  }, LATENCY_EVENT);
  // The freehand tool (its input is under its icon).
  await page.locator("[data-testid='toolbar-freedraw']").click({ force: true });
  const area = await page.locator("canvas.excalidraw__canvas.interactive").boundingBox();
  if (!area) throw new Error("the board's canvas is not on screen");
  const cdp = await drawer.context.newCDPSession(page);
  for (let s = 0; s < STROKES; s++) {
    await penStroke(cdp, area, s);
    await page.waitForTimeout(600);
  }
  await page
    .waitForFunction((count) => (window as unknown as { benchHeard: unknown[] }).benchHeard.length >= count, STROKES, { timeout: 10_000 })
    .catch(() => {});
  const strokes = await page.evaluate(() => (window as unknown as { benchHeard: NumberedMeasure[] }).benchHeard);
  await stopEditing?.();
  await editor?.context.close();
  await drawer.context.close();
  return { run: run.name, pass, strokes };
}

// --- The table --------------------------------------------------------------

const median = (values: number[]) => percentile([...values].sort((a, b) => a - b), 0.5);
const ms = (value: number | null) => (value === null ? "–" : `${Math.round(value)} ms`);

function row(result: Result): string {
  const s = result.strokes;
  const received = s.reduce((sum, m) => sum + m.received, 0);
  const kept = s.reduce((sum, m) => sum + m.kept, 0);
  const share = received > 0 ? `${Math.round((kept / received) * 1000) / 10} %` : "–";
  const longTasks = s.reduce((sum, m) => sum + m.longTasks, 0);
  const causes = [...new Set(s.flatMap((m) => m.causes))].join(", ") || "–";
  const rate = median(s.flatMap((m) => (m.rate === null ? [] : [m.rate])));
  const first = s[0];
  return [
    result.run,
    String(result.pass),
    String(s.length),
    `${received}/${kept} (${share})`,
    ms(median(s.flatMap((m) => (m.firstInk === null ? [] : [m.firstInk])))),
    ms(median(s.flatMap((m) => (m.median === null ? [] : [m.median])))),
    ms(median(s.flatMap((m) => (m.p95 === null ? [] : [m.p95])))),
    String(longTasks),
    causes,
    `${first?.pointer ?? "–"} ${rate ?? "–"} Hz`,
    first?.context.ui ?? "–",
    first?.context.ink ?? "–",
    first ? `${first.context.width}×${first.context.height} ${formatRatio(first.context.ratio)}` : "–",
  ].join(" | ");
}

/** The spread of a stroke median between the passes of a run, in % of their mean. */
function spread(results: Result[], pick: (m: NumberedMeasure) => number | null): string {
  const values = results.map((r) => median(r.strokes.flatMap((m) => (pick(m) === null ? [] : [pick(m)!]))) ?? 0);
  if (values.length < 2) return "–";
  const mean = values.reduce((a, b) => a + b, 0) / values.length;
  return mean === 0 ? "0 %" : `±${Math.round(((Math.max(...values) - Math.min(...values)) / 2 / mean) * 100)} %`;
}

async function main() {
  // Every setting chosen off but the one a run turns on: « Low-latency ink »
  // would otherwise turn itself on at the bench's first pen stroke.
  const off = Object.fromEntries(SETTINGS.map((name) => [name, false]));
  const runs: Run[] = [{ name: "default", settings: off }];
  for (const name of options.with.split(",").map((s) => s.trim()).filter(Boolean)) {
    if (!SETTINGS.includes(name as BrowserSetting)) throw new Error(`--with: no setting "${name}" (${SETTINGS.join(", ")})`);
    runs.push({ name, settings: { ...off, [name]: true } });
  }
  const canvas = await seed();
  const browser = await chromium.launch({
    headless: !options.headed,
    ...(options.chrome ? { executablePath: options.chrome } : { channel: "chrome" }),
  });
  const version = browser.version();
  const results: Result[] = [];
  try {
    for (const run of runs) {
      for (let pass = 1; pass <= PASSES; pass++) {
        process.stderr.write(`bench: ${run.name}, pass ${pass}/${PASSES}…\n`);
        results.push(await measure(browser, canvas.id, run, pass));
      }
    }
  } finally {
    await browser.close();
    if (!options.keep) await api("POST", `/canvases/${canvas.id}/trash`).catch(() => {});
  }
  const lines = [
    `Latency bench: ${ELEMENTS} Elements, ${options["no-editor"] ? "no second client" : "a second client editing"}, pen at ${RATE} Hz (CDP), ${STROKES} strokes of ${STROKE_MS} ms per pass, Chrome ${version}`,
    "",
    "| run | pass | strokes | pts got/kept | 1st ink | in→frame median | in→frame p95 | long tasks | during | pointer | UI | ink | window |",
    "| --- | --: | --: | --- | --: | --: | --: | --: | --- | --- | --- | --- | --- |",
    ...results.map((r) => `| ${row(r)} |`),
    "",
    "Medians over the strokes of a pass (each stroke's own first ink, median and p95).",
    ...runs.map(
      (run) =>
        `Spread between passes, ${run.name}: median ${spread(results.filter((r) => r.run === run.name), (m) => m.median)}, p95 ${spread(results.filter((r) => r.run === run.name), (m) => m.p95)}.`,
    ),
  ];
  process.stdout.write(`${lines.join("\n")}\n`);
  if (options.json) process.stdout.write(`\n${JSON.stringify(results, null, 2)}\n`);
  const missing = results.filter((r) => r.strokes.length < STROKES);
  if (missing.length > 0) {
    process.stderr.write(`bench: ${missing.map((r) => `${r.run} pass ${r.pass}: ${r.strokes.length}/${STROKES} strokes measured`).join("; ")}\n`);
    process.exitCode = 1;
  }
}

await main();
