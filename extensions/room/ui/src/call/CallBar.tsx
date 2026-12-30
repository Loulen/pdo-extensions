// My call on the other screens of PDO (`app/banner`): one line under the top
// bar. Nothing without a call, nor above the page of Room, whose list has it all.
import { useEffect, useRef, useState, type ReactNode } from "react";
import { AudioLines, Info, MicOff, MonitorUp } from "lucide-react";
import { Avatar, Button, Tooltip, toast } from "@pdo/extension-ui";
import { httpApi, type Api } from "../api";
import { cn } from "../cn";
import { accountUsed, claudeInCall, firstName } from "../model";
import { roomCall, type CurrentCall, type RoomCall } from "./call";
import { CallCommands, HangUp } from "./CallCommands";
import { goToRoom, isUnseen, useSight } from "./sight";
import { useCall } from "./useCall";

export interface CallBarProps {
  /** For the tests: a fake client of the API. */
  api?: Api;
  /** For the tests: a call without microphone nor terminal. */
  call?: RoomCall;
}

export default function CallBar({ api = httpApi, call = roomCall }: CallBarProps) {
  const { current } = useCall(call);
  const { page } = useSight();
  useNoticesTold(call);
  useTabKept(!!current);
  const isShowing = useNewContent(api, !page && current ? current.room.id : null);
  if (!current || page) return null;
  const { room } = current;
  const { claude, paused_by } = current.call ?? { claude: "joining", paused_by: null };
  const { label, tone } = claudeInCall({ claude, paused_by });
  const waits = claude === "waiting";
  return (
    <section
      aria-label="In call"
      data-waiting={waits || undefined}
      className={cn("@container text-md text-text", waits && "bg-st-await/12")}
    >
      <div className="flex h-10 items-center gap-2 px-3 @xl:gap-3">
        <button
          type="button"
          title={`Back to “${room.name}”`}
          onClick={() => goToRoom(room.id)}
          className="flex h-6 min-w-8 shrink-[99] items-center gap-2 rounded px-2 font-medium hover:bg-hover"
        >
          <AudioLines size={14} className="shrink-0 text-st-done" aria-hidden />
          <span className="truncate">{room.name}</span>
        </button>
        <Edge />
        <div role="group" aria-label="Claude" className="flex shrink-0 items-center gap-1.5">
          <Avatar name="Claude" kind="agent" size={20} off={claude === "ended" || !!paused_by} present={claude === "speaking"} />
          <Name>Claude</Name>
          <span className={cn("text-xs whitespace-nowrap", tone, waits && "hidden @2xl:inline")}>{label}</span>
          {waits && (
            <Button size="sm" aria-label={ANSWER} onClick={() => goToRoom(room.id, { terminal: true })}>
              <span className="@xl:hidden">Answer</span>
              <span className="hidden @xl:inline">{ANSWER}</span>
            </Button>
          )}
        </div>
        <Edge />
        <People current={current} />
        <Tooltip {...accountUsed(room)}>
          <span tabIndex={0} role="img" aria-label="Whose account the call uses" className="hidden shrink-0 place-items-center rounded text-text-3 @xl:grid">
            <Info size={14} aria-hidden />
          </span>
        </Tooltip>
        {isShowing && (
          <Button size="sm" icon={MonitorUp} aria-label={SHOWING} title={SHOWING} className="shrink-0" onClick={() => goToRoom(room.id)}>
            <span className="hidden @4xl:inline">{SHOWING}</span>
          </Button>
        )}
        <div className="ml-auto flex shrink-0 items-center gap-1">
          <CallCommands call={call} />
          <HangUp call={call} />
        </div>
      </div>
    </section>
  );
}

const ANSWER = "Answer in the room";
const SHOWING = "Claude is showing something";

const Edge = () => <span className="hidden h-5 w-px shrink-0 bg-line @xl:block" aria-hidden />;

/** What a narrow window leaves out first: the avatar beside it says it in its tooltip. */
const Name = ({ children }: { children: ReactNode }) => <span className="hidden whitespace-nowrap @4xl:inline">{children}</span>;

