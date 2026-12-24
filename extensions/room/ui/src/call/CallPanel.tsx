// The foot of the list, for the live Room shown when I am not in its call: what a
// call implies, and Call. In the call of another Room, Call leaves it first.
import { useEffect, useState } from "react";
import { Info, Lock, Phone, PhoneOff } from "lucide-react";
import { Button, ConfirmDialog } from "@pdo/extension-ui";
import type { Room } from "../api";
import { accountUsed, callRefusal, firstName, isLeftOpen } from "../model";
import { microphoneNotice, type CurrentCall, type RoomCall } from "./call";
import { useCall } from "./useCall";

export default function CallPanel({ room, call }: { room: Room; call: RoomCall }) {
  const { current } = useCall(call);
  const [ending, setEnding] = useState(false);
  const [asking, setAsking] = useState(false);
  // It ended by itself: nothing to hang up any more.
  const elsewhere = !!current;
  useEffect(() => {
    if (!elsewhere) setAsking(false);
  }, [elsewhere]);
  const forbidden = room.refusals.call;
  const account = accountUsed(room);
  const reason =
    forbidden ??
    callRefusal(room) ??
    (call.isAllowed ? null : `${microphoneNotice("insecure").title}.`) ??
    (current?.phase === "leaving" ? `You are hanging up “${current.room.name}”.` : null);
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
        {forbidden ? `${forbidden} You can neither talk nor listen.` : `${account.label} ${account.description}`}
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
        onClick={() => (current ? setAsking(true) : void call.start(room))}
        className="w-full justify-center"
      >
        {room.call ? "Join call" : "Call"}
      </Button>
      {asking && current && (
        <ConfirmDialog
          title={`Hang up “${current.room.name}”?`}
          actionLabel="Hang up and call here"
          pendingLabel="Hanging up…"
          onConfirm={async () => {
            await call.hangUp();
            void call.start(room);
          }}
          onClose={() => setAsking(false)}
        >
          <p className="text-md text-text-2">You can be in one call at a time. {whoStays(current)}</p>
        </ConfirmDialog>
      )}
    </section>
  );
}

/** What becomes of the call I would leave. */
function whoStays({ call, me }: CurrentCall): string {
  const others = (call?.participants ?? []).filter((p) => p.id !== me).map(firstName);
  if (others.length === 0) return "Claude leaves that one with you.";
  return `${new Intl.ListFormat("en").format(others)} ${others.length === 1 ? "stays" : "stay"} in it with Claude.`;
}
