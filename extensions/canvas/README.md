<h1 align="center">Canvas for PDO</h1>

<p align="center">
  <a href="https://github.com/Loulen/pdo-extensions/releases?q=canvas-v&amp;expanded=true"><img src="https://img.shields.io/github/v/release/Loulen/pdo-extensions?filter=canvas-v*&amp;style=flat&amp;label=release&amp;color=10b981" alt="Latest release" /></a>
  <a href="../../LICENSE"><img src="https://img.shields.io/badge/license-Apache%202.0-10b981?style=flat" alt="License: Apache 2.0" /></a>
  <img src="https://img.shields.io/badge/macOS%20%7C%20Linux-10b981?style=flat-square" alt="Supported platforms: macOS and Linux" />
</p>

<p align="center">
  <strong>Infinite Excalidraw canvases next to your agents.</strong><br/>
  An extension for <a href="https://github.com/Loulen/prompt-driven-orchestrator">PDO</a>, installed from this repository without restarting PDO.
</p>

<h3 align="center"><a href="#install"><ins>Install Canvas</ins></a></h3>

<!-- Media slots: each scene is docs/assets/readme/<scene>.gif with its poster docs/assets/readme/<scene>.jpg
     (scenes: boards, collaboration, nodes), filmed on a demo PDO with Canvas installed from its Source.
     In each <picture>: the reduced-motion <source> takes the poster, the other <source> the GIF
     (type="image/gif"), the <img> the poster. -->
<p align="center">
  <a href="#features"><picture><source media="(prefers-reduced-motion: reduce)" srcset="docs/assets/readme/boards.jpg"><source srcset="docs/assets/readme/boards.gif" type="image/gif"><img src="docs/assets/readme/boards.jpg" alt="Opening Canvas from the top bar, creating the canvas Release plan in the Project Demo, then drawing Design, Build and Ship linked by arrows" width="960" /></picture></a>
</p>

