// A screen of PDO on the Shared screen: PDO itself, in a frame, with the rights
// of whoever looks.
//
// Everything Room knows of the inside of the core's page is in this file. The
// frame has the same origin, so Room adds a style there that hides the top bar:
// the one around the frame is enough. The classes and test ids it names are the
// core's own, promised to nobody: if they change, the bar shows again, and
// nothing else breaks.
import { useState, type SyntheticEvent } from "react";
import { cn } from "./cn";
import type { Screen } from "./api";

const NO_TOP_BAR = `
/* The top bar, and the extensions' banners under it. */
.sh-tb, .sh-appbanner { display: none !important; }
/* A surface over the whole window (Settings, the page of an extension) is placed
   under them: it takes their room. */
[data-testid$="-layer"].fixed.inset-x-0 { top: 0 !important; }
[data-testid$="-layer"].fixed.inset-x-0 > :first-child { height: calc(100dvh / var(--app-zoom, 1)) !important; }
`;

/** On the frame, for the PDO within to know where it is. */
const MARK = "data-room-shared-screen";

export function PdoScreen({ screen }: { screen: Screen }) {
  const [ready, setReady] = useState(false);
  const onLoad = (e: SyntheticEvent<HTMLIFrameElement>) => {
    try {
      const within = e.currentTarget.contentDocument;
      const style = within?.createElement("style");
      if (style) {
        style.textContent = NO_TOP_BAR;
        within?.head.append(style);
      }
    } catch {
      // Gone to another origin: it keeps what it has.
    }
    setReady(true);
  };
  return (
    <iframe
      {...{ [MARK]: "" }}
      title={screen.title}
      // The query makes it another address than this page's: a browser may
      // refuse to show a page within itself.
      src={screen.href.replace(/^\/#/, "/?shared-screen#")}
      onLoad={onLoad}
      // PDO applies its scale itself in the frame: not twice.
      className={cn("block h-full w-full border-0 [zoom:calc(1/var(--app-zoom,1))]", !ready && "invisible")}
    />
  );
}

/**
 * Whether this page is itself in a Shared screen, at any depth: Room then shows
 * no Room there, nor anything that belongs to a Call.
 */
export function insideSharedScreen(from: Window = window): boolean {
  try {
    for (let at = from; at.frameElement; at = at.parent) if (at.frameElement.hasAttribute(MARK)) return true;
  } catch {
    // Framed by another site: not by Room.
  }
  return false;
}
