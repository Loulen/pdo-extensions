// What a board reads of the core beside its nodes (ACD-723): where the Runs of
// the nodes that wait or are prepared stand, read again while they do, and the
// branches of the repositories their copies come from, each read once.
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { Api, CanvasNode, Project, RepoBranches, RunStanding } from "./api";
import { fixedBranch, repositoryOf } from "./place";
import { followsRun } from "./standing";

/** How often a line is read again: a place frees at any time. */
export const RUN_POLL_MS = 4000;

/** Where the Runs of the nodes that wait or are prepared stand, by Run; `null`: unreadable. */
export function useRuns(api: Pick<Api, "run">, nodes: ReadonlyMap<string, CanvasNode>): ReadonlyMap<string, RunStanding | null> {
  const [runs, setRuns] = useState<ReadonlyMap<string, RunStanding | null>>(new Map());
  // A change of a node's session reads its Run again at once.
  const followed = [...nodes.values()]
    .filter(followsRun)
    .map((node) => `${node.session!.run_id} ${node.session!.updated_at}`)
    .sort()
    .join("\n");
  useEffect(() => {
    if (!followed) {
      setRuns((held) => (held.size ? new Map() : held));
      return;
    }
    const ids = followed.split("\n").map((line) => line.split(" ")[0]);
    let live = true;
    const read = async () => {
      if (document.visibilityState === "hidden") return;
      const read = await Promise.all(ids.map(async (id) => [id, await api.run(id)] as const));
      if (live) setRuns(new Map(read));
    };
    void read();
    const timer = setInterval(() => void read(), RUN_POLL_MS);
    return () => {
      live = false;
      clearInterval(timer);
    };
  }, [api, followed]);
  return runs;
}

/** The branches read, by repository (`null`: unreadable), and what reads those of one. */
export interface Branches {
  known: ReadonlyMap<string, RepoBranches | null>;
  read(repository: string): void;
}

const NONE_READ: Branches["known"] = new Map();

/** The branches of the repositories of `project`: those of its started copies at once, any other when asked. */
export function useBranches(
  api: Pick<Api, "branches">,
  project: Project | null,
  nodes: ReadonlyMap<string, CanvasNode>,
): Branches {
  // What the answers depend on: the same Projet read again keeps them, another
  // one, or another branch it fixes, has its own.
  const of = JSON.stringify([project?.id ?? null, project?.source_branches ?? []]);
  const current = useRef(project);
  current.current = project;
  const [held, setHeld] = useState<{ of: string; known: Branches["known"] }>({ of, known: NONE_READ });
  const asked = useRef({ of, repositories: new Set<string>() });
  const read = useCallback(
    (repository: string) => {
      if (asked.current.of !== of) asked.current = { of, repositories: new Set() };
      if (asked.current.repositories.has(repository)) return;
      asked.current.repositories.add(repository);
      void api.branches(repository, fixedBranch(current.current, repository)).then((list) => {
        // An answer for what the Projet was is dropped.
        if (asked.current.of !== of) return;
        setHeld((held) => ({ of, known: new Map(held.of === of ? held.known : NONE_READ).set(repository, list) }));
      });
    },
    [api, of],
  );
  const known = held.of === of ? held.known : NONE_READ;
  useEffect(() => {
    for (const node of nodes.values()) {
      const repository = node.session ? repositoryOf(node, project) : null;
      if (repository) read(repository);
    }
  }, [nodes, project, read]);
  return useMemo(() => ({ known, read }), [known, read]);
}
