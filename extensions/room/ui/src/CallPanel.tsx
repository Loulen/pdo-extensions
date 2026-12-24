// The foot of the list, for the live Room shown: what a call implies, and Call.
// Greyed for now, with its reason: no call goes through the browser yet.
import { Info, Phone } from "lucide-react";
import { Button } from "@pdo/extension-ui";
import type { Room } from "./api";
import { callRefusal } from "./model";

export default function CallPanel({ room }: { room: Room }) {
  return (
    <section aria-label="Call" className="flex shrink-0 flex-col gap-2 border-t border-line p-3">
      <p className="flex gap-2 text-xs text-text-2">
        <Info size={13} className="mt-0.5 shrink-0 text-text-3" aria-hidden />
        {room.mine
          ? "Voices go to Anthropic through your Claude account. What anyone asks in the call runs with your rights."
          : "Voices go to Anthropic through the Claude account of the person who launched this room. What anyone asks in the call runs with their rights."}
      </p>
      <Button tone="primary" icon={Phone} disabledReason={callRefusal(room)} className="w-full justify-center">
        Call
      </Button>
    </section>
  );
}
