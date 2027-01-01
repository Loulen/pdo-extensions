// Where a Node de canvas works, and what it shows while nothing runs it
// (ACD-723): the form follows what the host allows (a repository and a branch,
// an empty folder, or a folder), then the line of a Runner, the preparation
// there, the last screen of a node set aside and the answer that resumes it,
// and what the update stopped.
import { describe, expect, it, vi } from "vitest";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import type { CanvasNode, Project } from "./api";
import NodeCard from "./NodeCard";
import NodeFullScreen from "./NodeFullScreen";
import { RUN_POLL_MS } from "./useNodeReads";
import { FakeApi } from "./test/fakeApi";
import NodeBoard, { aSession, REFUSALS, type NodeBoardProps } from "./test/nodeBoard";

const ATLAS: Project = {
  id: "p-atlas",
  name: "Atlas",
  members: ["/srv/code/atlas-api", "/srv/code/atlas-web"],
  primary_repo: "/srv/code/atlas-web",
  source_branches: [{ path: "/srv/code/atlas-api", branch: "develop" }],
};

/** A host that lets no folder be chosen, a Canvas of Atlas on it. */
function hosted(project: Project | null = ATLAS) {
  const api = new FakeApi(project ? [project] : []);
  api.foldersRefused = "Agents work on a Runner.";
  api.branchStore.set("/srv/code/atlas-web", {
    branches: [
      { name: "main", kind: "local" },
      { name: "pdo/run-1", kind: "local" },
      { name: "origin/HEAD", kind: "remote" },
      { name: "origin/main", kind: "remote" },
      { name: "origin/release-2", kind: "remote" },
    ],
    default_source: { name: "origin/main", local: "main" },
  });
  api.branchStore.set("/srv/code/atlas-api", {
    branches: [{ name: "origin/develop", kind: "remote" }],
    default_source: { name: "origin/develop", local: null },
  });
  return { api, canvas: api.add("Sprint board", project?.id ?? null) };
}

function Card({ id, ...board }: Omit<NodeBoardProps, "over" | "children"> & { id: string }) {
  return (
    <NodeBoard project={ATLAS} {...board} over={(full, leave) => full && <NodeFullScreen nodeId={full} onLeave={leave} />}>
      <NodeCard nodeId={id} />
    </NodeBoard>
  );
}

const started = (api: FakeApi) =>
  JSON.parse(api.calls.find((call) => call.startsWith("startNode"))!.replace(/^startNode \S+ /, "")) as object;

const options = () => screen.getAllByRole("option").map((option) => option.textContent);