/** Who is in the call; nobody until I am let in, and me until the end. */
function People({ current }: { current: CurrentCall }) {
  const { me, myself } = current;
  const others = current.call?.participants ?? [];
  const people = !myself || others.some((p) => p.id === me) ? others : [...others, myself];
  return (
    <ul aria-label="People in the call" className="flex min-w-0 items-center gap-2 overflow-hidden p-0.5 @xl:gap-3">
      {people.map((p) => {
        const isMe = p.id === me;
        return (
          <li key={p.id} className="flex shrink-0 items-center gap-1.5">
            <Avatar name={p.name} actor={p.actor} src={p.avatar_url} size={20} present={p.talking} />
            <Name>{isMe ? "You" : firstName(p)}</Name>
            {(isMe ? current.muted : p.muted) ? (
              <MicOff size={13} role="img" aria-label="Muted" className="shrink-0 text-st-failed" />
            ) : (
              isMe && current.phase === "in" && <Level talking={p.talking} />
            )}
          </li>
        );
      })}
      {current.phase !== "in" && <li className="shrink-0 text-xs text-text-2">{current.phase === "starting" ? "Joining…" : "Hanging up…"}</li>}
    </ul>
  );
}

/** My microphone is on: it rises when I talk. */
const Level = ({ talking }: { talking: boolean }) => (
  <span role="img" aria-label={talking ? "Talking" : "Microphone on"} className="hidden h-3 items-center gap-0.5 @xl:flex">
    {["h-1.5", "h-3", "h-2", "h-2.5"].map((height) => (
      <span key={height} className={cn("w-0.5 transition-[height]", talking ? `${height} bg-st-done` : "h-1 bg-text-3")} />
    ))}
  </span>
);

/** Whether Claude shows, in the Room `room`, something that was not seen there. */
function useNewContent(api: Api, room: string | null): boolean {
  const [revision, setRevision] = useState(0);
  useEffect(() => {
    if (!room) return;
    /** Only the last word counts: an answer may come after an event. */
    let turn = 0;
    const read = () => {
      const mine = ++turn;
      api.rooms().then(
        (rooms) => mine === turn && setRevision(rooms.find((r) => r.id === room)?.screen?.revision ?? 0),
        // Read again when the socket opens again.
        () => {},
      );
    };
    const socket = api.events();
    const offMessage = socket.onMessage((data) => {
      const message = JSON.parse(String(data)) as { type: string; room: string; revision: number | null };
      if (message.type === "resync") return read();
      if (message.type !== "screen" || message.room !== room) return;
      turn++;
      setRevision(message.revision ?? 0);
    });
    // Open, for the first time or again: what changed before is unknown.
    const offState = socket.onState((state) => state === "ouvert" && read());
    return () => {
      turn++;
      offMessage();
      offState();
      socket.close();
      setRevision(0);
    };
  }, [api, room]);
  return !!room && isUnseen(room, revision);
}

/**
 * During a call, a link that would replace this document (the Review page of a
 * Run) opens in another tab: the call lives in this one, and would end with it.
 */
function useTabKept(inCall: boolean) {
  useEffect(() => {
    if (!inCall) return;
    // On its way out, after every handler of the core: one may have taken it.
    const onClick = (e: MouseEvent) => {
      if (e.defaultPrevented || e.button !== 0 || e.ctrlKey || e.metaKey || e.shiftKey || e.altKey) return;
      const link = (e.target as Element | null)?.closest?.<HTMLAnchorElement>("a[href]");
      if (!link || (link.target && link.target !== "_self") || link.hasAttribute("download") || !/^https?:$/.test(link.protocol)) return;
      const here = window.location;
      if (link.origin === here.origin && link.pathname === here.pathname && link.search === here.search) return;
      e.preventDefault();
      window.open(link.href, "_blank", "noopener");
    };
    window.addEventListener("click", onClick);
    return () => window.removeEventListener("click", onClick);
  }, [inCall]);
}

/** Says in a toast why a call did not go as asked, unless the page shows its Room: the page says it. */
function useNoticesTold(call: RoomCall) {
  const { notice } = useCall(call);
  const { room } = useSight();
  const told = useRef(notice);
  useEffect(() => {
    if (told.current === notice) return;
    told.current = notice;
    if (!notice || notice.room === room) return;
    toast(notice.text, "error", {
      title: notice.title,
      actionLabel: "Open the room",
      onAction: () => goToRoom(notice.room, { terminal: true }),
    });
  }, [notice, room]);
}
