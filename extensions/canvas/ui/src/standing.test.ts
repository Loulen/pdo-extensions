// How a node stands and where it works, in words (ACD-723).
import { describe, expect, it } from "vitest";
import type { RepoBranches } from "./api";
import { branchName, defaultBranch, repositoryName } from "./place";
import { followsRun, ordinal, preparingTitle, screenText, standingOf } from "./standing";
import { aNode, aSession } from "./test/nodeBoard";

describe("how a node stands", () => {
  const starting = (waiting: boolean) =>
    aNode({ state: "starting", session: aSession({ waiting: waiting ? { reason: "Full." } : null }) });

  it("is what its Run says once read, its session until then", () => {
    expect(standingOf(starting(true), undefined)).toBe("waiting");
    expect(standingOf(starting(true), null)).toBe("waiting");
    expect(standingOf(starting(true), { status: "preparing" })).toBe("preparing");
    expect(standingOf(starting(false), undefined)).toBe("preparing");
    expect(standingOf(starting(false), { status: "waiting_for_runner" })).toBe("waiting");
    expect(standingOf(starting(false), { status: "running" })).toBe("starting");
    expect(standingOf(starting(false), null)).toBe("starting");
    expect(standingOf(aNode({ state: "starting", session: aSession({ run_id: null }) }))).toBe("starting");
  });

  it("reads its Run only while it says more than its session", () => {
    const aside = (phase: "set_aside" | "waiting") => aSession({ set_aside: { since: "", phase } });
    expect(followsRun(starting(false))).toBe(true);
    expect(followsRun(aNode({ state: "awaiting_user", session: aside("waiting") }))).toBe(true);
    expect(followsRun(aNode({ state: "awaiting_user", session: aside("set_aside") }))).toBe(false);
    expect(followsRun(aNode({ state: "running", session: aSession() }))).toBe(false);
    expect(followsRun(aNode({ state: "ended", session: aSession() }))).toBe(false);
    expect(followsRun(aNode())).toBe(false);
  });

  it("counts its place in the line in English", () => {
    expect([1, 2, 3, 4, 11, 12, 13, 21, 102, 111].map(ordinal)).toEqual([
      "1st", "2nd", "3rd", "4th", "11th", "12th", "13th", "21st", "102nd", "111th",
    ]);
  });

  it("names what its Runner prepares", () => {
    const on = (phase: "cloning" | "provisioning", no_repo = false) => ({
      status: "preparing",
      preparation: { runner_name: "box-1", phase, no_repo },
    });
    expect(preparingTitle(undefined, "api")).toBe("Preparing");
    expect(preparingTitle(on("cloning"), "api")).toBe("Preparing on box-1 · cloning api…");
    expect(preparingTitle(on("cloning", true), null)).toBe("Preparing on box-1 · making its folder…");
    expect(preparingTitle(on("provisioning"), "api")).toBe("Preparing on box-1 · provisioning…");
  });

  it("leaves a kept screen its text alone", () => {
    const esc = "\u001b";
    expect(screenText(`${esc}]0;title\u0007${esc}[1;38;2;1;2;3mHi${esc}[0m   \r\n  ${esc}(Bthere${esc}[K\n\n \n`)).toBe("Hi\n  there");
  });
});

describe("where a node works", () => {
  it("names a repository by its folder, with its parent's when two have the same", () => {
    expect(repositoryName("/srv/acme/api")).toBe("api");
    expect(repositoryName("https://git.example.com/acme/api.git")).toBe("api");
    expect(repositoryName("/srv/acme/api", ["/srv/acme/api", "/srv/beta/api"])).toBe("acme/api");
  });

  it("names a branch without its remote, a local one in full", () => {
    const list: RepoBranches = {
      branches: [
        { name: "feature/x", kind: "local" },
        { name: "origin/feature/y", kind: "remote" },
      ],
      default_source: { name: "origin/feature/y", local: null },
    };
    expect(branchName("feature/x", list)).toBe("feature/x");
    expect(branchName("origin/feature/y", list)).toBe("feature/y");
    expect(branchName(null, list)).toBe("feature/y");
    expect(defaultBranch({ branches: [], default_source: null })).toBeNull();
    expect(defaultBranch(null)).toBeNull();
    expect(branchName("main", undefined)).toBe("main");
  });
});
