import { useId, useState } from "react";
import { Check, Folder } from "lucide-react";
import { Button, Modal, TextInput, Tooltip } from "@pdo/extension-ui";
import { ApiError, type Project } from "./api";
import { cn } from "./cn";

const NAME_MAX = 80;

export default function NewRoomDialog({
  projects,
  initialProject,
  refusal,
  onOpen,
  onClose,
}: {
  projects: Project[];
  initialProject: string | null;
  /** Why I may not open a Room in a Project; `undefined` when I may. */
  refusal: (projectId: string) => string | undefined;
  onOpen: (name: string, projectId: string) => Promise<void>;
  onClose: () => void;
}) {
  const [name, setName] = useState("");
  const [project, setProject] = useState(() =>
    initialProject && !refusal(initialProject) ? initialProject : (projects.find((p) => !refusal(p.id))?.id ?? null),
  );
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<{ message: string; ofName: boolean } | null>(null);
  const errorId = useId();
  const ready = !!name.trim() && project !== null && !busy;

  const submit = async () => {
    if (!ready) return;
    setBusy(true);
    setError(null);
    try {
      await onOpen(name, project);
    } catch (e) {
      const slug = e instanceof ApiError ? e.slug : "";
      setError({ message: e instanceof Error ? e.message : String(e), ofName: slug === "name_taken" || slug === "invalid" });
      setBusy(false);
    }
  };

  return (
    <Modal
      title="New room"
      data-testid="room-new"
      onClose={onClose}
      onSubmit={() => void submit()}
      actions={
        <>
          <Button onClick={onClose}>Cancel</Button>
          <Button tone="primary" disabled={!ready} onClick={() => void submit()}>
            Open room
          </Button>
        </>
      }
    >
      <form
        className="flex flex-col gap-3 text-md"
        onSubmit={(e) => {
          e.preventDefault();
          void submit();
        }}
      >
        <label className="block">
          <span className="mb-1 block text-xs text-text-2">Name (it cannot be changed later)</span>
          <TextInput
            autoFocus
            data-autofocus=""
            className="w-full"
            value={name}
            maxLength={NAME_MAX}
            placeholder="Release planning"
            invalid={error?.ofName}
            aria-describedby={error?.ofName ? errorId : undefined}
            onChange={(e) => {
              setName(e.target.value);
              setError(null);
            }}
          />
          {error?.ofName && (
            <span id={errorId} role="alert" className="mt-1 block text-xs text-st-failed">
              {error.message}
            </span>
          )}
        </label>
        <div>
          <span className="mb-1 block text-xs text-text-2">Project</span>
          <div role="radiogroup" aria-label="Project" className="max-h-60 space-y-0.5 overflow-y-auto">
            {projects.map(({ id, name: label }) => {
              const selected = id === project;
              const why = refusal(id);
              const row = (
                <button
                  key={id}
                  type="button"
                  role="radio"
                  aria-checked={selected}
                  aria-disabled={why ? true : undefined}
                  onClick={() => !why && setProject(id)}
                  className={cn(
                    "flex h-7 w-full items-center gap-2 rounded border px-2 text-left",
                    selected ? "border-selected-edge bg-selected text-text" : "border-transparent text-text-2",
                    why ? "cursor-not-allowed opacity-50" : !selected && "hover:bg-hover",
                  )}
                >
                  <Folder size={13} className={cn("shrink-0", selected ? "text-primary" : "text-text-3")} aria-hidden />
                  <span className="flex-1 truncate">{label}</span>
                  {selected && <Check size={12} className="shrink-0 text-primary" aria-hidden />}
                </button>
              );
              return why ? (
                <Tooltip key={id} label={label} description={why}>
                  {row}
                </Tooltip>
              ) : (
                row
              );
            })}
          </div>
        </div>
        <p className="text-xs text-text-2">Claude runs with your Claude account and your rights, for everyone who joins the call.</p>
        {error && !error.ofName && (
          <p role="alert" className="text-xs text-st-failed">
            {error.message}
          </p>
        )}
      </form>
    </Modal>
  );
}
