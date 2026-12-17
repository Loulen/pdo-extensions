import { describe, expect, it } from "vitest";
import type { Project } from "./api";
import { dataUrlToBytes, groupCanvases, initialScreen, pathOf, restoredScreen, screenOf, timeAgo } from "./model";
import { FakeApi } from "./test/fakeApi";

const projects: Project[] = [
  { id: "p-pdo", name: "pdo-extensions", members: ["/code/pdo-extensions", "/code/pdo"], primary_repo: "/code/pdo-extensions" },
  { id: "p-infra", name: "Infra", members: ["/code/infra"] },
  { id: "p-empty", name: "Empty", members: [] },
];

describe("the sidebar's groups", () => {
  it("has « No project », even with no canvas", () => {
    expect(groupCanvases([], projects)).toEqual([{ key: "__none__", projectId: null, label: "No project", canvases: [] }]);
  });

  it("follows the core's order of the projects, then « No project », canvases by name", () => {
    const api = new FakeApi(projects);
    api.add("Scratchpad");
    api.add("Sign-up revamp", "p-infra");
    api.add("Canvas architecture", "p-pdo");
    api.add("Agent cockpit", "p-pdo");
    const groups = groupCanvases(api.store, projects);
    expect(groups.map((g) => [g.label, g.canvases.map((c) => c.name)])).toEqual([
      ["pdo-extensions", ["Agent cockpit", "Canvas architecture"]],
      ["Infra", ["Sign-up revamp"]],
      ["No project", ["Scratchpad"]],
    ]);
  });

  it("keeps a canvas of a project the core does not list, by its name", () => {
    const api = new FakeApi([]);
    api.add("Secret", "p-x", { project_name: "Hidden" });
    expect(groupCanvases(api.store, []).map((g) => g.label)).toEqual(["Hidden", "No project"]);
  });
});

describe("an image", () => {
  it("reads an image's bytes from its data URL", () => {
    const { mimeType, bytes } = dataUrlToBytes(`data:image/png;base64,${btoa("\x89PNG")}`);
    expect(mimeType).toBe("image/png");
    expect([...bytes]).toEqual([0x89, 0x50, 0x4e, 0x47]);
    const svg = dataUrlToBytes("data:image/svg+xml,%3Csvg%2F%3E");
    expect(svg.mimeType).toBe("image/svg+xml");
    expect(new TextDecoder().decode(svg.bytes)).toBe("<svg/>");
  });
});

describe("the page's paths", () => {
  it("open a canvas, the trash, or nothing", () => {
    expect(screenOf("")).toEqual({ kind: "home" });
    expect(screenOf("trash")).toEqual({ kind: "trash" });
    expect(screenOf("c-12")).toEqual({ kind: "canvas", id: "c-12" });
    expect(pathOf({ kind: "canvas", id: "c 1" })).toBe("c%201");
    expect(screenOf(pathOf({ kind: "canvas", id: "c 1" }))).toEqual({ kind: "canvas", id: "c 1" });
  });

  it("say when a canvas was deleted", () => {
    const now = new Date("2026-10-28T12:00:00Z");
    expect(timeAgo("2026-10-28T11:59:30Z", now)).toBe("just now");
    expect(timeAgo("2026-10-28T11:55:00Z", now)).toBe("5 min ago");
    expect(timeAgo("2026-10-28T09:00:00Z", now)).toBe("3 h ago");
    expect(timeAgo("2026-10-26T12:00:00Z", now)).toBe("2 days ago");
  });
});

describe("the last Canvas, reopened from the icon", () => {
  it("reopens the last Canvas when the page opens without a path", () => {
    expect(initialScreen("", "c1")).toEqual({ screen: { kind: "canvas", id: "c1" }, restoring: "c1" });
  });

  it("lets a deep link win over the last Canvas", () => {
    expect(initialScreen("trash", "c1")).toEqual({ screen: { kind: "trash" }, restoring: null });
    expect(initialScreen("c2", "c1")).toEqual({ screen: { kind: "canvas", id: "c2" }, restoring: null });
  });

  it("opens the home when no Canvas is remembered", () => {
    expect(initialScreen("", null)).toEqual({ screen: { kind: "home" }, restoring: null });
  });

  it("settles a restore once the list is read: the Canvas if listed, else the home", () => {
    const api = new FakeApi([]);
    const c1 = api.add("Sketch");
    expect(restoredScreen("c1", null)).toBeNull();
    expect(restoredScreen("c1", [c1])).toEqual({ kind: "canvas", id: "c1" });
    expect(restoredScreen("c1", [])).toEqual({ kind: "home" });
  });
});