Infinite [Excalidraw](https://github.com/excalidraw/excalidraw) canvases to draw, write and keep
diagrams, notes and lists next to your agents. A Canvas belongs to at most one PDO Project (or none)
and follows that Project's rights. The daemon stores the scene Element by Element and nothing calls
an external service.

## Features

<table>
<tr>
<td width="50%" valign="middle">

### Boards by Project

A full-window page, opened by the Canvas icon of the top bar: a sidebar of Canvases grouped by Project, a Trash, and Excalidraw 0.18 (export, import of `.excalidraw`, Mermaid, images). The icon reopens the last Canvas this browser showed; a deep link wins.

[Docs →](docs/cli.md)

</td>
<td width="50%">
  <!-- scene: boards -->
  <a href="docs/cli.md"><picture><source media="(prefers-reduced-motion: reduce)" srcset="docs/assets/readme/boards.jpg"><source srcset="docs/assets/readme/boards.gif" type="image/gif"><img src="docs/assets/readme/boards.jpg" alt="Creating a canvas in the Project Demo and drawing a three-step flow with a title" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Live collaboration

Each open Canvas holds a WebSocket with the daemon: what one person saves reaches the others within a second, reconciled Element by Element (highest version, then lowest nonce). A stroke drawn by hand stays local until the pen lifts, then appears whole for the others (ADR-0013). Pointers, selections and avatars follow; a Reader follows in view mode.

[Docs →](docs/adr/0011-scene-reconciliee-element-par-element.md)

</td>
<td width="50%">
  <!-- scene: collaboration -->
  <a href="docs/adr/0011-scene-reconciliee-element-par-element.md"><picture><source media="(prefers-reduced-motion: reduce)" srcset="docs/assets/readme/collaboration.jpg"><source srcset="docs/assets/readme/collaboration.gif" type="image/gif"><img src="docs/assets/readme/collaboration.jpg" alt="Two windows on the same canvas: the left one draws a Review box, the right one adds a note next to it, and each sees the other's edits and pointer" width="100%" /></picture></a>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Agent nodes

Pose an agent on the Canvas and talk to it there. It works in its own copy of a repository of the
Project, on a branch of its own, or in a folder of your machine where the instance allows one.

[Docs →](docs/adr/0014-node-de-canvas-run-de-session.md)

</td>
<td width="50%" valign="middle">

- **It waits its turn.** With no free place, the node says its place in the line and starts by itself.
- **It gives its place back while it waits for you.** Set aside, its conversation and its question stay on the Canvas; your answer resumes it.
- **Send it a drawing.** « Send to node… » on a selection puts its image in the agent's prompt.

</td>
</tr>
</table>

**Also in the box:**

- **[The Image of a Canvas](docs/cli.md)**: `pdo ext canvas view` gives a PNG of the whole Canvas or of a zone, which is also how an agent sees its Canvas (a session preamble tells it how).
- **[A CLI](docs/cli.md)**: `pdo ext canvas`, to create, attach, export, view and drive the nodes of a Canvas.
- **[An HTTP API](docs/api-v1.md)**: the same gestures, versioned.
- **[Rights](#rights)**: a Canvas of a Project follows the User's Role in that Project.
- **[Design decisions](docs/adr/)**: the ADRs of the extension.

---

## Install

### Install from the Marketplace

Canvas is an **installed extension**: a process the PDO daemon starts and watches, installed from
this repository, without restarting PDO.

1. In the Marketplace, add the Source `Loulen/pdo-extensions` (the repository of PDO's open source
   extensions, this one included), or from the command line:

   ```bash
   pdo ext source add Loulen/pdo-extensions
   ```

2. Install `canvas`: the Marketplace lists its Capabilities (the powers it declares) and asks for
   a confirmation; or:

   ```bash
   pdo ext install canvas --accept-capabilities
   ```

From a folder, for a build you made yourself: `make build` at the root of the repository, then
`pdo ext install --file dist/canvas`.

### Your boards are kept

The data lives in `~/.pdo/extensions/canvas/` (`canvas.db`, `views/`, the images sent to nodes), and
that is the same folder the extension used when a Distribution compiled it in: installing it on an
instance that had it compiled finds the boards, views and files, with nothing to do. Removing the
extension keeps this folder.

### Updating from 0.4 or before

A node is now a Run of PDO (contract 1.18: update PDO first). On the first start:

- **open agents stop.** Each node keeps its name, its configuration and its prompt; **Relaunch** opens
  a new conversation, in a copy of the repository where the instance lets no folder be chosen.
- **Terminals disappear** from the drawings, those in the Trash included. Nothing else of the drawing
  changes.

---

## Rights

The Resource `canvas/canvas` joins the catalogue of rights. A Canvas of a Project follows the User's
Role in that Project; one without a Project, their instance Role. Without an extension of rights,
everything is allowed.

| Right | What it allows |
|---|---|
| Read | see and open a Canvas (view mode for a Reader), `view`, `export` |
| Write | create, draw, rename, attach, move to the Trash, restore; place, start, resume, terminate and relaunch nodes, except in a chosen folder |
| Delete | delete for good from the Trash |

A second Resource, `canvas/machine`, carries one named action, `choose_folder`: a folder of the
daemon's machine other than the default one, where the instance lets one be chosen. A node that takes
it is opened with it as its pilot guard: only who holds it sees, drives, terminates,
relaunches, configures, renames, deletes from the scene or adds to it that node, even through the address of its session's terminal. This needs
a PDO that knows the pilot guard; on an older one, canvas refuses to start such a node.

---

## Developing

Node.js 22+, pnpm 10, Rust. From the root of the repository:

```bash
make lint    # typecheck of the screen, rustfmt, clippy
make test    # vitest of the screen, then the crate's tests
make build   # the screen, the executable, dist/canvas/
```

### What it declares

[`extension.json`](extension.json) is what a publication writes into the index: the hooks
(`on_event`, `session_env`, `session_preamble`: no other is called), what canvas adds (its screen,
its command `pdo ext canvas`, its web addresses under `/ext/canvas/`), from which PDO writes the
powers it shows before an install, and the Version de contrat the extension is built for (Extension
API 1.18). A test ([`tests/release.rs`](tests/release.rs)) keeps it equal to what the code does.

### The screen

Excalidraw 0.18 has no API to add a tool to its toolbar: the Agent tool is rendered
in a slot placed after the eraser, and placed again when Excalidraw rebuilds its toolbar
(`NodeTools.tsx`). Excalidraw draws a link icon on every embeddable: the build removes it from the
nodes (`vite.config.ts`, `noLinkIconOnNodes`) and fails when `renderLinkIcon` changes shape after an
Excalidraw upgrade.

Excalidraw chooses its mobile interface from the size of its container only. « Tablet interface », in
the group « This browser » of the ☰ menu (a setting of the browser), imposes it whatever the size:
the build patches Excalidraw's `isMobileBreakpoint` behind a flag the board sets, and makes a
`resize` of the window compute the container's breakpoint again, so that the interface switches
without a reload (`patches/tabletInterface.ts`, ADR-0012). The build fails when either point changes
shape after an Excalidraw upgrade.

Three more patches serve the pen (ADR-0012), each asking a hook the board puts on `window`
(`src/inkHook.ts`): `coalescedSamples` appends to a freehand stroke every sample the browser
grouped (`getCoalescedEvents`, with its pressure), where Excalidraw keeps one point per frame;
`keptStrokeCanvas` keeps the canvas of the stroke in progress mounted between strokes, where
Excalidraw allocated one the size of the window at each press, before the first ink;
`desynchronizedInk` gives that canvas a `desynchronized` 2D context when « Low-latency ink »
applies (☰ › This browser; on by default once a pen drew in the browser, marked « auto » until the
browser chooses), clears it once rather than at each render, and tells the board each drawing of
the stroke (its first ink). With « Low-latency ink », the points the browser predicts
(`getPredictedEvents`) are drawn at the tip of the stroke and taken out before the next samples and
at the lift: never saved. The build fails when a pattern is gone (`src/excalidrawPatches.test.ts`
checks them against the installed Excalidraw).

`getCoalescedEvents` and `getPredictedEvents` exist only in a secure context (HTTPS, or
`localhost`) since Chrome 129: over plain HTTP from another machine, a tablet gets one sample per
frame. Serve PDO over HTTPS to the tablet (or, to try, list its address in Chrome's
`chrome://flags/#unsafely-treat-insecure-origin-as-secure`).

`build.rs` embeds the built screen: `canvas.js` (React and `@pdo/extension-ui` come from PDO's
import map), its chunks loaded on demand (`chunks/`) and Excalidraw's fonts (`fonts/`). Two sources,
the first that applies wins:

- `CANVAS_UI_DIST=<absolute path>`: an already built bundle (the `dist/` of `pnpm run build`);
- else `pnpm run build` in `extensions/canvas/ui/`, after `pnpm install --frozen-lockfile`.

### The latency bench

« Latency measures », in the group « This browser » of the ☰ menu (a setting of the browser, kept
in its local storage), shows a pill with the Mesures de latence of the last stroke drawn by hand:
samples received and kept, delay from the press to the first ink (« 1st ink »), delay from the
input to the next frame (median, p95), long tasks. It
unfolds into the last 10 strokes, with their context; « Copy » gives them as a Markdown table.

The bench measures the same numbers without a tablet: against a running PDO with Canvas installed,
reachable as the local operator (a PDO launched apart) or with a personal token, it seeds a Canvas
of 2,000 Elements, opens it in Chrome with a second browser context editing it, draws pen strokes
at 240 Hz through the Chrome DevTools Protocol, and prints a Markdown table.

```bash
cd extensions/canvas/ui
pnpm run bench --url http://127.0.0.1:5172                 # the PDO's own screen
pnpm run bench --url http://127.0.0.1:5172 --ui dist       # this build of the screen (`pnpm run build`)
pnpm run bench --url http://127.0.0.1:5172 --with tabletInterface,lowLatencyInk
```

The run « default » has the settings of the browser all off (« Low-latency ink » would turn itself
on at the first pen stroke); each `--with` adds a run with one of them on.

Options: `--token`, `--elements`, `--strokes`, `--passes` (2 by default: the spread between them is
printed), `--rate`, `--no-editor`, `--chrome <path>`, `--headed`, `--keep` (the Canvas is moved to
the Trash otherwise), `--json`. It needs Google Chrome installed (`--chrome` for another one).

### Compile it into a Distribution instead

The crate is a library plus a one-line executable, so a Distribution that builds its own PDO can
still compile it in (this is also the way back from an installed canvas):

```toml
# Cargo.toml of the Distribution
pdo-ext-canvas = { git = "https://github.com/Loulen/pdo-extensions", tag = "canvas-v0.2.0" }
```

```rust
// its extension list
pdo_ext_canvas::Canvas::new()
```

The crate embeds its screen. A `cargo` build from a git dependency has no `node_modules`: build the
screen once (`make ui`) and point `CANVAS_UI_DIST` at the absolute path of
`extensions/canvas/ui/dist`. Remove the installed canvas first (an id cannot be both compiled and
installed): `pdo ext remove canvas`. The data folder is the same.

### Publish a version

Raise `version` in [`Cargo.toml`](Cargo.toml) (canvas's own), commit, then push the tag
`canvas-v<version>`. The rest is the repository's
[publishing workflow](../../README.md#publish-an-extension).

## Attributions

- [Excalidraw](https://github.com/excalidraw/excalidraw) 0.18: MIT.
- Excalidraw's fonts, served by the daemon and embedded to rasterize the Image: Excalifont, Virgil,
  Nunito, Lilita One, Cascadia Code, Liberation Sans and Assistant under the SIL Open Font License
  1.1; Comic Shanns under MIT. The daemon decodes them from WOFF2 to TrueType without modifying
  them.
- SVG to PNG: [`resvg`](https://github.com/linebender/resvg) (Apache-2.0 or MIT); WOFF2 decoding:
  [`wuff`](https://github.com/nicoburns/wuff) (MIT).

## License

Canvas is free and open source under the [Apache License 2.0](../../LICENSE).
