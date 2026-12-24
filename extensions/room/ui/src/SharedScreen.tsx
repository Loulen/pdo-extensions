// The centre of a live Room: the Shared screen, where Claude shows a page.
// Empty for now: Claude has no command to show anything yet.
import { Maximize2, Minimize2, MonitorUp } from "lucide-react";
import { IconButton } from "@pdo/extension-ui";
import type { Room } from "./api";
import Notice from "./Notice";

export default function SharedScreen({ room, enlarged, onEnlarge }: { room: Room; enlarged: boolean; onEnlarge: () => void }) {
  return (
    <section aria-label="Shared screen" className="flex min-h-0 min-w-0 flex-1 flex-col">
      <header className="flex h-8 shrink-0 items-center gap-2 border-b border-line pr-1 pl-3">
        <MonitorUp size={14} className="text-text-3" aria-hidden />
        <h2 className="flex-1 truncate text-md">Shared screen</h2>
        <IconButton icon={enlarged ? Minimize2 : Maximize2} label={enlarged ? "Restore" : "Enlarge"} onClick={onEnlarge} />
      </header>
      <Notice
        icon={MonitorUp}
        title="Claude has not shown anything yet"
        text={room.first_question ? "First, answer Claude's question in the terminal." : undefined}
      />
    </section>
  );
}
