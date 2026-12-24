// The test double of the core's shared module `@pdo/extension-ui` (Vitest puts
// it in its place, vite.config.ts): what the page uses of it. A test reads what
// was copied in `copied`, and the toasts in `toasts`.
import { FakeSocket } from "./fakeSocket";

export * from "./primitives";

/** What `copyToClipboard` received, in order. */
export const copied: string[] = [];

export function copyToClipboard(text: string): Promise<boolean> {
  copied.push(text);
  return Promise.resolve(true);
}

export const openProbedSocket = (path: string) => new FakeSocket(path);

export function SessionTerminal({ session }: { session: string }) {
  return <textarea aria-label="Terminal" data-session={session} />;
}