describe("the form of a node where no folder may be chosen", () => {
  it("offers the repositories of the Project, the primary one chosen, and says where the node works", async () => {
    const { api, canvas } = hosted();
    const node = api.addNode(canvas.id);
    render(<Card api={api} id={node.id} />);
    expect(screen.getByRole("button", { name: "Repository" })).toHaveTextContent("atlas-web");
    await waitFor(() => expect(screen.getByRole("button", { name: "From branch" })).toHaveTextContent("main"));
    expect(screen.getByTestId("node-place")).toHaveTextContent(
      "It works in its own copy of atlas-web, on a new branch cut from main.",
    );
    // Neither a folder nor a path of the machine.
    expect(screen.queryByText("Folder")).not.toBeInTheDocument();
    expect(document.body.innerHTML).not.toContain("/srv/code");
    expect(screen.getByTestId("node-header")).toHaveTextContent(/claude · sonnet$/);

    const user = userEvent.setup();
    await user.click(screen.getByRole("button", { name: "Start" }));
    await screen.findByTestId("node-terminal");
    // The defaults stay unnamed: the branch is read afresh when it starts.
    expect(started(api)).toMatchObject({ repository: null, branch: null, no_repository: false });
    expect(started(api)).not.toHaveProperty("folder");
    expect(screen.getByTestId("node-header")).toHaveTextContent("claude · sonnet · atlas-web@main");
  });

  it("starts in another repository, from another branch", async () => {
    const { api, canvas } = hosted();
    const node = api.addNode(canvas.id);
    render(<Card api={api} id={node.id} />);
    const user = userEvent.setup();
    await waitFor(() => expect(screen.getByRole("button", { name: "From branch" })).toHaveTextContent("main"));
    await user.click(screen.getByRole("button", { name: "From branch" }));
    // Neither HEAD nor the branches of the Runs.
    expect(options().map((text) => text?.replace(/(default|local)$/, ""))).toEqual(["main", "main", "origin/main", "origin/release-2"]);
    await user.click(screen.getByRole("option", { name: /release-2/ }));
    expect(screen.getByTestId("node-place")).toHaveTextContent("cut from release-2.");

    // Another repository: its own default branch, the one the Project fixes.
    await user.click(screen.getByRole("button", { name: "Repository" }));
    expect(options()).toEqual(["atlas-web", "atlas-api", "No repository"]);
    await user.click(screen.getByRole("option", { name: "atlas-api" }));
    await waitFor(() =>
      expect(screen.getByTestId("node-place")).toHaveTextContent(
        "It works in its own copy of atlas-api, on a new branch cut from develop.",
      ),
    );
    expect(api.calls).toContain("branches /srv/code/atlas-api develop");
    await user.click(screen.getByRole("button", { name: "Start" }));
    await screen.findByTestId("node-terminal");
    expect(started(api)).toMatchObject({ repository: "/srv/code/atlas-api", branch: null, no_repository: false });
    expect(screen.getByTestId("node-header")).toHaveTextContent("atlas-api@develop");
  });

  it("keeps the branches read when a node is posed and the Project is read again", async () => {
    const { api, canvas } = hosted();
    const node = api.addNode(canvas.id);
    const board = (project: Project, posed: boolean) => (
      <NodeBoard api={api} project={project}>
        {posed && <NodeCard nodeId={node.id} />}
      </NodeBoard>
    );
    // The board is there first, then the node is posed on it.
    const { rerender } = render(board(ATLAS, false));
    rerender(board(ATLAS, true));
    const from = () => screen.getByRole("button", { name: "From branch" });
    await waitFor(() => expect(from()).toHaveTextContent("main"));
    // The same Project, as another answer of the core.
    rerender(board(structuredClone(ATLAS), true));
    await act(async () => {});
    expect(from()).toHaveTextContent("main");
    expect(screen.getByTestId("node-place")).toHaveTextContent("cut from main.");
    const user = userEvent.setup();
    await user.click(from());
    expect(screen.getByRole("option", { name: /release-2/ })).toBeInTheDocument();
    expect(api.calls.filter((call) => call.startsWith("branches"))).toHaveLength(1);
  });

  it("reads the branches again once the Project fixes another one", async () => {
    const { api, canvas } = hosted();
    const node = api.addNode(canvas.id);
    const board = (project: Project) => (
      <NodeBoard api={api} project={project}>
        <NodeCard nodeId={node.id} />
      </NodeBoard>
    );
    const { rerender } = render(board(ATLAS));
    await waitFor(() => expect(screen.getByRole("button", { name: "From branch" })).toHaveTextContent("main"));
    rerender(board({ ...ATLAS, source_branches: [{ path: "/srv/code/atlas-web", branch: "release-2" }] }));
    await waitFor(() => expect(api.calls).toContain("branches /srv/code/atlas-web release-2"));
    await waitFor(() => expect(screen.getByTestId("node-place")).toHaveTextContent("cut from main."));
  });

  it("starts without a repository, in an empty folder", async () => {
    const { api, canvas } = hosted();
    const node = api.addNode(canvas.id);
    render(<Card api={api} id={node.id} />);
    const user = userEvent.setup();
    await user.click(screen.getByRole("button", { name: "Repository" }));
    await user.click(screen.getByRole("option", { name: "No repository" }));
    expect(screen.queryByRole("button", { name: "From branch" })).not.toBeInTheDocument();
    expect(screen.getByTestId("node-place")).toHaveTextContent("It works in an empty folder of its own, on a Runner.");
    await user.click(screen.getByRole("button", { name: "Start" }));
    await screen.findByTestId("node-terminal");
    expect(started(api)).toMatchObject({ repository: null, branch: null, no_repository: true });
    expect(screen.getByTestId("node-header")).toHaveTextContent(/claude · sonnetTerminate$/);
  });

  it.each([
    ["outside any Project", null],
    ["in a Project without a repository", { ...ATLAS, members: [], primary_repo: undefined, source_branches: [] }],
  ])("has nothing to choose %s", async (_, project) => {
    const { api, canvas } = hosted(project);
    const node = api.addNode(canvas.id);
    render(<Card api={api} id={node.id} project={project} />);
    expect(screen.getByTestId("node-folder-empty")).toHaveTextContent("An empty folder of its own");
    expect(screen.getByTestId("node-folder-empty").querySelector("svg.lucide-folder-open")).toBeInTheDocument();
    expect(screen.queryByRole("textbox", { name: "Folder" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Repository" })).not.toBeInTheDocument();
    expect(screen.getByTestId("node-place")).toHaveTextContent("It works in an empty folder of its own, on a Runner.");
  });
});

describe("the form of a node where a folder may be chosen", () => {
  it("keeps its Folder, without a sentence, and starts there", async () => {
    const api = new FakeApi([ATLAS]);
    const node = api.addNode(api.add("Sprint board", ATLAS.id).id);
    render(<Card api={api} id={node.id} />);
    const folder = screen.getByRole("textbox", { name: "Folder" });
    expect(folder).toHaveAttribute("placeholder", "/srv/code/atlas-web");
    expect(screen.queryByRole("button", { name: "Repository" })).not.toBeInTheDocument();
    expect(screen.queryByTestId("node-place")).not.toBeInTheDocument();
    await userEvent.setup().type(folder, "/srv/ops{Enter}");
    await screen.findByTestId("node-terminal");
    expect(started(api)).toMatchObject({ folder: "/srv/ops" });
    expect(started(api)).not.toHaveProperty("repository");
  });

  it("keeps the copy a node was posed for from the CLI", async () => {
    const api = new FakeApi([ATLAS]);
    const place = { kind: "copy" as const, repository: null, branch: "develop" };
    const node = api.addNode(api.add("Sprint board", ATLAS.id).id, { branch: "develop", place });
    render(<Card api={api} id={node.id} />);
    expect(screen.getByRole("button", { name: "From branch" })).toHaveTextContent("develop");
  });
});

describe("a node no Runner has a place for", () => {
  async function waiting() {
    const { api, canvas } = hosted();
    const node = api.addNode(canvas.id);
    api.waits = true;
    await api.startNode(node.id, {});
    const run = `run-${node.id}`;
    api.runStore.set(run, { status: "waiting_for_runner", queue_rank: 2 });
    return { api, node, run };
  }

  it("says its place in the line, and may be cancelled", async () => {
    const { api, node } = await waiting();
    render(<Card api={api} id={node.id} details={null} showDetails={() => {}} />);
    await waitFor(() => expect(screen.getByTestId("node-state")).toHaveTextContent("Waiting for a place · 2nd"));
    const shown = screen.getByTestId("node-waiting");
    expect(shown).toHaveTextContent("Waiting for a Runner · 2nd in line");
    expect(shown).toHaveTextContent("It starts by itself when a place frees. You can leave this canvas.");
    const header = screen.getByTestId("node-header");
    expect(within(header).getAllByRole("button").map((button) => button.textContent)).toEqual(["Cancel"]);
    await userEvent.setup().click(screen.getByRole("button", { name: "Cancel" }));
    expect(api.calls).toContain(`terminateNode ${node.id}`);
    expect(await screen.findByTestId("node-ended")).toBeInTheDocument();
  });

  it("follows the line, then its preparation, then opens its terminal", async () => {
    vi.useFakeTimers();
    try {
      const { api, node, run } = await waiting();
      let set: (node: CanvasNode) => void = () => {};
      render(<Card api={api} id={node.id} expose={(s) => (set = s)} />);
      const settle = (ms = 0) => act(() => vi.advanceTimersByTimeAsync(ms));
      await settle();
      expect(screen.getByTestId("node-state")).toHaveTextContent("2nd");
      api.runStore.set(run, { status: "waiting_for_runner", queue_rank: 1 });
      await settle(RUN_POLL_MS);
      expect(screen.getByTestId("node-state")).toHaveTextContent("1st");

      api.runStore.set(run, { status: "preparing", preparation: { runner_name: "box-1", phase: "cloning" } });
      await settle(RUN_POLL_MS);
      expect(screen.getByTestId("node-state")).toHaveTextContent("Preparing");
      expect(screen.getByTestId("node-preparing")).toHaveTextContent("Preparing on box-1 · cloning atlas-web…");
      expect(screen.getByRole("button", { name: "Cancel" })).toBeInTheDocument();
      expect(screen.queryByTestId("session-terminal")).not.toBeInTheDocument();

      api.waits = false;
      const running = await api.relaunchNode(node.id);
      act(() => set(running));
      expect(screen.getByTestId("session-terminal")).toBeInTheDocument();
      expect(screen.getByRole("button", { name: "Terminate" })).toBeInTheDocument();
    } finally {
      vi.useRealTimers();
    }
  });

  it("waits without its place in the line when its Run cannot be read", async () => {
    const { api, node } = await waiting();
    api.runStore.clear();
    render(<Card api={api} id={node.id} />);
    await waitFor(() => expect(screen.getByTestId("node-waiting")).toHaveTextContent("Waiting for a RunnerIt starts"));
    expect(screen.getByTestId("node-state")).toHaveTextContent(/^Waiting for a place$/);
  });
});

describe("a node set aside", () => {
  async function aside(extra: Parameters<FakeApi["setAside"]>[2] = {}) {
    const { api, canvas } = hosted();
    const node = api.addNode(canvas.id, { name: "Naming ideas" });
    await api.startNode(node.id, {});
    api.screens.set(`run-${node.id}`, "\u001b[1mBoard, Desk, Wall\u001b[0m  \r\n\u001b[38;5;2m>\u001b[39m\n\n");
    api.setAside(node.id, "A place or a surface?", extra);
    api.calls = [];
    return { api, node };
  }

  it("keeps its last screen and its question, and resumes on an answer", async () => {
    const { api, node } = await aside();
    render(<Card api={api} id={node.id} />);
    expect(screen.getByTestId("node-state")).toHaveTextContent("Set aside");
    await waitFor(() => expect(screen.getByTestId("node-last-screen").textContent).toBe("Board, Desk, Wall\n>"));
    expect(screen.queryByTestId("session-terminal")).not.toBeInTheDocument();
    expect(screen.getByTestId("node-set-aside-text")).toHaveTextContent(
      "Set aside while it waited: its place went to others, its conversation is kept.",
    );
    expect(screen.getByTestId("node-question")).toHaveTextContent("A place or a surface?");
    for (const name of ["Full screen", "Terminate"]) expect(screen.getByRole("button", { name })).toBeInTheDocument();

    const answer = screen.getByRole("button", { name: "Answer" });
    expect(answer).toHaveAttribute("aria-disabled", "true");
    fireEvent.mouseEnter(answer);
    expect(screen.getByRole("tooltip")).toHaveTextContent("Write an answer first");
    fireEvent.mouseLeave(answer);
    const user = userEvent.setup();
    await user.type(screen.getByPlaceholderText("Answer to resume it"), "A surface");
    await user.click(screen.getByRole("button", { name: "Answer" }));
    expect(api.calls.filter((c) => c.startsWith("resumeNode"))).toEqual([`resumeNode ${node.id} "A surface"`]);
    expect(await screen.findByTestId("session-terminal")).toBeInTheDocument();
  });

  it("resumes without an answer, and says why it is refused, the answer kept", async () => {
    const { api, node } = await aside();
    render(<Card api={api} id={node.id} />);
    const user = userEvent.setup();
    api.refuseStart = "Its Runner is gone.";
    await user.type(screen.getByPlaceholderText("Answer to resume it"), "A surface{Enter}");
    expect(await screen.findByTestId("node-resume-error")).toHaveTextContent("Its Runner is gone.");
    expect(screen.getByPlaceholderText("Answer to resume it")).toHaveValue("A surface");
    api.refuseStart = null;
    await user.click(screen.getByRole("button", { name: "Resume" }));
    expect(api.calls.at(-1)).toBe(`resumeNode ${node.id} null`);
  });

  it("says its place in the line to resume, the answer kept", async () => {
    const { api, node } = await aside({ phase: "waiting", answered: true });
    api.runStore.set(`run-${node.id}`, { status: "awaiting_user", set_aside: { queue_rank: 3 } });
    render(<Card api={api} id={node.id} />);
    await waitFor(() =>
      expect(screen.getByTestId("node-set-aside-text")).toHaveTextContent(
        "Waiting for a Runner to resume · 3rd in line · your answer is kept",
      ),
    );
    expect(screen.queryByRole("button", { name: "Resume" })).not.toBeInTheDocument();
  });

  it("is read, not answered, by a reader", async () => {
    const { api, node } = await aside();
    render(<Card api={api} id={node.id} canWrite={false} />);
    await waitFor(() => expect(screen.getByTestId("node-last-screen")).toHaveTextContent("Board, Desk, Wall"));
    expect(screen.getByPlaceholderText("Answer to resume it")).toBeDisabled();
    const resume = screen.getByRole("button", { name: "Resume" });
    fireEvent.mouseEnter(resume);
    expect(screen.getByRole("tooltip")).toHaveTextContent(REFUSALS.write!);
  });

  it("is answered in full screen too", async () => {
    const { api, node } = await aside();
    render(<Card api={api} id={node.id} />);
    const user = userEvent.setup();
    await user.click(screen.getByRole("button", { name: "Full screen" }));
    const view = screen.getByTestId("node-full-screen-view");
    await user.type(within(view).getByPlaceholderText("Answer to resume it"), "Both{Enter}");
    expect(await within(view).findByTestId("session-terminal")).toBeInTheDocument();
  });
});

describe("a node the update stopped", () => {
  const ended = (api: FakeApi, canvas: string, extra: Partial<CanvasNode> = {}) =>
    api.addNode(canvas, {
      state: "ended",
      session: aSession({ run_id: null, end_reason: "terminated", outdated: true, stopped_by_update: true }),
      ...extra,
    });

  it("says so, and that Relaunch opens a new conversation in a copy", async () => {
    const { api, canvas } = hosted();
    const node = ended(api, canvas.id);
    render(<Card api={api} id={node.id} />);
    expect(screen.getByTestId("node-state")).toHaveTextContent("Ended");
    expect(screen.getByTestId("node-ended")).toHaveTextContent(
      "Stopped by the updateAgents now work on a Runner. Relaunch opens a new conversation with the same prompt, in a copy of atlas-web.",
    );
    await waitFor(() => expect(screen.getByTestId("node-header")).toHaveTextContent("claude · sonnet · atlas-web@main"));
    const relaunch = screen.getByRole("button", { name: "Relaunch" });
    expect(relaunch).toHaveAttribute("data-tone", "primary");
    await userEvent.setup().click(relaunch);
    expect(await screen.findByTestId("session-terminal")).toBeInTheDocument();
  });

  it("names an empty folder outside any Project, and no Runner where a folder may be chosen", () => {
    const { api, canvas } = hosted(null);
    const empty = ended(api, canvas.id);
    const { unmount } = render(<Card api={api} id={empty.id} project={null} />);
    expect(screen.getByTestId("node-ended")).toHaveTextContent("with the same prompt, in an empty folder of its own.");
    unmount();
    const free = new FakeApi([ATLAS]);
    const node = ended(free, free.add("Sprint board", ATLAS.id).id);
    render(<Card api={free} id={node.id} />);
    expect(screen.getByTestId("node-ended")).toHaveTextContent("with the same prompt, in its folder.");
    expect(screen.getByTestId("node-ended")).not.toHaveTextContent("Runner");
  });
});
