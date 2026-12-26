// The right pane of a live Room: Claude, its state, and its terminal. Folded,
// its strip keeps the state in sight.
import { Bot } from "lucide-react";
import { Chip, SessionTerminal, StatusIcon } from "@pdo/extension-ui";
import type { Room } from "./api";
import { claudeState } from "./model";
import { CollapseButton, PanelRail, ResizablePanel } from "./panels";

export default function ClaudePane({ room, collapsed, onToggle }: { room: Room; collapsed: boolean; onToggle: () => void }) {
  const { tone, label } = claudeState(room);
  if (collapsed) {
    return (
      <PanelRail side="right" label="Claude" expandLabel="Show Claude" onExpand={onToggle}>
        <StatusIcon kind="tone" status={tone} label={label} />
      </PanelRail>
    );
  }
  return (
    <ResizablePanel storageKey="pdo-room-claude-width" label="Claude" initial={400}>
      <header className="flex h-8 shrink-0 items-center gap-2 border-b border-line pr-1 pl-3">
        <Bot size={14} className="text-text-3" aria-hidden />
        <h2 className="text-md font-medium">Claude</h2>
        <Chip tone={tone}>{label}</Chip>
        <span className="flex-1" />
        <CollapseButton side="right" label="Hide Claude" onCollapse={onToggle} />
      </header>
      {/* The terminal fills a parent in column. Escape is Claude's there: it does not close the page. */}
      <div className="flex min-h-0 flex-1 flex-col" onKeyDown={(e) => e.key === "Escape" && e.preventDefault()} data-testid="room-terminal">
        <SessionTerminal key={room.id} session={room.id} />
      </div>
    </ResizablePanel>
  );
}
