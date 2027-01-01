// What a node shows while nothing runs it (ACD-723): its place in the line of
// a Runner, its preparation there, then, once set aside, its last screen and
// the answer that resumes it; and once ended, what a relaunch does.
import { useEffect, useRef, useState, type FormEvent, type ReactNode } from "react";
import { CircleHelp, Hourglass, Loader2, Moon, Play, Send } from "lucide-react";
import { Button, TextInput } from "@pdo/extension-ui";
import type { CanvasNode, Project } from "./api";
import { timeAgo } from "./model";
import { relaunchPlace, repositoryName, repositoryOf } from "./place";
import { preparingTitle, screenText, setAsideText, waitingTitle, type KnownRun } from "./standing";

/** An icon, a title and a sentence at the centre of the frame. */
function Centred({ icon, title, testId, children }: { icon: ReactNode; title: string; testId: string; children: ReactNode }) {
  return (
    <div
      className="flex min-h-0 flex-1 flex-col items-center justify-center gap-1.5 bg-surface-1 px-6 text-center text-sm text-text-3"
      role="status"
      data-testid={testId}
    >
      {icon}
      <span className="text-text">{title}</span>
      {children}
    </div>
  );
}

/** It waits for a place: where in the line, and that it may be left. */
export function NodeWaiting({ node, run }: { node: CanvasNode; run: KnownRun }) {
  const why = node.session?.waiting;
  return (
    <Centred icon={<Hourglass size={18} aria-hidden />} title={waitingTitle(run)} testId="node-waiting">
      <span>It starts by itself when a place frees. You can leave this canvas.</span>
      {/* Only a reason someone can act on. */}
      {why?.remedy && <span data-testid="node-waiting-why">{`${why.reason} ${why.remedy}`}</span>}
    </Centred>
  );
}

/** Its Runner gets its folder ready. */
export function NodePreparing({ node, run, project }: { node: CanvasNode; run: KnownRun; project: Project | null }) {
  const repository = repositoryOf(node, project);
  const copies = node.place.kind === "copy" && !run?.preparation?.no_repo;
  return (
    <Centred
      icon={<Loader2 size={18} className="animate-spin" aria-hidden />}
      title={preparingTitle(run, repository && repositoryName(repository, project?.members))}
      testId="node-preparing"
    >
      <span>{`It starts by itself when its ${copies ? "copy" : "folder"} is ready. You can leave this canvas.`}</span>
    </Centred>
  );
}

/** The last screen of a session whose terminal is gone, read only, its last lines in view. */
function LastScreen({ runId, since, read }: { runId: string; since: string; read: (runId: string) => Promise<string | null> }) {
  // `undefined`: being read.
  const [screen, setScreen] = useState<string | null | undefined>(undefined);
  const box = useRef<HTMLDivElement>(null);
  const reading = useRef(read);
  reading.current = read;
  useEffect(() => {
    let live = true;
    void reading.current(runId).then((content) => live && setScreen(content === null ? null : screenText(content)));
    return () => {
      live = false;
    };
  }, [runId, since]);
  useEffect(() => {
    if (box.current) box.current.scrollTop = box.current.scrollHeight;
  }, [screen]);
  return (
    // Dark whatever the mode, as the terminal it was.
    <div
      ref={box}
      className="min-h-0 flex-1 overflow-auto bg-surface-0 px-2 py-1.5 text-text-2"
      data-mode="dark"
      data-testid="node-last-screen"
    >
      {screen === null ? (
        <span className="text-xs text-text-3">Its last screen could not be read. Its conversation is kept.</span>
      ) : (
        <pre className="font-mono text-xs whitespace-pre">{screen}</pre>
      )}
    </div>
  );
}

/** Why Answer is greyed while its field is empty. */
const ANSWER_EMPTY = "Write an answer first";

/**
 * A node set aside: its conversation as it was left, what it asked, the answer
 * that resumes it (kept until a Runner has a place) and Resume, without one.
 */
