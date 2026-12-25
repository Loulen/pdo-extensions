// The panel « Latency measures » (CAN-15, design of node 1QGsy5qV): a pill
// with the Mesures de latence of the last stroke, updated at each lift and
// never during a stroke, unfolded into the last 10 strokes with the context
// of each (pointer and its rate, interface, ink, window), « Copy » for a
// Markdown table, ✕ to fold it. Orange when a stroke kept under 95 % of its
// samples or ran a long task. The board places it (Board.tsx): right of
// Excalidraw's zoom and undo islands on desktop, above the bottom bar in the
// Interface tablette, under Excalidraw's menus.
import { useCallback, useEffect, useRef, useState, useSyncExternalStore } from "react";
import { Check, ChevronUp, Copy, Hand, MousePointer2, PenLine, X } from "lucide-react";
import { Button, copyToClipboard, IconButton, Tooltip } from "@pdo/extension-ui";
import { cn } from "./cn";
import {
  HISTORY_SIZE,
  formatDelay,
  formatFirstInk,
  formatPoints,
  formatRate,
  formatRatio,
  formatWindow,
  latencyHistory,
  lostSamples,
  measuresMarkdown,
  type LatencyHistory,
  type NumberedMeasure,
  type PointerKind,
} from "./latency";

/** How long « Copied » stays, in ms. */
const COPIED_FOR = 2000;

const ALERT = "text-st-await";

function PointerIcon({ pointer, className }: { pointer: PointerKind; className?: string }) {
  const Icon = pointer === "pen" ? PenLine : pointer === "touch" ? Hand : MousePointer2;
  return <Icon size={14} className={cn("shrink-0", className)} aria-label={pointer} />;
}

/** The history of the page and whether it is unfolded, kept up to date. */
export function useLatencyHistory(history: LatencyHistory = latencyHistory) {
  const subscribe = useCallback((listener: () => void) => history.subscribe(listener), [history]);
  const strokes = useSyncExternalStore(subscribe, () => history.list());
  const open = useSyncExternalStore(subscribe, () => history.open);
  return { strokes, open, setOpen: (value: boolean) => history.setOpen(value) };
}

/** The panel, on the page's history. */
export default function LatencyPanel({ history = latencyHistory }: { history?: LatencyHistory }) {
  const { strokes, open, setOpen } = useLatencyHistory(history);
  return <LatencyPill strokes={strokes} open={open} onOpenChange={setOpen} />;
}

export function LatencyPill({
  strokes,
  open,
  onOpenChange,
}: {
  /** The strokes measured, newest first. */
  strokes: readonly NumberedMeasure[];
  open: boolean;
  onOpenChange: (open: boolean) => void;
}) {
  if (open) return <LatencyHistoryTable strokes={strokes} onClose={() => onOpenChange(false)} />;
  const last = strokes[0];
  return (
    <Tooltip
      label="Latency of the last stroke"
      description="Samples received/kept · delay from the press to the first ink · delay from the input to the next frame, median and p95 · long tasks during the stroke. Click for the last 10 strokes."
      side="top"
    >
      <button
        type="button"
        className="flex items-center gap-2 rounded-lg border border-line-strong bg-surface-2 px-3 py-1.5 text-sm text-text-2 hover:bg-hover"
        aria-expanded={false}
        aria-label={last ? `Latency of the last stroke: ${pillText(last)}. Show the last strokes` : "Latency measures: draw a stroke to measure it"}
        onClick={() => onOpenChange(true)}
        data-testid="latency-pill"
      >
        {last ? (
          <span className="flex items-center gap-1.5 font-mono whitespace-nowrap">
            <PointerIcon pointer={last.pointer} className="text-text-3" />
            <span className={cn(lostSamples(last) && ALERT)}>
              {last.received}/{last.kept} <span className="text-text-3">pts</span>
            </span>
            <span className="text-text-3">·</span>
            <span>
              {last.firstInk === null ? "–" : Math.round(last.firstInk)} <span className="text-text-3">ms 1st</span>
            </span>
            <span className="text-text-3">·</span>
            {last.median === null ? (
              <span>– ms</span>
            ) : (
              <span>
                {Math.round(last.median)} <span className="text-text-3">ms p95</span> {Math.round(last.p95 ?? last.median)}
              </span>
            )}
            <span className="text-text-3">·</span>
            <span className={cn(last.longTasks > 0 && ALERT)}>
              {last.longTasks} <span className="text-text-3">long</span>
            </span>
          </span>
        ) : (
          <span className="flex items-center gap-1.5 whitespace-nowrap">
            <PenLine size={14} className="shrink-0 text-text-3" aria-hidden />
            Draw a stroke to measure it
          </span>
        )}
        <ChevronUp size={14} className="shrink-0 text-text-3" aria-hidden />
      </button>
    </Tooltip>
  );
}

