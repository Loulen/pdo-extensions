// The two contents of the Shared screen PDO does not trust: a page Claude wrote
// and a remote site. Neither can take the person out of PDO.
import { useLayoutEffect, useRef } from "react";
import { Globe } from "lucide-react";
import type { Screen } from "./api";
import Notice from "./Notice";

const FRAME = "block h-full w-full border-0 bg-[white]";

type Scrolls = Record<string, [left: number, top: number]>;

/** What the script Room adds to the page says (`src/page.js`). */
type Said = { pdoRoom?: "ready" } | { pdoRoom?: "scroll"; scrolls: Scrolls } | null | undefined;

/**
 * A page Claude wrote. The answer of Room isolates it (`src/page.rs`), the frame
 * once more. Corrected, it opens again where this person had scrolled it.
 */
export function ClaudePage({ screen }: { screen: Screen }) {
  const frame = useRef<HTMLIFrameElement>(null);
  const kept = useRef<{ document: number; scrolls: Scrolls }>({ document: screen.document, scrolls: {} });
  // With the frame, before its page speaks.
  useLayoutEffect(() => {
    if (kept.current.document !== screen.document) kept.current = { document: screen.document, scrolls: {} };
    const onMessage = ({ source, data }: MessageEvent<Said>) => {
      // The page is in a frame of the answer, one level down.
      const page = frame.current?.contentWindow?.[0];
      if (!page || source !== page) return;
      if (data?.pdoRoom === "scroll") kept.current.scrolls = data.scrolls;
      // Its origin is opaque: no other target can name it.
      if (data?.pdoRoom === "ready") page.postMessage({ pdoRoom: "scroll", scrolls: kept.current.scrolls }, "*");
    };
    window.addEventListener("message", onMessage);
    return () => window.removeEventListener("message", onMessage);
  }, [screen.document]);
  // Another frame for each revision: a new address in the same one would be a
  // step of the browser's history.
  return <iframe key={screen.revision} ref={frame} title={screen.title} src={screen.href} sandbox="allow-scripts" className={FRAME} />;
}

/** A remote site: it runs as at home, but cannot navigate PDO. */
export function RemoteSite({ screen }: { screen: Screen }) {
  const { origin, protocol } = new URL(screen.href, window.location.href);
  if (protocol === "http:" && window.location.protocol === "https:") {
    return <Notice icon={Globe} title="Your browser cannot show this site here" text="It has no secure address (https://). Open it in a new tab." />;
  }
  // At PDO's own origin, `allow-same-origin` would undo the sandbox.
  const own = origin === window.location.origin ? "" : " allow-same-origin";
  return (
    <iframe
      key={screen.revision}
      title={screen.title}
      src={screen.href}
      // A window it opens stays in the sandbox: out of it, in Firefox, it takes
      // PDO to another address through its opener.
      sandbox={`allow-scripts allow-forms allow-popups${own}`}
      className={FRAME}
    />
  );
}
