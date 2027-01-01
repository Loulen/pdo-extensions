---
level: minor
---

- **Breaking: an agent of a Canvas is now a Run of PDO**, and needs a PDO that serves the Extension API 1.18. It goes to
  the Runner a Run would go to; with no free place it waits, says its place in the line, can be cancelled, and starts by
  itself. It is still hidden from the list of Runs by default.
- **It works in its own copy of a repository**, where the instance lets no folder of its machine be chosen: its form asks
  for a Repository of the Project (or none) and the branch to start from, and says so; outside any Project, it works in
  an empty folder of its own. No path of the machine is shown there. Where a folder may be chosen, nothing changes.
- **What stops at the update**: the open agents end, once. Each node keeps its name, its configuration and its prompt,
  and its card says it was stopped by the update. Relaunch opens a new conversation.
- **What disappears at the update**: the Terminal tool, and the Terminals already drawn, in the Canvases in the Trash too.
  The rest of each drawing and its history do not change. To open a shell on the machine, use your own terminal.
- **A node set aside while it waited for you keeps its conversation on the Canvas**: its last screen, its question, and a
  field to answer. An answer, or Resume, brings it back.
- **A question an agent asks in its harness's own dialog** makes the node wait for you, and an answer by a button or by
  the arrow keys lifts the wait.
- **Deleting a node ends its session and forgets its conversation.** An undo brings the node back not started, with its
  configuration and prompt; before, it came back ended and could resume. Deleting a Canvas for good forgets those of its
  nodes.
- **Sending a selection, viewing and exporting work from a Runner**: `view --out -`, `send <node> -` and the new
  `image <file>` go through the standard output and input. A selection sent to an agent that is not on the machine of PDO
  arrives as the command that writes it, in place of a path.
- **Breaking, rights**: the action `open_terminal` of `canvas/machine` is gone. `choose_folder` stays.
- **Breaking, CLI and API**: no more `--kind`, and `kind: terminal` is refused; `node list` no longer prints the kind; the
  refusal `session_cap` is gone. New: `node create --repository`, `--branch` and `--no-repository`, `node resume`,
  the routes `resume` and `images/{file}` of a node, `place`, `waiting` and `set_aside` in a node, and
  `machine_folder_refused` in a Canvas. `session.cwd` may be null.