export function NodeSetAside({
  node,
  run,
  refusal,
  busy,
  error,
  readScreen,
  onResume,
}: {
  node: CanvasNode;
  run: KnownRun;
  /** Why the caller may not resume it; `undefined` when it may. */
  refusal?: string;
  busy: boolean;
  /** Why the last gesture was refused. */
  error: string | null;
  readScreen: (runId: string) => Promise<string | null>;
  /** Resumes it, told `answer` when there is one; whether it was accepted. */
  onResume: (answer: string | null) => Promise<boolean>;
}) {
  const [text, setText] = useState("");
  const session = node.session;
  const aside = session?.set_aside;
  if (!session || !aside) return null;
  const empty = text.trim() === "";
  const answer = async (e: FormEvent) => {
    e.preventDefault();
    if (empty || busy || refusal) return;
    if (await onResume(text)) setText("");
  };
  const refused = error ?? (aside.refusal ? `Resume refused: ${aside.refusal}` : null);
  return (
    <div className="flex min-h-0 flex-1 flex-col" data-testid="node-set-aside" data-phase={aside.phase}>
      {session.run_id ? (
        <LastScreen runId={session.run_id} since={aside.since} read={readScreen} />
      ) : (
        <div className="flex-1 bg-surface-0" />
      )}
      <form
        className="flex shrink-0 flex-col gap-2 border-t border-line bg-surface-1 p-2 text-xs"
        onSubmit={(e) => void answer(e)}
        aria-label={`Resume ${node.name}`}
      >
        <div className="flex items-start gap-1.5 text-text-2">
          <Moon size={12} className="mt-0.5 shrink-0" aria-hidden />
          <span data-testid="node-set-aside-text">{setAsideText(node, run)}</span>
        </div>
        {session.wait_message && (
          <div className="flex items-start gap-1.5 text-text">
            <CircleHelp size={12} className="mt-0.5 shrink-0 text-st-await" aria-label="Its question" />
            <span data-testid="node-question">{session.wait_message}</span>
          </div>
        )}
        {refused && (
          <div className="text-st-failed" role="alert" data-testid="node-resume-error">
            {refused}
          </div>
        )}
        {aside.phase !== "resuming" && (
          <div className="pdo-node-live flex items-center gap-1.5">
            <TextInput
              className="min-w-0 flex-1"
              value={text}
              placeholder="Answer to resume it"
              aria-label="Answer to resume it"
              disabled={refusal !== undefined}
              onChange={(e) => setText(e.target.value)}
            />
            <Button
              type="submit"
              tone="primary"
              icon={Send}
              disabled={busy}
              disabledReason={refusal ?? (empty ? ANSWER_EMPTY : undefined)}
              data-testid="node-answer"
            >
              Answer
            </Button>
            {aside.phase === "set_aside" && (
              <Button
                icon={Play}
                disabled={busy}
                disabledReason={refusal}
                onClick={() => void onResume(null)}
                data-testid="node-resume"
              >
                Resume
              </Button>
            )}
          </div>
        )}
      </form>
    </div>
  );
}

/** An ended node: when and why it ended, and what a relaunch does. */
export function NodeEnded({ node, project }: { node: CanvasNode; project: Project | null }) {
  const session = node.session;
  const when = session?.updated_at ? timeAgo(session.updated_at) : null;
  const title = session?.stopped_by_update ? "Stopped by the update" : when ? `Session ended ${when}` : "Session ended";
  return (
    <div className="relative flex min-h-0 flex-1 flex-col bg-surface-1 opacity-80" data-testid="node-ended">
      <div className="absolute inset-0 grid place-items-center p-4">
        <div className="max-w-sm rounded border border-line bg-surface-2 px-4 py-2 text-center text-xs">
          <div className="text-text-2">{title}</div>
          <div className="text-text-3">
            {session?.outdated || session?.stopped_by_update ? (
              <>
                {node.place.kind !== "folder" && "Agents now work on a Runner. "}
                {`Relaunch opens a new conversation with the same prompt, ${relaunchPlace(node, project)}.`}
              </>
            ) : (
              "Relaunch resumes the conversation when the harness can."
            )}
          </div>
        </div>
      </div>
    </div>
  );
}
