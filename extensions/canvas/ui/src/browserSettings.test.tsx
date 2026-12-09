// The settings of this browser (CAN-14): in its local storage, one key per
// setting, read before the board mounts, applied at once, never sent.
import { act, render, renderHook } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import {
  detectPen,
  lowLatencyInk,
  PEN_KEY,
  penDetected,
  readSetting,
  settingKey,
  useBrowserSetting,
  useLowLatencyInk,
  writeSetting,
} from "./browserSettings";

afterEach(() => localStorage.clear());

describe("a setting of this browser", () => {
  it("is unchosen until this browser chooses it, then kept in its local storage, one key each", () => {
    expect(readSetting("latencyMeasures")).toBeNull();
    writeSetting("latencyMeasures", true);
    writeSetting("tabletInterface", false);
    expect(localStorage.getItem(settingKey("latencyMeasures"))).toBe("true");
    expect(localStorage.getItem(settingKey("tabletInterface"))).toBe("false");
    expect(readSetting("latencyMeasures")).toBe(true);
    expect(readSetting("tabletInterface")).toBe(false);
    expect(readSetting("lowLatencyInk")).toBeNull();
    writeSetting("latencyMeasures", null);
    expect(localStorage.getItem(settingKey("latencyMeasures"))).toBeNull();
    expect(readSetting("latencyMeasures")).toBeNull();
  });

  it("reads anything else than true or false as unchosen", () => {
    localStorage.setItem(settingKey("lowLatencyInk"), "yes");
    expect(readSetting("lowLatencyInk")).toBeNull();
  });

  it("is read at the first render, before anything mounts under it", () => {
    writeSetting("latencyMeasures", true);
    const seen: (boolean | null)[] = [];
    function Board() {
      seen.push(useBrowserSetting("latencyMeasures"));
      return null;
    }
    render(<Board />);
    expect(seen[0]).toBe(true);
  });

  it("applies a change at once, from this page or another tab of the browser", () => {
    const { result } = renderHook(() => useBrowserSetting("latencyMeasures"));
    expect(result.current).toBeNull();
    act(() => writeSetting("latencyMeasures", true));
    expect(result.current).toBe(true);
    act(() => {
      localStorage.setItem(settingKey("latencyMeasures"), "false");
      window.dispatchEvent(new StorageEvent("storage", { key: settingKey("latencyMeasures") }));
    });
    expect(result.current).toBe(false);
  });

  it("is never sent anywhere: it lives under the canvas's own keys only", () => {
    writeSetting("tabletInterface", true);
    writeSetting("lowLatencyInk", false);
    writeSetting("latencyMeasures", true);
    const keys = Array.from({ length: localStorage.length }, (_, i) => localStorage.key(i));
    expect(keys.sort()).toEqual(["pdo.canvas.latencyMeasures", "pdo.canvas.lowLatencyInk", "pdo.canvas.tabletInterface"]);
  });
});

describe("« Low-latency ink » as it applies", () => {
  it("follows the pen until this browser chooses, then the choice", () => {
    expect(lowLatencyInk(null, false)).toEqual({ on: false, auto: false });
    expect(lowLatencyInk(null, true)).toEqual({ on: true, auto: true });
    expect(lowLatencyInk(false, true)).toEqual({ on: false, auto: false });
    expect(lowLatencyInk(true, false)).toEqual({ on: true, auto: false });
  });

  it("remembers a pen once seen, in this browser", () => {
    expect(penDetected()).toBe(false);
    detectPen();
    expect(penDetected()).toBe(true);
    expect(localStorage.getItem(PEN_KEY)).toBe("true");
  });

  it("applies the pen detected at once", () => {
    const { result } = renderHook(() => useLowLatencyInk());
    expect(result.current).toEqual({ on: false, auto: false });
    act(() => detectPen());
    expect(result.current).toEqual({ on: true, auto: true });
    act(() => writeSetting("lowLatencyInk", false));
    expect(result.current).toEqual({ on: false, auto: false });
  });
});
