// The foot of the list, for the live Room shown when I am not in its call: what a
// call implies, and Call.
import { useState } from "react";
import { Info, Lock, Phone, PhoneOff } from "lucide-react";
import { Button } from "@pdo/extension-ui";
import type { Room } from "../api";
import { callRefusal, firstName, isLeftOpen } from "../model";
import { microphoneNotice, type RoomCall } from "./call";
import { useCall } from "./useCall";

/** Whose account hears me, and whose rights serve me. */
function implications({ mine, launched_by: by }: Room): string {
  if (mine) return "Voices go to Anthropic through your Claude account. What anyone asks in the call runs with your rights.";
  return by
    ? `Your voice goes to Anthropic through ${by.name}'s Claude account. What you ask runs with ${firstName(by)}'s rights.`
    : "Your voice goes to Anthropic through the Claude account of the person who launched this room. What you ask runs with their rights.";
}

export default function CallPanel({ room, call }: { room: Room; call: RoomCall }) {
  const { current } = useCall(call);
  const [ending, setEnding] = useState(false);
  const forbidden = room.refusals.call;
  const reason =
    forbidden ??
    callRefusal(room) ??
    (call.isAllowed ? null : `${microphoneNotice("insecure").title}.`) ??
    (current && `You are in a call in “${current.room.name}”. Hang up first.`);
  const Icon = forbidden ? Lock : Info;
  const leftOpen = isLeftOpen(room.call);
  const end = () => {
    setEnding(true);
    void call.endLeftOpen(room.id).finally(() => setEnding(false));
  };
  return (
    <section aria-label="Call" className="flex shrink-0 flex-col gap-2 border-t border-line p-3">
      {leftOpen && <p className="text-xs text-text-2">Everyone left, and Claude's call is still open.</p>}
      <p className="flex gap-2 text-xs text-text-2">
        <Icon size={13} className="mt-0.5 shrink-0 text-text-3" aria-hidden />
        {forbidden ? `${forbidden} You can neither talk nor listen.` : implications(room)}
      </p>
      {leftOpen && (
        <Button icon={PhoneOff} disabled={ending} disabledReason={forbidden ?? undefined} onClick={end} className="w-full justify-center">
          {ending ? "Ending…" : "End Claude's call"}
        </Button>
      )}
      <Button
        tone="primary"
        icon={Phone}
        disabled={ending && leftOpen}
        disabledReason={reason ?? undefined}
        onClick={() => void call.start(room)}
        className="w-full justify-center"
      >
        {room.call ? "Join call" : "Call"}
      </Button>
    </section>
  );
}
