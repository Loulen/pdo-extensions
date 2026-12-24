// The page of Room (`topbar/end`), in three zones: the Rooms (RoomList), the
// centre (SharedScreen), Claude and its terminal (ClaudePane). Its deep link is
// `#/ext/room/topbar/end/<room id>`.
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { AudioLines, Copy, Plus, RotateCcw, Square, Trash2 } from "lucide-react";
import { Avatar, Button, ConfirmDialog, IconButton, copyToClipboard, toast, type PageShell } from "@pdo/extension-ui";
import { httpApi, type Api, type Room } from "./api";
import { roomCall, type RoomCall } from "./call/call";
import CallBanners from "./call/CallBanners";
import { CallCommands, HangUp } from "./call/CallCommands";
import CallPanel from "./call/CallPanel";
import InCall from "./call/InCall";
import { useCall } from "./call/useCall";
import ClaudePane from "./ClaudePane";
import HarnessSetup from "./HarnessSetup";
import { deepLink, groupRooms, isLive } from "./model";
import NewRoomDialog from "./NewRoomDialog";
import Notice from "./Notice";
import { PanelRail, usePanelHotkeys, useStored } from "./panels";
import { insideSharedScreen } from "./pdoScreen";
import RoomList, { type RoomGestures } from "./RoomList";
import SharedScreen from "./SharedScreen";
import SoundBanner from "./SoundBanner";
import { useRooms } from "./useRooms";

/** How often the open Room is read again while nothing tells what changes, in ms. */
const POLL_INTERVAL = 3000;

export interface RoomPageProps {
  /** Given by the core: `path` is what follows `#/ext/room/topbar/end/`. */
  context?: { path?: string };
  /** Given by the core: shows another path of the page. */
  navigate?: (path: string) => void;
  shell?: PageShell;
  /** For the tests: a fake client of the API. */
  api?: Api;
  /** For the tests: a call without microphone nor terminal. */
  call?: RoomCall;
}

const say = (error: unknown) => toast(error instanceof Error ? error.message : String(error), "error");

export default function RoomPage(props: RoomPageProps) {
  // A Room does not open within a Room: no Room, no bar, no Call there.
  if (insideSharedScreen()) {
    return <Notice icon={AudioLines} title="A room cannot be shown inside a room" text="You are looking at PDO on a room's shared screen." />;
  }
  return <Rooms {...props} />;
}

