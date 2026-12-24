// A probed socket in memory (`ProbedSocket` of `@pdo/extension-ui`): a test
// opens it, delivers what the daemon would send, and reads what was sent.
import type { ProbedSocket, ProbedSocketState } from "@pdo/extension-ui";

export class FakeSocket implements ProbedSocket {
  state: ProbedSocketState = "connexion";
  /** What the page sent, parsed. */
  sent: Record<string, unknown>[] = [];
  closed = false;
  private messages = new Set<(data: string | ArrayBuffer) => void>();
  private states = new Set<(state: ProbedSocketState) => void>();

  readonly path: string;

  constructor(path: string) {
    this.path = path;
  }

  send(data: string | ArrayBuffer | ArrayBufferView<ArrayBuffer> | Blob): boolean {
    if (this.state !== "ouvert") return false;
    this.sent.push(JSON.parse(String(data)));
    return true;
  }
  onMessage(listener: (data: string | ArrayBuffer) => void) {
    this.messages.add(listener);
    return () => void this.messages.delete(listener);
  }
  onState(listener: (state: ProbedSocketState) => void) {
    this.states.add(listener);
    return () => void this.states.delete(listener);
  }
  close() {
    this.closed = true;
  }

  /** The socket goes to `state`. */
  to(state: ProbedSocketState) {
    this.state = state;
    for (const listener of this.states) listener(state);
  }
  /** The daemon sends `message`. */
  deliver(message: unknown) {
    for (const listener of this.messages) listener(JSON.stringify(message));
  }
}
