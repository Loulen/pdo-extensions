// Who is in the call of a Room, under it in the list: Claude first, with what it
// does.
import { MicOff } from "lucide-react";
import { Avatar } from "@pdo/extension-ui";
import type { Call } from "../api";
import { cn } from "../cn";
import { CLAUDE_IN_CALL } from "../model";

const LINE = "flex h-[27px] w-full items-center gap-2 rounded pr-2 pl-[26px] text-left text-text-2";
const TONE: Partial<Record<Call["claude"], string>> = { waiting: "text-st-await", ended: "text-st-failed" };

/** `me`: my id there, when I am in it. */
export default function Participants({ room, call, me, onClaude }: { room: string; call: Call; me: string | null; onClaude: () => void }) {
  const { claude } = call;
  return (
    <ul aria-label={`In the call of ${room}`} className="pb-1">
      <li>
        <button type="button" title="Show Claude's terminal" onClick={onClaude} className={cn(LINE, "hover:bg-hover")}>
          <Avatar name="Claude" kind="agent" size={24} off={claude === "ended"} present={claude === "speaking"} />
          <span className="flex-1 truncate">Claude</span>
          <span className={cn("shrink-0 text-xs", TONE[claude] ?? "text-text-3")}>{CLAUDE_IN_CALL[claude]}</span>
        </button>
      </li>
      {call.participants.map((p) => (
        <li key={p.id} className={LINE}>
          <Avatar name={p.name} actor={p.actor} src={p.avatar_url} size={24} present={p.talking} />
          <span className="flex-1 truncate">{p.name}</span>
          {p.muted && <MicOff size={13} role="img" aria-label="Muted" className="shrink-0 text-st-failed" />}
          {p.id === me && <span className="shrink-0 text-xs text-text-3">You</span>}
        </li>
      ))}
    </ul>
  );
}