function Rooms({ context, navigate, shell, api = httpApi, call = roomCall }: RoomPageProps) {
  const { current } = useCall(call);
  // Until a bar shows the call on the other screens: no microphone stays open
  // without its button in sight.
  useEffect(() => () => void call.hangUp(), [call]);
  const { rooms: read, projects, harness, openRefusals, failed, reload, addHarness, checkHarness } = useRooms(api);
  // Of my own call, what its socket says is the last word.
  const rooms = useMemo(
    () => read && read.map((r) => (r.id === current?.room.id && current.call ? { ...r, call: current.call } : r)),
    [read, current],
  );
  const path = context?.path ?? "";
  const [selected, setSelected] = useState(path);
  useEffect(() => setSelected(path), [path]);
  const show = useCallback(
    (id: string) => {
      setSelected(id);
      navigate?.(id);
    },
    [navigate],
  );
  /** What is shown now, for a gesture that ends later. */
  const shown = useRef(selected);
  useEffect(() => {
    shown.current = selected;
  });
  const room = rooms?.find((r) => r.id === selected) ?? null;
  const live = !!room && isLive(room);

  // Nothing tells that Claude's first question was answered.
  const poll = live && (room.first_question || room.state === "starting");
  useEffect(() => {
    if (!poll) return;
    const timer = setInterval(() => void reload().catch(() => {}), POLL_INTERVAL);
    return () => clearInterval(timer);
  }, [poll, reload]);

  // ------------------------------------------------------------- the gestures
  const [creating, setCreating] = useState<{ project: string | null } | null>(null);
  const [deleting, setDeleting] = useState<Room | null>(null);
  /** The Room whose session is being ended or launched again. */
  const [busy, setBusy] = useState<string | null>(null);
  const gestures = useMemo<RoomGestures>(() => {
    const run = (gesture: (id: string) => Promise<unknown>) => (r: Room) => {
      setBusy(r.id);
      gesture(r.id)
        .then(reload)
        .catch(say)
        .finally(() => setBusy(null));
    };
    return {
      copyLink: (r) =>
        void copyToClipboard(deepLink(r.id)).then((copied) =>
          toast(copied ? `Link to “${r.name}” copied` : "Could not copy the link.", copied ? "info" : "error"),
        ),
      terminate: run(api.terminate),
      relaunch: (r) =>
        run(async (id) => {
          const again = await api.relaunch(id);
          if (again.id === id) return;
          toast(`“${r.name}” had no conversation to go on with: Claude starts a new one.`, "info");
          await reload();
          if (shown.current === id) show(again.id);
        })(r),
      remove: setDeleting,
    };
  }, [api, reload, show]);
  const open = async (name: string, projectId: string) => {
    const opened = await api.open(name, projectId);
    await reload().catch(say);
    setCreating(null);
    show(opened.id);
  };
  const checkSound = async (id: string) => {
    try {
      const { sound } = await api.checkSound(id);
      await reload();
      if (sound?.state === "ready") toast("The sound is ready", "success");
      else if (sound?.state === "missing") toast("The packages are still missing.", "warning");
    } catch (e) {
      say(e);
    }
  };
  const remove = async (r: Room) => {
    await api.remove(r.id);
    await reload().catch(say);
    if (selected === r.id) show("");
  };

  const ready = harness?.state === "declared";
  const newRefusal = (projectId?: string) => {
    if (harness && !ready) return "Add the claude-voice harness first.";
    if (projectId !== undefined) return openRefusals.get(projectId);
    if (projects.length === 0) return "A room is in a Project, and you have none.";
    return projects.every((p) => openRefusals.has(p.id)) ? openRefusals.get(projects[0].id) : undefined;
  };

  // --------------------------------------------------------------- the panels
  const [listFolded, setListFolded] = useStored("pdo-room-list-folded", "");
  const [claudeFolded, setClaudeFolded] = useStored("pdo-room-claude-folded", "");
  const toggleList = () => setListFolded(listFolded ? "" : "1");
  const toggleClaude = () => setClaudeFolded(claudeFolded ? "" : "1");
  usePanelHotkeys(toggleList, () => live && toggleClaude());
  const enlarged = !!listFolded && !!claudeFolded;
  const enlarge = () => {
    setListFolded(enlarged ? "" : "1");
    setClaudeFolded(enlarged ? "" : "1");
  };

  // --------------------------------------------------------- the core's header
  const project = room?.project_name ?? room?.project_id;
  useEffect(() => {
    shell?.setBreadcrumb([project, room?.name].filter((crumb): crumb is string => !!crumb));
  }, [shell, project, room?.name]);
  useEffect(() => {
    shell?.setActions(
      room && (
        <>
          <IconButton icon={Copy} label="Copy link" onClick={() => gestures.copyLink(room)} />
          {live && (
            <Button
              icon={Square}
              disabled={busy === room.id}
              disabledReason={room.refusals.terminate ?? undefined}
              onClick={() => gestures.terminate(room)}
            >
              Terminate
            </Button>
          )}
        </>
      ),
    );
  }, [shell, room, live, busy, gestures]);
  useEffect(() => () => shell?.setActions(null), [shell]);

  // An open menu or dialog takes Escape: the core would close the page too.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape" && document.querySelector(".d-pop, [role='menu'], dialog[open]")) e.preventDefault();
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, []);

  const centre = () => {
    if (!rooms || !harness) {
      if (!failed) return <p className="m-auto text-md text-text-3">Loading…</p>;
      return (
        <Notice icon={AudioLines} title="The rooms could not be read" text={failed}>
          <Button onClick={() => void reload().catch(say)}>Try again</Button>
        </Notice>
      );
    }
    if (room && live) return <SharedScreen key={room.id} room={room} enlarged={enlarged} onEnlarge={enlarge} />;
    if (!ready) return <HarnessSetup harness={harness} onAdd={() => addHarness().catch(say)} onCheck={() => checkHarness().catch(say)} />;
    if (room) {
      return (
        <Notice icon={AudioLines} title={`“${room.name}” is terminated`} text="Relaunch it to go on with the same conversation.">
          <div className="flex gap-2">
            <Button icon={Trash2} disabled={busy === room.id} disabledReason={room.refusals.delete ?? undefined} onClick={() => gestures.remove(room)}>
              Delete
            </Button>
            <Button
              tone="primary"
              icon={RotateCcw}
              disabled={busy === room.id}
              disabledReason={room.refusals.relaunch ?? undefined}
              onClick={() => gestures.relaunch(room)}
            >
              Relaunch
            </Button>
          </div>
        </Notice>
      );
    }
    // Relaunched without its conversation, it is another Room for a moment.
    if (selected && busy === selected) return <p className="m-auto text-md text-text-3">Relaunching…</p>;
    return (
      <Notice
        icon={AudioLines}
        title={selected ? "This room no longer exists" : rooms.length ? "No room open" : "No room yet"}
        text={rooms.length ? "Pick a room in the list, or open a new one." : "A room is a Claude Code session in one of your Projects, to work with Claude from here."}
      >
        <Button tone="primary" icon={Plus} disabledReason={newRefusal()} onClick={() => setCreating({ project: null })}>
          New room
        </Button>
      </Notice>
    );
  };

  return (
    <div className="flex h-full min-h-0 w-full min-w-0 flex-1 bg-surface-0 text-text" data-testid="room-page">
      {listFolded ? (
        <PanelRail
          side="left"
          label="Rooms"
          expandLabel="Show the rooms"
          onExpand={toggleList}
          foot={
            current && (
              <>
                <CallCommands call={call} />
                <HangUp call={call} />
              </>
            )
          }
        >
          {current?.call?.participants.map((p) => (
            <Avatar key={p.id} name={p.name} actor={p.actor} src={p.avatar_url} size={24} present={p.talking} />
          ))}
        </PanelRail>
      ) : (
        <RoomList
          groups={groupRooms(rooms ?? [], projects)}
          selected={selected || null}
          mine={current && { room: current.room.id, me: current.me }}
          newRefusal={newRefusal}
          gestures={gestures}
          onSelect={show}
          onClaude={(id) => {
            setClaudeFolded("");
            show(id);
          }}
          onNew={(projectId) => setCreating({ project: projectId ?? room?.project_id ?? null })}
          onCollapse={toggleList}
        >
          {room && live && room.id !== current?.room.id && <CallPanel room={room} call={call} />}
          <InCall call={call} />
        </RoomList>
      )}
      <div className="flex min-h-0 min-w-0 flex-1 flex-col">
        {room?.sound && <SoundBanner key={room.id} sound={room.sound} onCheck={() => checkSound(room.id)} />}
        {room && live && <CallBanners key={`call-${room.id}`} room={room} call={call} />}
        <div className="flex min-h-0 min-w-0 flex-1">
          <main className="flex min-h-0 min-w-0 flex-1 flex-col">{centre()}</main>
          {room && live && <ClaudePane room={room} collapsed={!!claudeFolded} onToggle={toggleClaude} />}
        </div>
      </div>
      {creating && (
        <NewRoomDialog
          projects={projects}
          initialProject={creating.project}
          refusal={(id) => openRefusals.get(id)}
          onOpen={open}
          onClose={() => setCreating(null)}
        />
      )}
      {deleting && (
        <ConfirmDialog
          title={`Delete “${deleting.name}”?`}
          actionLabel="Delete"
          pendingLabel="Deleting…"
          danger
          onConfirm={() => remove(deleting)}
          onClose={() => setDeleting(null)}
        >
          <p className="text-md text-text-2">You will not be able to go on with its conversation.</p>
        </ConfirmDialog>
      )}
    </div>
  );
}
