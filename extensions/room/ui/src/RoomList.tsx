// The left panel: the Rooms by Project, « + » on hovering a Project, ⋯ on a
// Room.
import { useState, type ReactNode } from "react";
import { AudioLines, ChevronDown, ChevronRight, Copy, MoreHorizontal, Plus, RotateCcw, Square, Trash2 } from "lucide-react";
import { IconButton, Menu, type MenuEntry } from "@pdo/extension-ui";
import type { Room } from "./api";
import { cn } from "./cn";
import { isLive, type Group } from "./model";
import { CollapseButton } from "./panels";
import Participants from "./call/Participants";

export interface RoomGestures {
  copyLink: (room: Room) => void;
  terminate: (room: Room) => void;
  relaunch: (room: Room) => void;
  remove: (room: Room) => void;
}

interface RoomListProps {
  groups: Group[];
  selected: string | null;
  /** The call I am in: its Room, and my id among its Participants. */
  mine: { room: string; me: string | null } | null;
  /** Why I may open no Room at all, or none in a Project. */
  newRefusal: (projectId?: string) => string | undefined;
  gestures: RoomGestures;
  onSelect: (id: string) => void;
  /** Shows the terminal of a Room. */
  onClaude: (id: string) => void;
  onNew: (projectId: string | null) => void;
  onCollapse: () => void;
  /** What stays at the foot of the list. */
  children?: ReactNode;
}

export default function RoomList(props: RoomListProps) {
  return (
    <nav aria-label="Rooms" className="flex w-[248px] shrink-0 flex-col border-r border-line bg-surface-1 text-md">
      <div className="min-h-0 flex-1 overflow-y-auto p-2">
        {props.groups.map((group) => (
          <ProjectSection key={group.id} group={group} {...props} />
        ))}
      </div>
      {props.children}
      <footer className="flex h-10 shrink-0 items-center justify-between border-t border-line px-2">
        <IconButton icon={Plus} label="New room" disabledReason={props.newRefusal()} onClick={() => props.onNew(null)} />
        <CollapseButton side="left" label="Hide the rooms" onCollapse={props.onCollapse} />
      </footer>
    </nav>
  );
}

function ProjectSection({ group, selected, mine, newRefusal, gestures, onSelect, onClaude, onNew }: RoomListProps & { group: Group }) {
  const [open, setOpen] = useState(true);
  const Chevron = open ? ChevronDown : ChevronRight;
  return (
    <section aria-label={group.name} className="group/project mb-3">
      <div className="flex h-6 items-center gap-1 pr-1 pl-2">
        <button
          type="button"
          aria-expanded={open}
          onClick={() => setOpen(!open)}
          className="flex min-w-0 flex-1 items-center gap-1 text-left text-2xs font-medium tracking-wide text-text-3 uppercase"
        >
          <Chevron size={11} className="shrink-0" aria-hidden />
          <span className="truncate">{group.name}</span>
        </button>
        <span className="flex opacity-0 group-hover/project:opacity-100 focus-within:opacity-100">
          <IconButton
            icon={Plus}
            size="sm"
            label={`New room in ${group.name}`}
            disabledReason={newRefusal(group.id)}
            onClick={() => onNew(group.id)}
          />
        </span>
      </div>
      {open && group.rooms.length === 0 && <p className="px-2 py-1 text-xs text-text-3">No room yet.</p>}
      {open && group.rooms.length > 0 && (
        <ul>
          {group.rooms.map((room) => (
            <li key={room.id}>
              <RoomRow room={room} selected={room.id === selected} inCall={room.id === mine?.room} gestures={gestures} onSelect={onSelect} />
              {room.call && (
                <Participants
                  room={room.name}
                  call={room.call}
                  me={room.id === mine?.room ? mine.me : null}
                  onClaude={() => onClaude(room.id)}
                />
              )}
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}

interface RoomRowProps {
  room: Room;
  selected: boolean;
  /** I am in its call. */
  inCall: boolean;
  gestures: RoomGestures;
  onSelect: (id: string) => void;
}

function RoomRow({ room, selected, inCall, gestures, onSelect }: RoomRowProps) {
  const live = isLive(room);
  const entries: MenuEntry[] = [
    { label: "Copy link", icon: Copy, onSelect: () => gestures.copyLink(room) },
    { kind: "separator" },
    ...(live
      ? [{ label: "Terminate", icon: Square, disabledReason: room.refusals.terminate ?? undefined, onSelect: () => gestures.terminate(room) }]
      : [
          { label: "Relaunch", icon: RotateCcw, disabledReason: room.refusals.relaunch ?? undefined, onSelect: () => gestures.relaunch(room) },
          { label: "Delete", icon: Trash2, danger: true, disabledReason: room.refusals.delete ?? undefined, onSelect: () => gestures.remove(room) },
        ]),
  ];
  return (
    <div className={cn("group/room relative flex h-7 items-center rounded", selected ? "bg-active" : "hover:bg-hover")}>
      <button
        type="button"
        aria-current={selected ? "page" : undefined}
        onClick={() => onSelect(room.id)}
        className={cn("flex h-full min-w-0 flex-1 items-center gap-1.5 rounded px-2 text-left", !live ? "text-text-3" : inCall ? "text-st-done" : selected ? "text-text" : "text-text-2")}
      >
        <AudioLines size={13} className={cn("shrink-0", room.call ? "text-st-done" : "text-text-3")} aria-hidden />
        <span className="flex-1 truncate">{room.name}</span>
        {!live && <span className="shrink-0 text-xs group-focus-within/room:opacity-0 group-hover/room:opacity-0">Terminated</span>}
      </button>
      {/* `Menu` wraps its button in a box of its own: the place is given around it. */}
      <div className="absolute inset-y-0 right-1 flex items-center">
        <Menu
          label={`Actions for ${room.name}`}
          entries={entries}
          trigger={({ open, toggle }) => (
            <button
              type="button"
              aria-label={`Actions for ${room.name}`}
              aria-haspopup="menu"
              aria-expanded={open}
              onClick={toggle}
              className={cn(
                "grid h-5 w-5 place-items-center rounded text-text-3 group-hover/room:opacity-100 hover:bg-hover hover:text-text focus-visible:opacity-100",
                !open && "opacity-0",
              )}
            >
              <MoreHorizontal size={12} aria-hidden />
            </button>
          )}
        />
      </div>
    </div>
  );
}
