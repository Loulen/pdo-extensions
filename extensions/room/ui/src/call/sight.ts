// What of Room this tab has on screen: its page or another screen of PDO, the
// Room shown there, and the last content of each Shared screen that was seen.
// The page says it; the bar of the other screens reads it.
import { useEffect, useLayoutEffect, useSyncExternalStore } from "react";
import type { Room } from "../api";
import { roomLink } from "../model";
import { CLAUDE_FOLDED, store } from "../panels";

interface Sight {
  /** The page of Room is on screen. */
  page: boolean;
  /** The Room it shows. */
  room: string | null;
}

const NOTHING: Sight = { page: false, room: null };

let sight = NOTHING;
const listeners = new Set<() => void>();
/** By Room, the revision of the last content seen. */
const seen = new Map<string, number>();

function set(next: Sight) {
  sight = next;
  listeners.forEach((listener) => listener());
}

const subscribe = (listener: () => void) => {
  listeners.add(listener);
  return () => void listeners.delete(listener);
};

export const useSight = (): Sight => useSyncExternalStore(subscribe, () => sight);

/** For the page: it is on screen, and shows `room`. */
export function useInSight(room: Room | null) {
  const id = room?.id ?? null;
  // Before the browser paints: the bar never shows above the page.
  useLayoutEffect(() => set({ page: true, room: id }), [id]);
  useLayoutEffect(() => () => set(NOTHING), []);
  const revision = room?.screen?.revision;
  useEffect(() => {
    if (id && revision !== undefined) seen.set(id, revision);
  }, [id, revision]);
}

/** Whether the content `revision` of `room` came after the last one seen there. */
export const isUnseen = (room: string, revision: number) => revision > (seen.get(room) ?? 0);

/** Shows the page of `room`, with Claude's terminal unfolded when it is what is looked for. */
export function goToRoom(room: string, { terminal = false } = {}) {
  if (terminal) store(CLAUDE_FOLDED, "");
  const link = roomLink(room);
  // The core follows the address: the same one again says nothing by itself.
  if (window.location.hash === link) window.dispatchEvent(new HashChangeEvent("hashchange"));
  else window.location.hash = link;
}

/** For the tests: nothing was ever seen. */
export function forgetSight() {
  seen.clear();
  set(NOTHING);
}
