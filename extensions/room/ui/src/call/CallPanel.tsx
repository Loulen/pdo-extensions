// The foot of the list, for the live Room shown when I am not in its call: what a
// call implies, and Call.
import { Info, Lock, Phone } from "lucide-react";
import { Button } from "@pdo/extension-ui";
import type { Room } from "../api";
import { callRefusal } from "../model";
import { microphoneNotice, type RoomCall } from "./call";
import { useCall } from "./useCall";

export default function CallPanel({ room, call }: { room: Room; call: RoomCall }) {
  const { current } = useCall(call);
  const forbidden = room.refusals.call;
  const reason =
    forbidden ??
    callRefusal(room) ??
    (call.isAllowed ? null : `${microphoneNotice("insecure").title}.`) ??
    (current && `You are in a call in “${current.room.name}”. Hang up first.`);
  const Icon = forbidden ? Lock : Info;
  return (
    <section aria-label="Call" className="flex shrink-0 flex-col gap-2 border-t border-line p-3">
      <p className="flex gap-2 text-xs text-text-2">
        <Icon size={13} className="mt-0.5 shrink-0 text-text-3" aria-hidden />
        {forbidden
          ? `${forbidden} You can neither talk nor listen.`
          : room.mine
            ? "Voices go to Anthropic through your Claude account. What anyone asks in the call runs with your rights."
            : "Voices go to Anthropic through the Claude account of the person who launched this room. What anyone asks in the call runs with their rights."}
      </p>
      <Button tone="primary" icon={Phone} disabledReason={reason ?? undefined} onClick={() => void call.start(room)} className="w-full justify-center">
        {room.call ? "Join call" : "Call"}
      </Button>
    </section>
  );
}
