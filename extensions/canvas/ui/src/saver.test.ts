import { describe, expect, it } from "vitest";
import { ApiError, type StoredElement } from "./api";
import { SceneSaver, sendPending } from "./saver";

const el = (id: string, version: number, extra: Record<string, unknown> = {}): StoredElement => ({
  id,
  version,
  versionNonce: 7,
  type: "rectangle",
  isDeleted: false,
  ...extra,
});

describe("the save of a scene", () => {
  it("sends nothing for the scene just loaded", () => {
    const saver = new SceneSaver([el("a", 1)], [], null);
    expect(SceneSaver.empty(saver.pending([el("a", 1)], {}, null))).toBe(true);
  });

  it("sends the new and changed elements, deleted ones included, once", () => {
    const saver = new SceneSaver([el("a", 1), el("b", 1)], [], null);
    const pending = saver.pending([el("a", 2), el("b", 1), el("c", 1), el("d", 3, { isDeleted: true })], {}, null);
    expect(pending.elements.map((e) => e.id)).toEqual(["a", "c", "d"]);
    saver.confirm(pending);
    expect(SceneSaver.empty(saver.pending([el("a", 2), el("b", 1), el("c", 1), el("d", 3, { isDeleted: true })], {}, null))).toBe(
      true,
    );
  });

  it("sees an element Excalidraw mutated in place", () => {
    // An image gets its file and its size once loaded, on the same object.
    const image = el("i1", 1, { type: "image", status: "pending" });
    const saver = new SceneSaver([], [], null);
    saver.confirm(saver.pending([image], {}, null));
    Object.assign(image, { version: 2, status: "saved", fileId: "f1" });
    const pending = saver.pending([image], {}, null);
    expect(pending.elements).toEqual([expect.objectContaining({ id: "i1", version: 2, status: "saved" })]);
  });

  it("sends again an element whose version no longer moves, by its fresh nonce", () => {
    // Past 2^53 - 1 a browser counts 2^53 + 1 as 2^53: only the nonce tells a change.
    const max = Number.MAX_SAFE_INTEGER;
    const saver = new SceneSaver([el("a", max)], [], null);
    expect(SceneSaver.empty(saver.pending([el("a", max)], {}, null))).toBe(true);
    const first = saver.pending([el("a", max + 1, { versionNonce: 8 })], {}, null);
    expect(first.elements.map((e) => e.id)).toEqual(["a"]);
    saver.confirm(first);
    expect(SceneSaver.empty(saver.pending([el("a", max + 1, { versionNonce: 8 })], {}, null))).toBe(true);
    const second = saver.pending([el("a", max + 2, { versionNonce: 9 })], {}, null);
    expect(second.elements.map((e) => e.id)).toEqual(["a"]);
  });

  it("sends an element gone from the scene as deleted, a newer copy", () => {
    // Opening a file replaces the scene without marking the old elements deleted.
    const saver = new SceneSaver([el("old", 4)], [], null);
    const pending = saver.pending([el("new", 1)], {}, null);
    const gone = pending.elements.find((e) => e.id === "old");
    expect(gone).toMatchObject({ isDeleted: true, version: 5 });
    saver.confirm(pending);
    expect(SceneSaver.empty(saver.pending([el("new", 1)], {}, null))).toBe(true);
  });

  it("uploads an image once, and only one the scene uses", () => {
    const saver = new SceneSaver([], ["known"], null);
    const files = {
      known: { id: "known", mimeType: "image/png", dataURL: "data:image/png;base64,AA==" },
      fresh: { id: "fresh", mimeType: "image/png", dataURL: "data:image/png;base64,AA==" },
      unused: { id: "unused", mimeType: "image/png", dataURL: "data:image/png;base64,AA==" },
    };
    const scene = [el("i1", 1, { type: "image", fileId: "fresh" }), el("i2", 1, { type: "image", fileId: "known" })];
    const pending = saver.pending(scene, files, null);
    expect(pending.files.map((f) => f.id)).toEqual(["fresh"]);
    saver.confirm(pending);
    expect(saver.pending(scene, files, null).files).toEqual([]);
  });

  it("no longer sends an image the daemon refused, and still sends the elements", () => {
    const saver = new SceneSaver([], [], null);
    const files = { empty: { id: "empty", mimeType: "image/png", dataURL: "data:image/png;base64," } };
    const scene = [el("i1", 1, { type: "image", fileId: "empty" }), el("r1", 1)];
    saver.refuse("empty");
    const pending = saver.pending(scene, files, null);
    expect(pending.files).toEqual([]);
    expect(pending.elements.map((e) => e.id)).toEqual(["i1", "r1"]);
  });

  it("sends a local element one version above the daemon's copy it does not beat", () => {
    // A file opened over a deleted element of the same id, at a lower version.
    const saver = new SceneSaver([el("r1", 9, { isDeleted: true })], [], null);
    const reopened = el("r1", 3);
    const pending = saver.pending([reopened], {}, null);
    expect(pending.elements).toEqual([expect.objectContaining({ id: "r1", version: 10, isDeleted: false })]);
    saver.confirm(pending);
    expect(SceneSaver.empty(saver.pending([reopened], {}, null))).toBe(true);
    // Its next local change goes above the daemon's copy again.
    expect(saver.pending([el("r1", 4)], {}, null).elements[0].version).toBe(11);
  });

  it("sends the background only when it changed, Excalidraw's white by default", () => {
    expect(new SceneSaver([], [], null).pending([], {}, "#ffffff").background).toBeNull();
    const saver = new SceneSaver([], [], "#ffffff");
    expect(saver.pending([], {}, "#ffffff").background).toBeNull();
    const pending = saver.pending([], {}, "#fff9db");
    expect(pending.background).toBe("#fff9db");
    saver.confirm(pending);
    expect(saver.pending([], {}, "#fff9db").background).toBeNull();
  });
});

