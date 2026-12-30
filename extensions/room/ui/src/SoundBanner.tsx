// What a live Room says, over the centre and Claude, when it has no sound. With
// one, it says nothing.
import { useState } from "react";
import { Copy } from "lucide-react";
import { Banner, Button, copyToClipboard, toast } from "@pdo/extension-ui";
import type { Sound } from "./api";
import { soundProblem } from "./model";

export default function SoundBanner({ sound, onCheck }: { sound: Sound; onCheck: () => Promise<void> }) {
  const [checking, setChecking] = useState(false);
  const problem = soundProblem(sound);
  if (!problem) return null;
  const { command } = problem;
  const check = () => {
    setChecking(true);
    void onCheck().finally(() => setChecking(false));
  };
  const copy = async (text: string) => {
    const copied = await copyToClipboard(text);
    toast(copied ? "Command copied" : "Could not copy the command.", copied ? "info" : "error");
  };
  return (
    <Banner
      wrap
      tone="blocked"
      title={problem.title}
      text={problem.text}
      actions={
        problem.canCheck && (
          <>
            {command && (
              <Button icon={Copy} onClick={() => void copy(command)}>
                Copy command
              </Button>
            )}
            <Button disabled={checking} onClick={check}>
              Check again
            </Button>
          </>
        )
      }
    />
  );
}
