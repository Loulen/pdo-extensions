// The form of a node posed and not started (design of CAN-1, decision 2;
// ACD-723), in its frame: Name, where it works, then Harness, Model, Effort
// and an optional Initial prompt. Where it works follows the host: a
// Repository of the Projet and the branch its own is cut from, an empty folder
// outside any, or, where the host lets one be chosen, a Folder (the Canvas's
// default, locked with a padlock for who may not choose another, the sentence
// of the refusal in its tooltip). The focus lands on the prompt; Enter starts
// it, Shift+Enter goes to the line. A refusal shows in the frame.
import { useEffect, useMemo, useRef, useState, type HTMLAttributes, type KeyboardEvent, type ReactNode } from "react";
import { FolderGit2, FolderOpen, GitBranch, Lock, Play, TriangleAlert } from "lucide-react";
import { Button, Kbd, Segmented, Select, TextArea, TextInput, Tooltip, type SelectOption } from "@pdo/extension-ui";
import type { CanvasNode, HarnessCatalog, RepoBranches } from "./api";
import type { Branches } from "./useNodeReads";
import { branchesOffered, defaultBranch, EMPTY_FOLDER, placeSentence, repositoryName, type PlaceForm } from "./place";
import { formValues, HARNESS_FLOOR, type FormValues } from "./nodes";
import { cn } from "./cn";

/** The effort levels shown when the core's settings name none. */
const EFFORTS = ["low", "medium", "high", "xhigh", "max"];

/** The value of « Default » in a select or the efforts. */
const DEFAULT = "";

/** The value of « No repository » in the repositories. */
const NO_REPOSITORY = "\u0000none";

/** A value one does not choose, in place of a field. */
function Fixed({ children, ...props }: { children: ReactNode } & HTMLAttributes<HTMLSpanElement>) {
  return (
    <span
      className="flex h-6 w-full items-center gap-2 rounded border border-line bg-surface-1 px-2 text-xs text-text-3"
      {...props}
    >
      {children}
    </span>
  );
}

function Label({ children, hint }: { children: string; hint?: string }) {
  return (
    <span className="mb-1 block text-xs text-text-2">
      {children}
      {hint && <span className="ml-1 text-text-3">{hint}</span>}
    </span>
  );
}