describe("what others saved", () => {
  it("is never sent back, its images never uploaded", () => {
    const saver = new SceneSaver([el("a", 1)], [], null);
    const remote = [el("a", 4), el("i1", 1, { type: "image", fileId: "theirs" })];
    saver.acknowledge(remote, "#ffc9c9");
    const files = { theirs: { id: "theirs", mimeType: "image/png", dataURL: "data:image/png;base64,AA==" } };
    expect(SceneSaver.empty(saver.pending(remote, files, "#ffc9c9"))).toBe(true);
  });

  it("does not hide a later local change", () => {
    const saver = new SceneSaver([], [], null);
    saver.acknowledge([el("a", 4)]);
    expect(saver.pending([el("a", 5)], {}, null).elements.map((e) => e.version)).toEqual([5]);
  });
});

describe("the sending of a save", () => {
  const files = {
    empty: { id: "empty", mimeType: "image/png", dataURL: "data:image/png;base64," },
    ok: { id: "ok", mimeType: "image/png", dataURL: "data:image/png;base64,AA==" },
  };
  const scene = [el("i1", 1, { type: "image", fileId: "empty" }), el("i2", 1, { type: "image", fileId: "ok" }), el("r1", 1)];

  it("leaves out an image the daemon refuses, saves the rest and says why", async () => {
    const saver = new SceneSaver([], [], null);
    const sent: string[] = [];
    const { refused, sceneVersion } = await sendPending(saver, saver.pending(scene, files, null), {
      file: async (f) => {
        if (f.id === "empty") throw new ApiError("a file holds from 1 byte to 25 MB", "invalid", 400);
        sent.push(`file ${f.id}`);
      },
      scene: async (elements) => {
        sent.push(`scene ${elements.map((e) => e.id).join(",")}`);
        return { scene_version: 8 };
      },
    });
    expect(refused).toEqual(["a file holds from 1 byte to 25 MB"]);
    expect(sceneVersion).toBe(8);
    expect(sent).toEqual(["file ok", "scene i1,i2,r1"]);
    expect(SceneSaver.empty(saver.pending(scene, files, null))).toBe(true);
  });

  it("hands back the stored copies that beat it, saved once the scene takes them", async () => {
    const saver = new SceneSaver([el("a", 2)], [], null);
    const mine = el("a", 3, { versionNonce: 900, strokeColor: "#ff0000" });
    const theirs = el("a", 3, { versionNonce: 100, strokeColor: "#0000ff" });
    const { stale } = await sendPending(saver, saver.pending([mine], {}, null), {
      file: async () => {},
      scene: async () => ({ scene_version: 2, stale: [theirs] }),
    });
    expect(stale).toEqual([theirs]);
    // The scene took their copy (Board acknowledges what it keeps): nothing to send back.
    saver.acknowledge([theirs]);
    expect(SceneSaver.empty(saver.pending([theirs], {}, null))).toBe(true);
  });

  it("sends again, above the daemon's copy, an element changed while its save was answered stale", async () => {
    // Sent v10; meanwhile the scene went to v11 (nonce 3), and the daemon holds
    // v11 (nonce 7) from another. The scene keeps its own copy (lower nonce).
    const saver = new SceneSaver([el("a", 9)], [], null);
    const sent = saver.pending([el("a", 10)], {}, null);
    const theirs = el("a", 11, { versionNonce: 7 });
    await sendPending(saver, sent, { file: async () => {}, scene: async () => ({ scene_version: 2, stale: [theirs] }) });
    const local = el("a", 11, { versionNonce: 3 });
    const again = saver.pending([local], {}, null);
    expect(again.elements).toHaveLength(1);
    expect(again.elements[0].version).toBe(12);
  });

  it("keeps everything for the next save when the daemon cannot be reached", async () => {
    const saver = new SceneSaver([], [], null);
    await expect(
      sendPending(saver, saver.pending(scene, files, null), {
        file: async () => {
          throw new TypeError("Failed to fetch");
        },
        scene: async () => ({ scene_version: 1 }),
      }),
    ).rejects.toThrow("Failed to fetch");
    expect(saver.pending(scene, files, null).files.map((f) => f.id)).toEqual(["empty", "ok"]);
  });

  it("names no version when only images were sent", async () => {
    const saver = new SceneSaver([el("i2", 1, { type: "image", fileId: "ok" })], [], null);
    const { sceneVersion } = await sendPending(saver, saver.pending([el("i2", 1, { type: "image", fileId: "ok" })], files, null), {
      file: async () => {},
      scene: async () => ({ scene_version: 1 }),
    });
    expect(sceneVersion).toBeNull();
  });
});
