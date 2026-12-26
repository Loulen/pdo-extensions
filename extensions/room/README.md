# Room

Open a Claude Code session in a Project, and talk with it aloud from the browser. **Room** in the top
bar lists the rooms of the Projects you may read; a room shows Claude's terminal at the right, and in
the centre the shared screen, where Claude shows a page, a screen of PDO or a website to everyone in
the room.

Room is **not published** for now (`"publish": false` in `extension.json`): install it from a build.

## Install from a build

It takes [Claude Code](https://code.claude.com/docs) on the machine that runs PDO, signed in. From
the root of the repository:

```sh
make build
pdo ext install --file dist/room
```

For the sound, it also takes Linux and [a few packages](#the-sound-of-a-room).

**Room** appears in the top bar without a reload. Remove it with `pdo ext remove room`: its rooms
are sessions of PDO, terminate and delete them first.

## The claude-voice harness

Rooms run on a harness of their own, `claude-voice`: Claude Code with voice calls available, asking
for approvals on screen. The page offers to add it when it is missing: **Add it** writes a block at
the end of PDO's harness file, `~/.pdo/harnesses/descriptors.yaml`, and needs the right to change the
instance's settings.

- Everything already in the file stays as it is, byte for byte. When the block cannot be added
  without a risk (another indentation, another structure), Room changes nothing and shows the block
  to copy.
- A `claude-voice` harness you declared yourself is used as it is.
- Your other harnesses and your Runs do not change. In particular, the nodes of a Run keep
  `CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC=1`, which PDO sets and which turns voice calls off.
- Two things are allowed in advance, for the shared screen: the command `pdo ext room show`, and
  writing in the folder where the rooms keep the pages they show,
  `~/.pdo/extensions/room/pages/`. Claude asks for anything else.

A block added by an earlier build allows the command only, and Claude then asks before it writes a
page: delete the block, and add it again.

To remove it, delete the `claude-voice` block from the file.

## A room

- **Open**: a name, unique in the instance and never changed, and a Project. Claude starts in the
  Project's primary repository, with your Claude account and your rights in PDO. Other sessions work
  in that folder at the same time: Claude is asked not to modify the code there, and to suggest a Run
  instead. Nothing prevents it, but its approvals are asked on screen.
- **First question**: the first time in a folder, Claude Code asks if you trust it. Answer in the
  terminal; the page says so.
- **Terminate** ends the session and keeps the room; **Relaunch** goes on with the same
  conversation; **Delete** takes a terminated room out of the list. A room that ended before Claude
  had a conversation (you answered « No » to the first question) starts a new one when relaunched:
  same name, new link.
- `[` folds the list, `]` folds Claude, **Enlarge** folds both.

Each gesture is an operation of PDO on a session (`open`, `terminate`, `relaunch`, `forget`): an
extension of rights decides, and a gesture you may not make is greyed with its reason. A live room
counts in the limit of concurrent sessions.

## Calling Claude

**Call**, at the foot of the list: your browser asks for the microphone, Claude joins, and you talk.
What you ask aloud, Claude does in its session, as if you had typed it. The others **Join call**:
everyone hears everyone, and Claude hears them all. Wear a headset: without one, the others and
Claude may hear themselves in your microphone.

What it takes:

- **PDO at an `https://` address, or at `http://localhost`.** Browsers give the microphone to no
  other page.
- **The right to control the terminal of the room.** Without it there is no sound at all, in either
  direction, and the page says so. Voices go to Anthropic through the Claude account of whoever
  launched the room, and what is asked in the call runs with their rights: the page names them before
  you join.
- **« Voice requests while locked » turned on in Claude Code**, or Claude refuses what it is asked
  aloud. When it is off, the page says so: type `/config` in the terminal and turn it on. It applies
  to every Claude session of that account and lets whoever is in the call give orders, so Room never
  turns it on for you.
- **The [sound of the room](#the-sound-of-a-room)**, and Claude at its prompt: Room types `/voice
  call` in the terminal, and submits it only once it reads it there, alone. When Claude asks
  something, answer first. If another browser controls the terminal, Room takes control of it.

During the call:

- Claude and the people in the call show under the room, to everyone who may see it: who talks, who
  is muted, and what Claude does.
  **Waiting for you** means that Claude asks for an approval: answer it in the terminal. Nothing said
  aloud, and nothing Room does, answers it.
- **Mute** is for your microphone only. **Pause Claude** is for the whole room: Claude hears nobody
  until somebody resumes it, and people still hear each other. Its line says who paused it.
- **Hang up** turns your microphone off at once. The others stay, with Claude; the last one to hang up
  ends Claude's call. If Claude does not leave, the page says how to end its call by hand.
- **The call follows you in PDO.** On every other screen, a bar under the top bar says which room you
  are in and what Claude does, with the same buttons; the name of the room takes you back to it.
  **Answer in the room** leads to Claude's terminal when it waits for you, and **Claude is showing
  something** to what it put on the shared screen since you left.
- Reloading or closing the tab leaves the call. When nobody else is in it, Claude's call stays open and
  hears silence. The room shows it: **Join call**, or **End Claude's call**.
- A link that would replace the page of PDO, such as the Review page of a Run, opens in another tab
  during a call: the bar is not there, the call goes on in the first one.
- When Claude's call ends by itself, its line says **Call ended**, and **Call Claude again** brings
  it back. Meanwhile, people still hear each other.
- One call at a time in a tab: calling in another room offers to hang up the first one.
- One tab is one person in the call. In two tabs, you hear yourself.
- On the machine that runs PDO, a voice takes about 130 ms from one browser to another, 50 of them in
  Room; a network adds its own delay. A slow connection makes holes in the sound of whoever has it,
  and delays nobody else.

## The sound of a room

Each live room has a virtual microphone (what Claude hears) and a virtual speaker (what Claude
says). Two rooms never hear each other, and Claude does not hear itself. It works on Linux only.
Install the packages of your machine (Debian and Ubuntu):

| The machine that runs PDO | Command |
| --- | --- |
| A server, without sound | `sudo apt install pulseaudio libasound2-plugins` |
| A PC with PipeWire (`systemctl --user is-active pipewire-pulse` says `active`) | `sudo apt install pulseaudio-utils libasound2-plugins` |

> **On a PC with PipeWire, do not install `pulseaudio`**: on Ubuntu 24.04, it removes
> `pipewire-alsa` and `pipewire-audio`, which your own sound goes through.

- When something is missing, the page says which package and gives the command; **Check again** looks
  at once. The room does not need a relaunch, and its terminal works meanwhile.
- **On a PC with PipeWire**, a room adds two devices to your sound settings, « Room microphone » and
  « Room speaker ». Your default output and input stay the same. On a machine with no output at
  all, PipeWire makes « Room speaker » the default one while the room lives.
- **Anywhere else**, each room runs a PulseAudio of its own, which only your user reaches. A
  PulseAudio you already run is left alone.
- The sound lives as long as the session: it stays when PDO restarts, and goes when you terminate the
  room. A room launched before Room gave a sound gets one when it is relaunched.

## The shared screen

Ask Claude for what you want to see, "draw a mind map of what is left", "show us ROOM-7", "open the
Wikipedia page on WebRTC": it shows in the centre for everyone who has the room open, without a
reload, and whoever comes later finds it there. Each person scrolls and clicks for themselves. What
Claude shows next replaces it; it survives a restart of PDO, and goes with the room when you delete
it.

- **A page Claude writes** runs its scripts, isolated: it reaches neither PDO, nor its cookies, nor
  the network. In a new tab it is just as isolated. After a correction ("a smaller title"), you keep
  your place in it. One limit: Firefox, and a Chrome that does not know the
  `Connection-Allowlist` header (139 does not), let a page open a connection to a host it names. No
  request is sent on it, but that host learns the address of whoever looks and when, and its name,
  which the page chooses, can carry a short text of the page. An up to date Chrome refuses it.
- **A screen of PDO**, by its link (`#/ext/…`, `#/runs/…`, `#/pages/…`), shows with the rights of
  whoever looks: two people may not see the same thing in it. A room does not show in a room.
- **A website** shows when it accepts to be inside another page. Many refuse (GitHub, for one): the
  screen then stays as it is, and Claude offers a screenshot or a link. A site cannot take you out
  of PDO. An `http://` address is refused when PDO is on HTTPS, and so is an address of your own
  machine (`localhost`): mount the app as a page of PDO (`pdo page mount`) and show that.

Claude does it with a command, which you can run too. It takes the right to write in the terminal of
the room; to see the screen takes the right to read it.

```sh
pdo ext room show --room "Canvas bugs" --file page.html     # or `-`, the standard input
pdo ext room show --room "Canvas bugs" '#/ext/pm/topbar/end/tache/ROOM-7'
pdo ext room show --room "Canvas bugs" https://fr.wikipedia.org/wiki/WebRTC
pdo ext room show --room "Canvas bugs" --clear
```

## Develop

The words are in [CONTEXT.md](CONTEXT.md). `src/session.rs` holds the rooms, `src/harness.rs` the
harness, `src/sound/` the virtual microphone and speaker, `src/call/` the call and its sound,
`src/http.rs` the API of the page (`/ext/room/v1`), `src/origin.rs` the key that keeps the other
sites out of a call; `ui/` holds the page, with the list (`RoomList.tsx`), the centre
(`SharedScreen.tsx`) and Claude's pane (`ClaudePane.tsx`) apart.

The shared screen: `src/show.rs` is the command, `src/site.rs` says if a site can be shown,
`src/screen.rs` keeps what is shown, `src/page.rs` isolates a page. `ui/src/pdoScreen.tsx` holds all
that Room knows of the inside of the core's page, to hide its top bar. `/ext/room/v1/events` tells
each new content (`{"type": "screen", "room", "revision"}`), to the page and to anything else in PDO.

The call: `/ext/room/v1/rooms/<id>/call` is a WebSocket, whose messages `src/http.rs` lists. It opens
with the key that the same address gives without an upgrade, or says there why not. Sound is
16-bit mono PCM at 48 kHz, in frames of 20 ms, both ways. `src/call/mod.rs` mixes the voices, for each
one without its own, and decides which page starts or ends Claude's call: a page never does on its own.
`ui/src/call/call.ts` holds the call of the tab outside every component, and `CallCommands.tsx` its
buttons, for any screen that shows it: `CallBar.tsx` is the bar of the other screens, and `sight.ts`
knows what of Room is on screen.
`ui/src/call/terminal.ts` types in Claude's terminal: it relies on the core's terminal socket and on
the way Claude Code draws its prompt, which are **out of contract**. All of it stays in that file.

`tests/isolation.rs` shows a hostile page in the Chrome and the Firefox of the machine, and counts
what gets out; without either, it is skipped. `ROOM_BROWSERS=<paths>` picks others, `ROOM_BROWSERS=`
none.

```sh
make lint && make test && make build
```

The tests of the sound need `pulseaudio`, `libasound2-plugins` and `alsa-utils`; without them, those
that hear real sound are skipped (never in CI). `ROOM_TEST_PIPEWIRE=1` also runs them on the PipeWire
of the machine: use a container, they add and remove devices.
