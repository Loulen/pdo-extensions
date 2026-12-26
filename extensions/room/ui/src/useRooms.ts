// What the page shows, read from the daemon and kept up to date: by the event
// socket, and when the person comes back to the page.
import { useCallback, useEffect, useRef, useState } from "react";
import { toast } from "@pdo/extension-ui";
import type { Api, Call, Harness, Project, Room } from "./api";

/** How long a reload waits for other events, in ms. */
const RELOAD_DELAY = 150;

const withCalls = (rooms: Room[], calls: ReadonlyMap<string, Call | null>) =>
  rooms.map((room) => (calls.has(room.id) ? { ...room, call: calls.get(room.id) ?? null } : room));

export function useRooms(api: Api) {
  const [rooms, setRooms] = useState<Room[] | null>(null);
  const [projects, setProjects] = useState<Project[]>([]);
  const [harness, setHarness] = useState<Harness | null>(null);
  const [failed, setFailed] = useState<string | null>(null);
  /** Why I may not open a Room, by Project; absent when I may. */
  const [openRefusals, setOpenRefusals] = useState<ReadonlyMap<string, string>>(new Map());

  // Only the last read counts: an earlier one may answer after it.
  const turn = useRef(0);
  /** What the socket said of the calls since the last read began: it wins over the answer. */
  const calls = useRef(new Map<string, Call | null>());
  const reload = useCallback(async () => {
    const mine = ++turn.current;
    calls.current.clear();
    try {
      const [nextRooms, nextProjects, nextHarness] = await Promise.all([
        api.rooms(),
        // The core guards this read: refused, the Rooms still name their Projects.
        api.projects().catch(() => []),
        api.harness(),
      ]);
      if (mine !== turn.current) return nextHarness;
      setRooms(withCalls(nextRooms, calls.current));
      setProjects(nextProjects);
      // « By hand » is what « Add it » answered: it stays until the block is there.
      setHarness((now) => (now?.state === "by_hand" && nextHarness.state === "missing" ? now : nextHarness));
      setFailed(null);
      return nextHarness;
    } catch (e) {
      if (mine === turn.current) setFailed(e instanceof Error ? e.message : String(e));
      throw e;
    }
  }, [api]);

  useEffect(() => {
    // Its failure shows in the page.
    const refresh = () => void reload().catch(() => {});
    refresh();
    let timer: ReturnType<typeof setTimeout> | undefined;
    const soon = () => {
      clearTimeout(timer);
      timer = setTimeout(refresh, RELOAD_DELAY);
    };
    const socket = api.events();
    const offMessage = socket.onMessage((data) => {
      const message = JSON.parse(String(data)) as { type: string; room: string; call: Call | null };
      if (message.type !== "call") return soon();
      calls.current.set(message.room, message.call);
      setRooms((now) => now && withCalls(now, calls.current));
    });
    // Open, for the first time or again: what changed before is unknown.
    const offState = socket.onState((state) => state === "ouvert" && soon());
    const onBack = () => document.visibilityState !== "hidden" && soon();
    window.addEventListener("focus", onBack);
    document.addEventListener("visibilitychange", onBack);
    return () => {
      clearTimeout(timer);
      offMessage();
      offState();
      socket.close();
      window.removeEventListener("focus", onBack);
      document.removeEventListener("visibilitychange", onBack);
    };
  }, [api, reload]);

  // Asked again when the Projects change, not at each read of their list.
  const projectIds = JSON.stringify(projects.map((p) => p.id));
  useEffect(() => {
    let current = true;
    const ids: string[] = JSON.parse(projectIds);
    // Unknown, the gesture stays offered: the daemon refuses anyway.
    void Promise.all(ids.map(async (id) => [id, await api.openRefusal(id).catch(() => null)] as const)).then((answers) => {
      if (current) setOpenRefusals(new Map(answers.filter((a): a is [string, string] => a[1] !== null)));
    });
    return () => {
      current = false;
    };
  }, [api, projectIds]);

  const addHarness = useCallback(async () => {
    const added = await api.addHarness();
    setHarness(added);
    if (added.state === "declared") toast("The claude-voice harness is added", "success");
  }, [api]);
  const checkHarness = useCallback(async () => {
    const found = await reload();
    if (found.state !== "declared") toast("The claude-voice harness is still not in the file.", "warning");
  }, [reload]);

  return { rooms, projects, harness, openRefusals, failed, reload, addHarness, checkHarness };
}