export default function NodeForm({
  node,
  catalog,
  place,
  branches,
  folderRefusal,
  autoFocus,
  error,
  busy,
  onStart,
}: {
  node: CanvasNode;
  catalog: HarnessCatalog | null;
  /** What it offers as the place where the node works. */
  place: PlaceForm;
  /** The branches of the repositories, read when one is chosen. */
  branches: Branches;
  /** Why the caller may not choose another folder; `undefined` when it may. */
  folderRefusal?: string;
  /** Just posed by this browser: the focus goes in. */
  autoFocus: boolean;
  /** Why the last Start was refused. */
  error: string | null;
  busy: boolean;
  onStart: (values: FormValues) => void;
}) {
  const [values, setValues] = useState<FormValues>(() => formValues(node));
  const set = (change: Partial<FormValues>) => setValues((v) => ({ ...v, ...change }));
  const prompt = useRef<HTMLTextAreaElement>(null);

  useEffect(() => {
    if (!autoFocus) return;
    // After Excalidraw settled its own focus on the new Element.
    const timer = setTimeout(() => prompt.current?.focus({ preventScroll: true }), 50);
    return () => clearTimeout(timer);
  }, [autoFocus]);

  const copied = place.kind === "copy" && !values.no_repository;
  const repository = copied ? (values.repository ?? place.primary) : null;
  const readBranches = branches.read;
  useEffect(() => {
    if (repository) readBranches(repository);
  }, [repository, readBranches]);
  const list = repository ? branches.known.get(repository) : undefined;

  const harnesses = catalog?.harnesses.filter((h) => h.installed) ?? [];
  const harnessName =
    values.harness ??
    catalog?.defaultHarness ??
    (harnesses.some((h) => h.name === HARNESS_FLOOR) ? HARNESS_FLOOR : harnesses[0]?.name) ??
    null;
  const harness = catalog?.harnesses.find((h) => h.name === harnessName) ?? null;
  const harnessOptions: SelectOption[] = useMemo(() => {
    const names = harnesses.map((h) => h.name);
    if (harnessName && !names.includes(harnessName)) names.unshift(harnessName);
    return names.map((name) => ({ value: name, label: name }));
  }, [harnesses, harnessName]);
  const defaultModel = harnessName ? catalog?.defaultModels[harnessName] : undefined;
  const modelOptions: SelectOption[] = useMemo(() => {
    const models = [...(harness?.models ?? [])];
    if (values.model && !models.includes(values.model)) models.unshift(values.model);
    return [
      { value: DEFAULT, label: "Default", hint: defaultModel },
      ...models.map((m) => ({ value: m, label: m })),
    ];
  }, [harness, values.model, defaultModel]);
  const efforts = harness ? harness.efforts : EFFORTS;
  const effortItems = [
    { value: DEFAULT, label: "Default" },
    ...efforts.map((e) => ({ value: e, label: e })),
    ...(values.effort && !efforts.includes(values.effort) ? [{ value: values.effort, label: values.effort }] : []),
  ];

  const sentence = placeSentence(place, values, list);

  const submit = () => {
    if (busy || !values.name.trim()) return;
    onStart(values);
  };
  // Enter starts the node, wherever the focus is in the form; Shift+Enter is a
  // new line in the prompt.
  const onKeyDown = (e: KeyboardEvent<HTMLElement>) => {
    if (e.key !== "Enter" || e.shiftKey || e.nativeEvent.isComposing) return;
    const target = e.target as HTMLElement;
    if (target.closest("[role='listbox'], [aria-haspopup='listbox']")) return;
    e.preventDefault();
    submit();
  };

  return (
    <form
      className="flex min-h-0 flex-1 flex-col gap-3 overflow-auto p-3 text-sm"
      onSubmit={(e) => {
        e.preventDefault();
        submit();
      }}
      onKeyDown={onKeyDown}
      aria-label={`Start ${node.name}`}
      data-testid="node-form"
    >
      <div className="grid grid-cols-[2fr_3fr] gap-3">
        <label className="pdo-node-live block min-w-0">
          <Label>Name</Label>
          <TextInput className="w-full" value={values.name} onChange={(e) => set({ name: e.target.value })} aria-label="Name" />
        </label>
        {place.kind === "copy" ? (
          <div className="pdo-node-live min-w-0">
            <Label>Repository</Label>
            <RepositorySelect place={place} values={values} onChange={set} />
          </div>
        ) : place.kind === "empty" ? (
          <div className="min-w-0">
            <Label>Folder</Label>
            <Fixed aria-label={`Folder: ${EMPTY_FOLDER}`} data-testid="node-folder-empty">
              <FolderOpen size={11} className="shrink-0" aria-hidden />
              <span className="truncate">{EMPTY_FOLDER}</span>
            </Fixed>
          </div>
        ) : (
          <label className="pdo-node-live block min-w-0">
            <Label>Folder</Label>
            {folderRefusal === undefined ? (
              <TextInput
                mono
                className="w-full"
                value={values.folder}
                placeholder={place.defaultFolder}
                onChange={(e) => set({ folder: e.target.value })}
                aria-label="Folder"
              />
            ) : (
              <Tooltip label={folderRefusal}>
                <Fixed aria-label={`Folder: ${place.defaultFolder}, locked`} data-testid="node-folder-locked">
                  <span className="truncate font-mono">{place.defaultFolder}</span>
                  <Lock size={11} className="ml-auto shrink-0" aria-hidden />
                </Fixed>
              </Tooltip>
            )}
          </label>
        )}
      </div>
      <div className={cn("grid gap-3", copied ? "grid-cols-3" : "grid-cols-2")}>
        {copied && (
          <div className="pdo-node-live min-w-0">
            <Label>From branch</Label>
            <BranchSelect list={list} branch={values.branch} onChange={(branch) => set({ branch })} />
          </div>
        )}
        <div className="pdo-node-live min-w-0">
          <Label>Harness</Label>
          <Select
            label="Harness"
            mono
            className="w-full"
            value={harnessName}
            options={harnessOptions}
            placeholder="Default"
            onChange={(name) => set({ harness: name, model: null, effort: null })}
          />
        </div>
        <div className="pdo-node-live min-w-0">
          <Label hint="optional">Model</Label>
          <Select
            label="Model"
            mono
            className="w-full"
            value={values.model ?? DEFAULT}
            options={modelOptions}
            onChange={(model) => set({ model: model || null })}
          />
        </div>
      </div>
      {(!harness || harness.hasEffort) && (
        <div className="pdo-node-live min-w-0">
          <Label hint="optional">Effort</Label>
          <Segmented
            label="Effort"
            items={effortItems}
            value={values.effort ?? DEFAULT}
            onChange={(effort) => set({ effort: effort || null })}
          />
        </div>
      )}
      <label className="pdo-node-live flex min-h-0 flex-1 flex-col">
        <Label hint="optional">Initial prompt</Label>
        <TextArea
          ref={prompt}
          mono
          className="min-h-16 w-full flex-1 resize-none"
          value={values.prompt}
          placeholder="What should this agent do? Leave empty to start on an empty prompt."
          onChange={(e) => set({ prompt: e.target.value })}
          aria-label="Initial prompt"
        />
      </label>
      {sentence && (
        <p className="text-xs text-text-3" data-testid="node-place">
          {sentence}
        </p>
      )}
      {error && (
        <div
          role="alert"
          className="flex items-start gap-2 rounded border border-st-failed/30 bg-st-failed/14 px-2 py-1.5 text-st-failed"
          data-testid="node-error"
        >
          <TriangleAlert size={13} className="mt-0.5 shrink-0" aria-hidden />
          <span>{error}</span>
        </div>
      )}
      <div className="flex items-center gap-1.5 text-xs text-text-3">
        <Kbd>Enter</Kbd> to start
        <span aria-hidden>·</span>
        <Kbd>Shift+Enter</Kbd> new line
        <Button
          type="submit"
          tone="primary"
          icon={Play}
          className="pdo-node-live ml-auto"
          disabled={busy || !values.name.trim()}
          data-testid="node-start"
        >
          Start
        </Button>
      </div>
    </form>
  );
}

