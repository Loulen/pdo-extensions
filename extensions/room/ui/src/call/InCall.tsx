// My call, at the foot of the list: the Room I am in and Hang up, then my card.
import { AudioLines } from "lucide-react";
import { Avatar } from "@pdo/extension-ui";
import type { CurrentCall, RoomCall } from "./call";
import { CallCommands, HangUp } from "./CallCommands";
import { useCall } from "./useCall";

export const myself = (current: CurrentCall) => current.call?.participants.find((p) => p.id === current.me) ?? null;

function micState(current: CurrentCall): string {
  if (current.phase !== "in") return current.phase === "starting" ? "Joining…" : "Hanging up…";
  if (current.muted) return "Muted";
  return myself(current)?.talking ? "Talking" : "Microphone on";
}

export default function InCall({ call }: { call: RoomCall }) {
  const { current } = useCall(call);
  if (!current) return null;
  const { room } = current;
  const me = myself(current);
  return (
    <section aria-label="In call" className="flex shrink-0 flex-col gap-2 border-t border-line px-3 py-2">
      <div className="flex items-center gap-2">
        <div className="min-w-0 flex-1">
          <p className="flex items-center gap-1.5 font-medium text-st-done">
            <AudioLines size={13} className="shrink-0" aria-hidden />
            In call
          </p>
          <p className="truncate text-xs text-text-2">{[room.project_name, room.name].filter(Boolean).join(" / ")}</p>
        </div>
        <HangUp call={call} />
      </div>
      <div className="flex items-center gap-2">
        <Avatar name={me?.name ?? "You"} actor={me?.actor} src={me?.avatar_url} size={24} present={!!me?.talking} />
        <div className="min-w-0 flex-1">
          <p className="truncate font-medium">{me?.name ?? "You"}</p>
          <p className="text-xs text-text-2">{micState(current)}</p>
        </div>
        <CallCommands call={call} />
      </div>
    </section>
  );
}