/** The pill's numbers, as words for a screen reader. */
function pillText(m: NumberedMeasure): string {
  return `${formatPoints(m)} points, 1st ink ${formatFirstInk(m)}, ${formatDelay(m)}, ${m.longTasks} long tasks`;
}

function LatencyHistoryTable({ strokes, onClose }: { strokes: readonly NumberedMeasure[]; onClose: () => void }) {
  const [copied, setCopied] = useState(false);
  const timer = useRef<ReturnType<typeof setTimeout> | null>(null);
  useEffect(() => () => {
    if (timer.current) clearTimeout(timer.current);
  }, []);
  const copy = async () => {
    if (!(await copyToClipboard(measuresMarkdown(strokes, navigator.userAgent)))) return;
    setCopied(true);
    if (timer.current) clearTimeout(timer.current);
    timer.current = setTimeout(() => setCopied(false), COPIED_FOR);
  };
  const ratio = strokes[0]?.context.ratio ?? window.devicePixelRatio ?? 1;
  const head = "px-3 py-1.5 text-left font-normal whitespace-nowrap text-text-3";
  const cell = "px-3 py-1.5 whitespace-nowrap";
  return (
    <section
      className="flex max-w-full min-w-0 flex-col rounded-lg border border-line-strong bg-surface-2 text-sm text-text-2"
      aria-label="Latency measures"
      data-testid="latency-history"
    >
      <header className="flex items-center gap-3 border-b border-line-soft px-3 py-1.5">
        <span className="font-medium text-text">Latency measures</span>
        <span className="text-xs text-text-3">
          last {strokes.length} of {HISTORY_SIZE} · {formatRatio(ratio)}
        </span>
        <span className="flex-1" />
        <Button size="sm" icon={copied ? Check : Copy} onClick={() => void copy()} disabled={strokes.length === 0}>
          {copied ? "Copied" : "Copy"}
        </Button>
        <IconButton size="sm" icon={X} label="Collapse" onClick={onClose} />
      </header>
      <div className="overflow-x-auto">
        <table className="w-full border-collapse font-mono text-xs">
          <thead>
            <tr>
              <th className={head}>#</th>
              <th className={head}>pts got/kept</th>
              <th className={head}>1st ink</th>
              <th className={head}>in→frame med/p95</th>
              <th className={head}>long</th>
              <th className={head}>pointer</th>
              <th className={head}>UI</th>
              <th className={head}>ink</th>
              <th className={head}>window</th>
            </tr>
          </thead>
          <tbody>
            {strokes.length === 0 && (
              <tr>
                <td colSpan={9} className={cn(cell, "text-text-3")}>
                  Draw a stroke to measure it.
                </td>
              </tr>
            )}
            {strokes.map((m, i) => (
              <tr key={m.n} className={cn("border-t border-line-soft", i === 0 && "bg-hover")} data-testid="latency-row">
                <td className={cn(cell, "text-text-3")}>{m.n}</td>
                <td className={cn(cell, lostSamples(m) && ALERT)}>{formatPoints(m)}</td>
                <td className={cell}>{formatFirstInk(m)}</td>
                <td className={cell}>{formatDelay(m)}</td>
                <td className={cn(cell, m.longTasks > 0 && ALERT)} title={m.causes.length > 0 ? `During: ${m.causes.join(", ")}` : undefined}>
                  {m.longTasks}
                </td>
                <td className={cell}>
                  <span className="flex items-center gap-1.5">
                    <PointerIcon pointer={m.pointer} className="text-text-3" />
                    {formatRate(m)}
                  </span>
                </td>
                <td className={cell}>{m.context.ui}</td>
                <td className={cell}>{m.context.ink}</td>
                <td className={cell}>{formatWindow(m.context)}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </section>
  );
}
