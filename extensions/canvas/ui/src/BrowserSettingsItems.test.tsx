// The group « This browser » of the ☰ menu (CAN-15): « Latency measures », a
// switch, toggled by a click on the row or on the switch, kept for this
// browser.
import type { HTMLAttributes, ReactNode } from "react";
import { fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import BrowserSettingsItems from "./BrowserSettingsItems";
import { readSetting } from "./browserSettings";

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
  it("holds « Latency measures », off until this browser turns it on", () => {
    render(<BrowserSettingsItems Group={Group} Item={Item} />);
    expect(screen.getByTestId("group")).toHaveTextContent(/^This browserLatency measures$/);
    expect(screen.getByRole("switch", { name: "Latency measures" })).toHaveAttribute("aria-checked", "false");
  });

  it("toggles it on a click of the row, and keeps it for this browser", () => {
    render(<BrowserSettingsItems Group={Group} Item={Item} />);
    fireEvent.click(screen.getByText("Latency measures"));
    expect(screen.getByRole("switch", { name: "Latency measures" })).toHaveAttribute("aria-checked", "true");
    expect(readSetting("latencyMeasures")).toBe(true);
    fireEvent.click(screen.getByTestId("browser-setting"));
    expect(readSetting("latencyMeasures")).toBe(false);
  });

  it("toggles it once on a click of the switch itself", () => {
    render(<BrowserSettingsItems Group={Group} Item={Item} />);
    fireEvent.click(screen.getByRole("switch", { name: "Latency measures" }));
    expect(readSetting("latencyMeasures")).toBe(true);
    expect(screen.getByRole("switch", { name: "Latency measures" })).toHaveAttribute("aria-checked", "true");
  });

  it("reads the choice already made, at its first render", () => {
    localStorage.setItem("pdo.canvas.latencyMeasures", "true");
    render(<BrowserSettingsItems Group={Group} Item={Item} />);
    expect(screen.getByRole("switch", { name: "Latency measures" })).toHaveAttribute("aria-checked", "true");
  });
});
