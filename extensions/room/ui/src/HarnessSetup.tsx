// The centre while the claude-voice harness is missing: Room adds it, or shows
// the block to copy when the file is not one it can change safely.
import { useState } from "react";
import { AudioLines, Copy, Plus } from "lucide-react";
import { Button, copyToClipboard, toast } from "@pdo/extension-ui";
import type { Harness } from "./api";
import Notice from "./Notice";

export default function HarnessSetup({ harness, onAdd, onCheck }: { harness: Harness; onAdd: () => Promise<void>; onCheck: () => Promise<void> }) {
  const [busy, setBusy] = useState(false);
  const run = (gesture: () => Promise<void>) => {
    setBusy(true);
    void gesture().finally(() => setBusy(false));
  };
  const path = <code className="font-mono text-xs text-text-3">{harness.path}</code>;
  if (harness.state !== "by_hand") {
    return (
      <Notice
        icon={AudioLines}
        title="Room needs the claude-voice harness"
        text="Claude Code with voice calls on, asking for approvals on screen. Only rooms use it: your other harnesses and your Runs do not change."
      >
        {path}
        <Button tone="primary" icon={Plus} disabled={busy} disabledReason={harness.refusal ?? undefined} onClick={() => run(onAdd)}>
          Add it
        </Button>
      </Notice>
    );
  }
  const copy = async () => {
    const copied = await copyToClipboard(harness.block);
    toast(copied ? "Block copied" : "Could not copy the block: select it instead.", copied ? "info" : "error");
  };
  return (
    <Notice
      icon={AudioLines}
      title="Add the claude-voice harness by hand"
      text="Room could not add it without risking your other harnesses, so it changed nothing. Copy this block into the file below."
    >
      {path}
      <pre
        tabIndex={0}
        aria-label="The claude-voice harness"
        className="w-[672px] max-w-full shrink-0 border border-line p-2.5 text-left font-mono text-xs whitespace-pre-wrap text-text"
      >
        {harness.block}
      </pre>
      <div className="flex gap-2">
        <Button icon={Copy} onClick={() => void copy()}>
          Copy block
        </Button>
        <Button tone="primary" disabled={busy} onClick={() => run(onCheck)}>
          Check again
        </Button>
      </div>
    </Notice>
  );
}
