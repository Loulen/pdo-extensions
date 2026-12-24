import { afterEach, expect, it, vi } from "vitest";
import { httpApi } from "./api";

const answer = (status: number, body: string) => vi.stubGlobal("fetch", vi.fn(async () => new Response(status === 204 ? null : body, { status })));
afterEach(() => vi.unstubAllGlobals());

it("reads a refusal as its sentence, never as its technical reason", async () => {
  answer(403, JSON.stringify({ error: "operation_refused", message: "operation refused: r", reason: "r", sentence: "Ask Ana." }));
  await expect(httpApi.open("One", "p1")).rejects.toMatchObject({ message: "Ask Ana.", slug: "operation_refused" });
  answer(403, "{}");
  await expect(httpApi.addHarness()).rejects.toThrow("You don't have the rights to do this.");
});

it("reads any other error as its message, or by its status", async () => {
  answer(409, JSON.stringify({ error: "name_taken", message: "A room already has this name." }));
  await expect(httpApi.open("One", "p1")).rejects.toMatchObject({ message: "A room already has this name.", slug: "name_taken" });
  answer(502, "<html>");
  await expect(httpApi.rooms()).rejects.toThrow("PDO answered with the error 502.");
});

it("takes an answer without a body", async () => {
  answer(204, "");
  await expect(httpApi.remove("a/b")).resolves.toBeUndefined();
  expect(fetch).toHaveBeenCalledWith("/ext/room/v1/rooms/a%2Fb", { method: "DELETE" });
});
