// Starts and ends Claude Code's own voice call, by typing in its terminal.
//
// OUT OF CONTRACT. Nothing here is an interface PDO or Claude Code gives to
// extensions: the messages of the core's terminal socket (`/sessions/<id>/pty`,
// `resize`, `take_control`, `role`), the key of the browser's « poste », the
// classes of its xterm, and how Claude Code draws its prompt and takes
// `/voice call`, Ctrl+X then H. Seen on PDO 2.142 and Claude Code 2.1.358; any
// version may change them. All of it stays in this file, until the core offers a
// way to submit a command in a Session hébergée.
//
// Enter is the dangerous key: on an approval, it grants it. It is sent only once
// the command alone is read back on the prompt, on a copy of the screen: the
// core's tmux sends only the cells that change, the text of the stream is not
// what is shown.
import { openProbedSocket, type ProbedSocket } from "@pdo/extension-ui";
import { Terminal } from "@xterm/headless/lib-headless/xterm-headless.mjs";

/** Why the terminal was not used, as a person reads it. */
export class TerminalError extends Error {}

/** What a call asks of Claude's terminal. */
export interface ClaudeTerminal {
  /** Types the command that starts Claude's call; `TerminalError` when it did not go. */
  startCall(session: string, signal: AbortSignal): Promise<void>;
  /** Presses the keys that end it. They answer nothing: an approval stays asked. */
  endCall(session: string): Promise<void>;
}

const COMMAND = "/voice call";
const ENTER = "\r";
const BACKSPACE = "\x7f";
const CTRL_X = "\x18";
/** What Claude Code's prompt starts with, and where one types in it. */
const PROMPT = "❯";
const PROMPT_WIDTH = 2;

/** How long the socket, the control and the screen may each take, in ms. */
const ANSWER = 5000;
/** How long the command may take to show, in ms. */
const ECHO = 4000;
/** How long it may take to be erased, in ms. */
const ERASED = 1000;
/** How often the size of the terminal shown is looked at, in ms. */
const FIT = 100;
/** Between the two keys that hang up, in ms. */
const CHORD = 100;
/** Without a terminal on the page to measure. */
const GRID = { cols: 120, rows: 40 };

type Role = { role?: "solo" | "pilot" | "spectator"; read_only?: string };

/** The id of this browser, by which the core gives one control for all its tabs. */
function poste(): string {
  let id: string | null = null;
  try {
    id = localStorage.getItem("pdo.poste");
  } catch {
    // Refused: this connection is on its own.
  }
  return id && /^[\w-]{1,64}$/.test(id) ? `?poste=${encodeURIComponent(id)}` : "";
}

/** The size of the terminal the page shows: Claude Code draws for the last one that typed. */
function shownGrid(): { cols: number; rows: number } | null {
  const screen = document.querySelector<HTMLElement>("[data-testid='room-terminal'] .xterm-screen");
  const rows = screen?.querySelector(".xterm-rows")?.childElementCount ?? 0;
  const cell = screen?.parentElement?.querySelector<HTMLElement>(".xterm-char-measure-element");
  const width = (cell?.offsetWidth ?? 0) / (cell?.textContent?.length || 1);
  if (!screen || !rows || !width) return null;
  return { cols: Math.max(20, Math.round(screen.offsetWidth / width)), rows };
}

/** What is typed on the prompt of `terminal`; `null` when the cursor is on no prompt. */
export function typedOn(terminal: Terminal): string | null {
  const screen = terminal.buffer.active;
  const line = screen.getLine(screen.baseY + screen.cursorY);
  if (!line || screen.cursorX < PROMPT_WIDTH || line.getCell(0)?.getChars() !== PROMPT) return null;
  let text = "";
  for (let x = PROMPT_WIDTH; x < line.length; x++) {
    const cell = line.getCell(x);
    // Dim, it is a suggestion of Claude Code: typing replaces it.
    text += cell && !cell.isDim() ? cell.getChars() || " " : " ";
  }
  // Beside a window narrower than this screen, tmux draws an edge and dots.
  return text.replaceAll("\u00a0", " ").trimEnd().replace(/│?·*$/, "").trimEnd();
}

const wait = (ms: number) => new Promise<void>((done) => setTimeout(done, ms));

/** A connection of its own to the terminal of `session`, in control. */
class Connection {
  readonly screen: Terminal;
  private readonly socket: ProbedSocket;
  private role: Role | null = null;
  private readonly watchers = new Set<() => void>();
  private readonly session: string;
  private readonly fitting: ReturnType<typeof setInterval>;

