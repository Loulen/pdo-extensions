// The centre of a live Room: the Shared screen, where Claude shows a page, a
// screen of PDO or a remote site, the same for everyone in the Room.
import { useEffect, useState } from "react";
import { AppWindow, ExternalLink, FileCode, Globe, Maximize2, Minimize2, MonitorUp } from "lucide-react";
import { IconButton } from "@pdo/extension-ui";
import type { Room, Screen } from "./api";
import { cn } from "./cn";
import { ClaudePage, RemoteSite } from "./frames";
import Notice from "./Notice";
import { PdoScreen } from "./pdoScreen";

const ICON = { page: FileCode, pdo: AppWindow, site: Globe } as const;

/** How long the title line tells that the content changed, in ms. */
const TOLD_FOR = 2000;

const EXAMPLES = ["Draw a mind map of what is left", "Show us ROOM-7", "Open the Wikipedia page on WebRTC"];

/** Whether Claude showed something else just now, this page being open. */
function useJustUpdated(revision: number | undefined): boolean {
  const [seen, setSeen] = useState(revision);
  const [told, setTold] = useState(true);
  if (seen !== revision) {
    setSeen(revision);
    setTold(revision === undefined);
  }
  useEffect(() => {
    if (told) return;
    const timer = setTimeout(() => setTold(true), TOLD_FOR);
    return () => clearTimeout(timer);
  }, [told, seen]);
  return !told;
}

/** For one Room: another one takes another `key`. */
export default function SharedScreen({ room, enlarged, onEnlarge }: { room: Room; enlarged: boolean; onEnlarge: () => void }) {
  const { screen } = room;
  const updated = useJustUpdated(screen?.revision);
  const Kind = screen ? ICON[screen.kind] : MonitorUp;
  return (
    <section aria-label="Shared screen" className="flex min-h-0 min-w-0 flex-1 flex-col">
      <header
        data-updated={updated || undefined}
        className={cn("flex h-8 shrink-0 items-center gap-2 border-b border-line pr-1 pl-3 transition-colors", updated && "bg-primary/20")}
      >
        <Kind size={14} className="shrink-0 text-text-3" aria-hidden />
        <h2 className="truncate text-md" title={screen?.title}>
          {screen?.title ?? "Shared screen"}
        </h2>
        <p role="status" className={cn("flex-1 text-sm whitespace-nowrap", updated ? "text-text" : "text-text-2")}>
          {screen && (updated ? "Claude just updated it" : "Same for everyone")}
        </p>
        {screen && (
          <IconButton icon={ExternalLink} label="Open in a new tab" onClick={() => window.open(screen.href, "_blank", "noopener")} />
        )}
        <IconButton icon={enlarged ? Minimize2 : Maximize2} label={enlarged ? "Restore" : "Enlarge"} onClick={onEnlarge} />
      </header>
      {screen ? <div className="min-h-0 flex-1 overflow-hidden">{content(screen)}</div> : <Empty room={room} />}
    </section>
  );
}

function content(screen: Screen) {
  if (screen.kind === "page") return <ClaudePage screen={screen} />;
  if (screen.kind === "site") return <RemoteSite screen={screen} />;
  return <PdoScreen key={screen.revision} screen={screen} />;
}

function Empty({ room }: { room: Room }) {
  const title = "Claude has not shown anything yet";
  if (room.first_question) return <Notice icon={MonitorUp} title={title} text="First, answer Claude's question in the terminal." />;
  return (
    <Notice
      icon={MonitorUp}
      title={title}
      text="Ask for a page, a PDO screen or a website, out loud or in the terminal. Everyone in the room sees it here."
    >
      <ul className="flex flex-col gap-2 text-text-2">
        {EXAMPLES.map((example) => (
          <li key={example}>“{example}”</li>
        ))}
      </ul>
    </Notice>
  );
}
