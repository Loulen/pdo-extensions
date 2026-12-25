// The group « This browser » of Excalidraw's ☰ menu (CAN-14, design of node
// 1QGsy5qV): the settings of this browser (browserSettings.ts), each a row
// with its icon, its label and a switch at the right. A click on the row or
// on the switch toggles it and leaves the menu open. Shown in view mode too,
// but for « Low-latency ink » (nothing to draw there).
// « Tablet interface » (CAN-18) imposes the Interface tablette;
// « Low-latency ink » (CAN-17) is on by default once a pen drew here, « auto »
// until this browser chooses;
// « Latency measures » (CAN-15) shows the pill of the Mesures de latence.
//
// Excalidraw's menu parts are handed in by the board (`MainMenu.Group`,
// `MainMenu.ItemCustom`): this module, and its tests, never load Excalidraw.
// An item of its own (`MainMenu.Item`) is a button, which cannot hold the
// switch (a button too).
import type { ComponentType, HTMLAttributes, MouseEvent, ReactNode } from "react";
import { Gauge, PenLine, Tablet } from "lucide-react";
import { Switch } from "@pdo/extension-ui";
import { useBrowserSetting, useLowLatencyInk, writeSetting } from "./browserSettings";

export interface MenuParts {
  Group: ComponentType<{ title: string; children: ReactNode }>;
  Item: ComponentType<{ className?: string; children: ReactNode } & HTMLAttributes<HTMLDivElement>>;
}

/** The icon of a row: a `lucide-react` icon. */
type RowIcon = ComponentType<{ size?: number; strokeWidth?: number; "aria-hidden"?: boolean }>;

/** One setting of the group: a click anywhere on the row toggles it. */
export function SettingItem({
  Item,
  icon: Icon,
  label,
  mention,
  checked,
  onChange,
}: {
  Item: MenuParts["Item"];
  icon: RowIcon;
  label: string;
  /** A word after the label, dimmed (« auto »). */
  mention?: string;
  checked: boolean;
  onChange: (checked: boolean) => void;
}) {
  const onRow = (e: MouseEvent<HTMLDivElement>) => {
    // The switch toggles on its own click.
    if ((e.target as Element).closest('[role="switch"]')) return;
    onChange(!checked);
  };
  return (
    <Item className="pdo-browser-setting" onClick={onRow} data-testid="browser-setting">
      <div className="dropdown-menu-item__icon">
        <Icon size={16} strokeWidth={1.75} aria-hidden />
      </div>
      <div className="dropdown-menu-item__text">
        <span>
          {label}
          {mention && <span className="ml-2 text-xs text-text-3">{mention}</span>}
        </span>
      </div>
      <span className="ml-auto flex shrink-0 items-center">
        <Switch checked={checked} onChange={onChange} label={label} />
      </span>
    </Item>
  );
}

export default function BrowserSettingsItems({ Group, Item, readOnly = false }: MenuParts & { readOnly?: boolean }) {
  const tablet = useBrowserSetting("tabletInterface") === true;
  const measures = useBrowserSetting("latencyMeasures") === true;
  const ink = useLowLatencyInk();
  return (
    <Group title="This browser">
      <SettingItem
        Item={Item}
        icon={Tablet}
        label="Tablet interface"
        checked={tablet}
        onChange={(on) => writeSetting("tabletInterface", on)}
      />
      {!readOnly && (
        <SettingItem
          Item={Item}
          icon={PenLine}
          label="Low-latency ink"
          mention={ink.auto ? "auto" : undefined}
          checked={ink.on}
          onChange={(on) => writeSetting("lowLatencyInk", on)}
        />
      )}
      <SettingItem
        Item={Item}
        icon={Gauge}
        label="Latency measures"
        checked={measures}
        onChange={(on) => writeSetting("latencyMeasures", on)}
      />
    </Group>
  );
}