  private constructor(session: string) {
    this.session = session;
    this.screen = new Terminal({ ...(shownGrid() ?? GRID), scrollback: 0, allowProposedApi: true });
    // The terminal shown takes another size when this browser takes control.
    this.fitting = setInterval(() => {
      const { cols, rows } = shownGrid() ?? this.screen;
      if (cols === this.screen.cols && rows === this.screen.rows) return;
      this.screen.resize(cols, rows);
      this.resize();
    }, FIT);
    this.socket = openProbedSocket(`/sessions/${encodeURIComponent(session)}/pty${poste()}`, { reconnect: false });
    const changed = () => this.watchers.forEach((look) => look());
    this.socket.onState((state) => {
      if (state === "ouvert") this.resize();
      changed();
    });
    this.socket.onMessage((data) => {
      if (typeof data !== "string") return this.screen.write(new Uint8Array(data), changed);
      const message = JSON.parse(data) as Role & { type?: string };
      if (message.type === "role") this.role = message;
      changed();
    });
  }

  static async open(session: string): Promise<Connection> {
    const connection = new Connection(session);
    try {
      await connection.takeControl();
      return connection;
    } catch (e) {
      connection.close();
      throw e;
    }
  }

  private async takeControl() {
    const answered = await this.until(() => this.role !== null || this.socket.state === "hors_ligne", ANSWER);
    if (!answered || !this.role) throw new TerminalError(await this.refusal());
    if (this.role.read_only) throw new TerminalError(this.role.read_only);
    if (this.role.role !== "spectator") return;
    this.socket.send(JSON.stringify({ type: "take_control" }));
    if (!(await this.until(() => this.role?.role !== "spectator", ANSWER))) {
      throw new TerminalError("Another browser controls Claude's terminal, and PDO did not give its control to this one.");
    }
  }

  /** Why the socket did not open: a browser does not say it. */
  private async refusal(): Promise<string> {
    const answer = await fetch(`/sessions/${encodeURIComponent(this.session)}/pty/access`)
      .then((response) => response.json() as Promise<{ sentence?: string }>)
      .catch(() => null);
    return answer?.sentence ?? "Claude's terminal does not answer.";
  }

  private resize() {
    const { cols, rows } = this.screen;
    this.socket.send(JSON.stringify({ type: "resize", cols, rows }));
  }

  type(keys: string) {
    if (!this.socket.send(new TextEncoder().encode(keys))) throw new TerminalError("The connection to Claude's terminal was lost.");
  }

  /** Whether `test` comes true within `limit` ms, looked at each time something is received. */
  until(test: () => boolean, limit: number, signal?: AbortSignal): Promise<boolean> {
    return new Promise((resolve) => {
      const end = (found: boolean) => {
        clearTimeout(timer);
        this.watchers.delete(look);
        signal?.removeEventListener("abort", stop);
        resolve(found);
      };
      const look = () => test() && end(true);
      const stop = () => end(false);
      const timer = setTimeout(stop, limit);
      signal?.addEventListener("abort", stop);
      this.watchers.add(look);
      if (signal?.aborted) stop();
      else look();
    });
  }

  close() {
    clearInterval(this.fitting);
    this.socket.close();
    this.screen.dispose();
    this.watchers.clear();
  }
}

export const claudeTerminal: ClaudeTerminal = {
  async startCall(session, signal) {
    const terminal = await Connection.open(session);
    try {
      const typed = () => typedOn(terminal.screen);
      if (!(await terminal.until(() => typed() === "", ANSWER, signal))) {
        signal.throwIfAborted();
        throw new TerminalError(
          typed() === null
            ? "Claude is not at its prompt. Answer what it asks in its terminal, then call it again."
            : "Claude's prompt already has text. Send it or erase it in the terminal, then call it again.",
        );
      }
      terminal.type(COMMAND);
      const shown = await terminal.until(() => typed() === COMMAND, ECHO, signal);
      if (!shown || signal.aborted) {
        // Erased, never submitted: on anything but the prompt, these keys do nothing.
        terminal.type(BACKSPACE.repeat(COMMAND.length));
        // Closed at once, the connection could take the keys with it.
        await terminal.until(() => typed() === "", ERASED);
        signal.throwIfAborted();
        throw new TerminalError(`Room typed ${COMMAND} in Claude's terminal and did not see it there: it was not sent.`);
      }
      terminal.type(ENTER);
      // As above.
      await terminal.until(() => typed() !== COMMAND, ECHO);
    } finally {
      terminal.close();
    }
  },

  async endCall(session) {
    const terminal = await Connection.open(session);
    try {
      terminal.type(CTRL_X);
      await wait(CHORD);
      terminal.type("h");
      await wait(CHORD);
    } finally {
      terminal.close();
    }
  },
};
