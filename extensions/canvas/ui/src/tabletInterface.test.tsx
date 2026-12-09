// The Interface tablette (CAN-18): the board sets the flag the patched
// Excalidraw reads before Excalidraw mounts, then switches at once, without a
// reload, by a `resize` of the window; the board gone, Excalidraw chooses again.
import { act, render } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { TABLET_FLAG, useTabletInterface } from "./tabletInterface";
import { useBrowserSetting, writeSetting } from "./browserSettings";

/** A board: its setting, then Excalidraw under it, which reads the flag as it mounts. */
function Board({ seen }: { seen: (boolean | undefined)[] }) {
  useTabletInterface(useBrowserSetting("tabletInterface") === true);
  return <Excalidraw seen={seen} />;
}
function Excalidraw({ seen }: { seen: (boolean | undefined)[] }) {
  seen.push(window[TABLET_FLAG]);
  return null;
}

afterEach(() => {
  localStorage.clear();
  delete window[TABLET_FLAG];
});

describe("the Interface tablette", () => {
  it("is imposed before Excalidraw mounts, when this browser chose it", () => {
    writeSetting("tabletInterface", true);
    const seen: (boolean | undefined)[] = [];
    render(<Board seen={seen} />);
    expect(seen[0]).toBe(true);
  });

  it("is left to Excalidraw while not chosen, without a resize at mount", () => {
    const resize = vi.fn();
    window.addEventListener("resize", resize);
    const seen: (boolean | undefined)[] = [];
    render(<Board seen={seen} />);
    window.removeEventListener("resize", resize);
    expect(seen[0]).toBe(false);
    expect(resize).not.toHaveBeenCalled();
  });

  it("switches at once both ways: the flag, then a resize for Excalidraw to compute its interface again", () => {
    const flags: (boolean | undefined)[] = [];
    const resize = vi.fn(() => flags.push(window[TABLET_FLAG]));
    window.addEventListener("resize", resize);
    render(<Board seen={[]} />);
    act(() => writeSetting("tabletInterface", true));
    act(() => writeSetting("tabletInterface", false));
    window.removeEventListener("resize", resize);
    expect(flags).toEqual([true, false]);
  });

  it("gives the choice back to Excalidraw once the board is gone", () => {
    writeSetting("tabletInterface", true);
    const { unmount } = render(<Board seen={[]} />);
    expect(window[TABLET_FLAG]).toBe(true);
    unmount();
    expect(window[TABLET_FLAG]).toBe(false);
  });
});
