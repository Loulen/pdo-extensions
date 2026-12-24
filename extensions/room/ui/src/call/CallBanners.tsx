// What stands in the way of a call in the Room shown, above the centre.
import { useState } from "react";
import { Banner, Button } from "@pdo/extension-ui";
import type { Room } from "../api";
import { microphoneNotice, type RoomCall } from "./call";
import { useCall } from "./useCall";

const TURN_ON = "Type /config in the terminal and turn on “Voice requests while locked”.";

/** The setting without which Claude refuses what it is asked aloud. Room never
 *  changes it: it lets a voice give orders. */
function voiceRequests(room: Room) {
  const account = room.mine ? "your account" : "the account of the person who launched this room";
  const text = `${TURN_ON} It applies to every Claude session of ${account}, and lets anyone in the call give Claude orders.`;
  return room.voice_requests === "off"
    ? { title: "Claude refuses spoken requests: “Voice requests while locked” is off", text }
    : { title: "If Claude refuses spoken requests", text };
}

export default function CallBanners({ room, call }: { room: Room; call: RoomCall }) {
  const { notice } = useCall(call);
  const [dismissed, setDismissed] = useState(false);
  // Who may not call at all has nothing to do about it.
  if (room.refusals.call) return null;
  const dismiss = (onClick: () => void) => (
    <Button size="sm" onClick={onClick}>
      Dismiss
    </Button>
  );
  return (
    <>
      {!call.isAllowed && <Banner tone="blocked" wrap {...microphoneNotice("insecure")} />}
      {notice?.room === room.id && (
        <Banner tone="failed" wrap title={notice.title} text={notice.text} actions={dismiss(() => call.dismissNotice())} />
      )}
      {call.isAllowed && room.voice_requests !== "on" && !dismissed && (
        <Banner tone="awaiting" wrap {...voiceRequests(room)} actions={dismiss(() => setDismissed(true))} />
      )}
    </>
  );
}
