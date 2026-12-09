// The group « This browser » of the ☰ menu (CAN-15, CAN-17, CAN-18): « Tablet
// interface », « Low-latency ink » and « Latency measures », each a switch,
// toggled by a click on the row or on the switch, kept for this browser.
import type { HTMLAttributes, ReactNode } from "react";
import { act, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import BrowserSettingsItems from "./BrowserSettingsItems";
import { detectPen, readSetting } from "./browserSettings";

/** Excalidraw's menu parts, as plain blocks. */
function Group({ title, children }: { title: string; children: ReactNode }) {
  return (
    <div data-testid="group">
      <p>{title}</p>
      {children}
    </div>
  );
}
function Item({ children, ...rest }: { children: ReactNode } & HTMLAttributes<HTMLDivElement>) {
  return <div {...rest}>{children}</div>;
}

afterEach(() => localStorage.clear());

describe("the group « This browser »", () => {
  it("holds « Tablet interface », « Low-latency ink » then « Latency measures », off until this browser turns them on", () => {
    render(<BrowserSettingsItems Group={Group} Item={Item} />);
    expect(screen.getByTestId("group")).toHaveTextContent(/^This browserTablet interfaceLow-latency inkLatency measures$/);
    expect(screen.getByRole("switch", { name: "Tablet interface" })).toHaveAttribute("aria-checked", "false");
    expect(screen.getByRole("switch", { name: "Latency measures" })).toHaveAttribute("aria-checked", "false");
  });

  it("toggles « Tablet interface » on a click of its row or its switch, for this browser only", () => {
    render(<BrowserSettingsItems Group={Group} Item={Item} />);
    fireEvent.click(screen.getByText("Tablet interface"));
    expect(screen.getByRole("switch", { name: "Tablet interface" })).toHaveAttribute("aria-checked", "true");
    expect(readSetting("tabletInterface")).toBe(true);
    expect(readSetting("latencyMeasures")).toBeNull();
    fireEvent.click(screen.getByRole("switch", { name: "Tablet interface" }));
    expect(readSetting("tabletInterface")).toBe(false);
    expect(screen.getByRole("switch", { name: "Tablet interface" })).toHaveAttribute("aria-checked", "false");
  });

  it("toggles it on a click of the row, and keeps it for this browser", () => {
    render(<BrowserSettingsItems Group={Group} Item={Item} />);
    fireEvent.click(screen.getByText("Latency measures"));
    expect(screen.getByRole("switch", { name: "Latency measures" })).toHaveAttribute("aria-checked", "true");
    expect(readSetting("latencyMeasures")).toBe(true);
    fireEvent.click(screen.getByText("Latency measures").closest("[data-testid='browser-setting']")!);
    expect(readSetting("latencyMeasures")).toBe(false);
  });

  it("toggles it once on a click of the switch itself", () => {
    render(<BrowserSettingsItems Group={Group} Item={Item} />);
    fireEvent.click(screen.getByRole("switch", { name: "Latency measures" }));
    expect(readSetting("latencyMeasures")).toBe(true);
    expect(screen.getByRole("switch", { name: "Latency measures" })).toHaveAttribute("aria-checked", "true");
  });

  it("reads the choices already made, at its first render", () => {
    localStorage.setItem("pdo.canvas.latencyMeasures", "true");
    localStorage.setItem("pdo.canvas.tabletInterface", "true");
    render(<BrowserSettingsItems Group={Group} Item={Item} />);
    expect(screen.getByRole("switch", { name: "Latency measures" })).toHaveAttribute("aria-checked", "true");
    expect(screen.getByRole("switch", { name: "Tablet interface" })).toHaveAttribute("aria-checked", "true");
  });
});

describe("« Low-latency ink »", () => {
  const ink = () => screen.getByRole("switch", { name: "Low-latency ink" });
  const row = () => screen.getByText("Low-latency ink").closest("[data-testid='browser-setting']")!;

  it("is off while no pen drew in this browser", () => {
    render(<BrowserSettingsItems Group={Group} Item={Item} />);
    expect(ink()).toHaveAttribute("aria-checked", "false");
    expect(row()).not.toHaveTextContent("auto");
  });

  it("turns on by itself once a pen is detected, saying « auto », and stays so at the next load", () => {
    const { unmount } = render(<BrowserSettingsItems Group={Group} Item={Item} />);
    act(() => detectPen());
    expect(ink()).toHaveAttribute("aria-checked", "true");
    expect(row()).toHaveTextContent(/^Low-latency inkauto$/);
    expect(readSetting("lowLatencyInk")).toBeNull();
    unmount();
    render(<BrowserSettingsItems Group={Group} Item={Item} />);
    expect(ink()).toHaveAttribute("aria-checked", "true");
    expect(row()).toHaveTextContent("auto");
  });

  it("keeps the choice of this browser once toggled: off despite the pen, without « auto », after a reload too", () => {
    detectPen();
    const { unmount } = render(<BrowserSettingsItems Group={Group} Item={Item} />);
    fireEvent.click(row());
    expect(ink()).toHaveAttribute("aria-checked", "false");
    expect(row()).not.toHaveTextContent("auto");
    expect(readSetting("lowLatencyInk")).toBe(false);
    unmount();
    render(<BrowserSettingsItems Group={Group} Item={Item} />);
    expect(ink()).toHaveAttribute("aria-checked", "false");
    fireEvent.click(ink());
    expect(readSetting("lowLatencyInk")).toBe(true);
    expect(row()).not.toHaveTextContent("auto");
  });

  it("can be turned on without a pen", () => {
    render(<BrowserSettingsItems Group={Group} Item={Item} />);
    fireEvent.click(ink());
    expect(ink()).toHaveAttribute("aria-checked", "true");
    expect(readSetting("lowLatencyInk")).toBe(true);
  });

  it("is absent in view mode, where nothing is drawn", () => {
    detectPen();
    render(<BrowserSettingsItems Group={Group} Item={Item} readOnly />);
    expect(screen.queryByText("Low-latency ink")).toBeNull();
    expect(screen.getByTestId("group")).toHaveTextContent(/^This browserTablet interfaceLatency measures$/);
  });
});