/** The repositories of the Projet, its primary one first, then « No repository ». */
function RepositorySelect({
  place,
  values,
  onChange,
}: {
  place: Extract<PlaceForm, { kind: "copy" }>;
  values: FormValues;
  /** Another repository has its own branches: back to its default one. */
  onChange: (change: Pick<FormValues, "repository" | "branch" | "no_repository">) => void;
}) {
  const { primary, repositories } = place;
  // One the Projet no longer has still shows: the daemon says why it refuses it.
  const gone = values.repository !== null && !repositories.includes(values.repository) ? [values.repository] : [];
  const options: SelectOption[] = [
    ...(primary === null ? [{ value: DEFAULT, label: "The Project's repository", icon: FolderGit2 }] : []),
    ...[...repositories, ...gone].map((path) => ({
      value: path === primary ? DEFAULT : path,
      label: repositoryName(path, repositories),
      icon: FolderGit2,
    })),
    { value: NO_REPOSITORY, label: "No repository" },
  ];
  const value = values.no_repository ? NO_REPOSITORY : (values.repository ?? DEFAULT);
  return (
    <Select
      label="Repository"
      icon={FolderGit2}
      mono
      className="w-full"
      value={value === primary ? DEFAULT : value}
      options={options}
      onChange={(chosen) =>
        onChange({
          repository: chosen === NO_REPOSITORY ? null : chosen || null,
          branch: null,
          no_repository: chosen === NO_REPOSITORY,
        })
      }
    />
  );
}

/** The branches of a repository; the default one, kept unnamed, is read afresh when the node starts. */
function BranchSelect({
  list,
  branch,
  onChange,
}: {
  /** `undefined`: not read yet; `null`: unreadable. */
  list: RepoBranches | null | undefined;
  branch: string | null;
  onChange: (branch: string | null) => void;
}) {
  const offered = branchesOffered(list);
  const options: SelectOption[] = [
    { value: DEFAULT, label: defaultBranch(list) ?? "Default branch", icon: GitBranch, hint: "default" },
    ...(branch !== null && !offered.some((b) => b.name === branch) ? [{ value: branch, label: branch, icon: GitBranch }] : []),
    ...offered.map((b) => ({ value: b.name, label: b.name, icon: GitBranch, hint: b.kind === "local" ? "local" : undefined })),
  ];
  return (
    <Select
      label="From branch"
      icon={GitBranch}
      mono
      className="w-full"
      value={branch ?? DEFAULT}
      options={options}
      onChange={(chosen) => onChange(chosen || null)}
    />
  );
}
