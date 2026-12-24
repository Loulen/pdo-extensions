// The commands of my call, wherever it is shown: on my card in the list, in the
// folded list, or in a bar on the other screens.
import { Mic, MicOff, PhoneOff, RotateCcw } from "lucide-react";
import { IconButton } from "@pdo/extension-ui";
import type { RoomCall } from "./call";
import { useCall } from "./useCall";

const HUNG_UP = "You hung up: Claude is being told.";

/** My microphone, and Claude once its call is over. */
export function CallCommands({ call }: { call: RoomCall }) {
  const { current } = useCall(call);
  if (!current) return null;
  const leaving = current.phase === "leaving" ? HUNG_UP : undefined;
  return (
    <>
      <IconButton
        icon={current.muted ? MicOff : Mic}
        label={current.muted ? "Unmute" : "Mute"}
        pressed={current.muted}
        disabledReason={leaving}
        onClick={() => call.mute(!current.muted)}
      />
      {current.call?.claude === "ended" && (
        <IconButton
          icon={RotateCcw}
          label="Call Claude again"
          description="Its own call is over. You are still in this one."
          disabledReason={leaving}
          onClick={() => call.callClaude()}
        />
      )}
    </>
  );
}

export function HangUp({ call }: { call: RoomCall }) {
  const { current } = useCall(call);
  if (!current) return null;
  return (
    <IconButton
      icon={PhoneOff}
      label="Hang up"
      tone="danger"
      className="text-st-failed"
      disabledReason={current.phase === "leaving" ? HUNG_UP : undefined}
      onClick={() => void call.hangUp()}
    />
  );
}
