// Where a Node de canvas works, outside React (ACD-723): what its form offers,
// how a repository and a branch are named, and the sentence that says it. The
// host decides: a folder of the daemon's machine while it lets one be chosen,
// else the node's own copy of a repository of the Projet, or an empty folder.
import type { CanvasNode, CopyChoice, Project, RepoBranches } from "./api";

/** What the form of a node offers as its place. */
export type PlaceForm =
  /** A folder typed, `defaultFolder` shown when nothing is. */
  | { kind: "folder"; defaultFolder: string }
  /** One of the repositories of the Projet, or none. */
  | { kind: "copy"; repositories: string[]; primary: string | null }
  /** Nothing to choose: an empty folder of its own. */
  | { kind: "empty" };

/** What an empty folder is called. */
export const EMPTY_FOLDER = "An empty folder of its own";

/**
 * What the form of `node` offers. `folders`: whether the host lets a folder of
 * the daemon's machine be chosen; a node posed for a copy (from the CLI) then
 * keeps its choice. `project`: the Canvas's, `null` outside any or unread.
 */
export function placeFormOf(
  node: Pick<CanvasNode, "place">,
  project: Project | null,
  folders: boolean,
  defaultFolder: string,
): PlaceForm {
  if (folders && node.place.kind === "folder") return { kind: "folder", defaultFolder };
  const members = project?.members ?? [];
  const primary = project?.primary_repo ?? members[0] ?? null;
  // A Projet whose repositories are not read: its primary one, unnamed.
  if (!primary && (project || node.place.kind !== "copy")) return { kind: "empty" };
  return { kind: "copy", primary, repositories: primary ? [primary, ...members.filter((path) => path !== primary)] : [] };
}

const segments = (path: string) => path.replace(/\.git\/?$/, "").split(/[/\\:]/).filter(Boolean);

/** How a repository reads: its folder's name, with its parent's when another of `among` has the same. */
export function repositoryName(path: string, among: readonly string[] = []): string {
  const name = segments(path).at(-1) ?? path;
  const twin = among.some((other) => other !== path && segments(other).at(-1) === name);
  return twin ? segments(path).slice(-2).join("/") : name;
}

/** The branches of the Runs, which no one starts from. */
const RUN_BRANCHES = /^(?:[^/]+\/)?pdo\/run-/;

/** A branch without its remote: `main` for `origin/main`. */
function bare(name: string, list: RepoBranches): string {
  const known = list.branches.find((b) => b.name === name);
  return known?.kind === "remote" ? name.slice(name.indexOf("/") + 1) : name;
}

/** How the branch a copy is cut from when none is named reads; `null` when unknown. */
export function defaultBranch(list: RepoBranches | null | undefined): string | null {
  const source = list?.default_source;
  return source ? (source.local ?? bare(source.name, list)) : null;
}

/** How the branch `name` reads, `null` the default one; `null` when unknown. */
export function branchName(name: string | null, list: RepoBranches | null | undefined): string | null {
  if (name === null) return defaultBranch(list);
  return list ? bare(name, list) : name;
}

/** The branches one may start from, the local ones first. */
export function branchesOffered(list: RepoBranches | null | undefined): RepoBranches["branches"] {
  const offered = (list?.branches ?? []).filter((b) => !/(?:^|\/)HEAD$/.test(b.name) && !RUN_BRANCHES.test(b.name));
  return [...offered.filter((b) => b.kind === "local"), ...offered.filter((b) => b.kind === "remote")];
}

/** The branch `project` fixes for its repository `path`, if it does. */
export function fixedBranch(project: Project | null, path: string): string | undefined {
  return project?.source_branches?.find((fixed) => fixed.path === path)?.branch;
}

/** What the form says under the prompt; `null`: nothing (a folder says itself). */
export function placeSentence(
  form: PlaceForm,
  chosen: CopyChoice,
  branches: RepoBranches | null | undefined,
): string | null {
  if (form.kind === "folder") return null;
  if (form.kind === "empty" || chosen.no_repository) return "It works in an empty folder of its own, on a Runner.";
  const path = chosen.repository ?? form.primary;
  const copy = path ? repositoryName(path, form.repositories) : "the Project's repository";
  const from = branchName(chosen.branch, branches);
  return `It works in its own copy of ${copy}, on a new branch${from ? ` cut from ${from}` : ""}.`;
}

/** The repository of the copy `node` works in, `null` when it works in none. */
export function repositoryOf(node: Pick<CanvasNode, "place">, project: Project | null): string | null {
  if (node.place.kind !== "copy") return null;
  return node.place.repository ?? project?.primary_repo ?? project?.members[0] ?? null;
}

/** `repo@branch` of a node started in a copy, as its header says it; `null` for any other. */
export function copyLine(
  node: Pick<CanvasNode, "place" | "session">,
  project: Project | null,
  branches: RepoBranches | null | undefined,
): string | null {
  const path = repositoryOf(node, project);
  if (!node.session || !path || node.place.kind !== "copy") return null;
  const branch = branchName(node.place.branch, branches);
  return `${repositoryName(path, project?.members)}${branch ? `@${branch}` : ""}`;
}

/** Where a relaunch in the frame the host now gives puts a node. */
export function relaunchPlace(node: Pick<CanvasNode, "place">, project: Project | null): string {
  if (node.place.kind === "folder") return "in its folder";
  if (node.place.kind === "empty") return "in an empty folder of its own";
  const path = repositoryOf(node, project);
  return path ? `in a copy of ${repositoryName(path, project?.members)}` : "in a copy of the Project's repository";
}
