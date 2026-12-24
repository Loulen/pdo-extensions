// A probed socket in memory (`ProbedSocket` of `@pdo/extension-ui`): a test
// opens it, delivers what the daemon would send, and reads what was sent.
import type { ProbedSocket, ProbedSocketState } from "@pdo/extension-ui";

export class FakeSocket implements ProbedSocket {
  state: ProbedSocketState = "connexion";
  /** The messages the page sent, parsed. */
  sent: Record<string, unknown>[] = [];
  /** The binary ones. */
  bytes: Uint8Array[] = [];
  /** Told each text one, parsed. */
  onText: (message: Record<string, unknown>) => void = () => {};
  /** Told each binary message, as a terminal is. */
  onBytes: (bytes: Uint8Array) => void = () => {};
  closed = false;
  private messages = new Set<(data: string | ArrayBuffer) => void>();
  private states = new Set<(state: ProbedSocketState) => void>();

  readonly path: string;

  constructor(path: string) {
    this.path = path;
  }

  send(data: string | ArrayBuffer | ArrayBufferView<ArrayBuffer> | Blob): boolean {
    if (this.state !== "ouvert") return false;
    if (typeof data === "string") {
      this.sent.push(JSON.parse(data));
      this.onText(this.sent.at(-1)!);
    } else {
      const bytes = ArrayBuffer.isView(data) ? new Uint8Array(data.buffer, data.byteOffset, data.byteLength) : new Uint8Array(data as ArrayBuffer);
      this.bytes.push(bytes);
      this.onBytes(bytes);
    }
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
  /** The daemon sends `message`: bytes as they are. */
  deliver(message: unknown) {
    for (const listener of this.messages) listener(message instanceof ArrayBuffer ? message : JSON.stringify(message));
  }
}
