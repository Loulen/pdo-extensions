# Room

Open a Claude Code session in a Project and work with it from the browser. **Room** in the top bar
lists the rooms of the Projects you may read; a room shows Claude's terminal at the right, and in
the centre the place where Claude will show things to everyone in the room.

Room is in progress: talking with Claude aloud, calls with several people and the shared screen come
next. It is **not published** for now (`"publish": false` in `extension.json`): install it from a
build.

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
- One command is allowed in advance, `pdo ext room show`, for the shared screen to come. Claude asks
  for any other.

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

## Develop

The words are in [CONTEXT.md](CONTEXT.md). `src/session.rs` holds the rooms, `src/harness.rs` the
harness, `src/sound/` the virtual microphone and speaker, `src/http.rs` the API of the page
(`/ext/room/v1`); `ui/` holds the page, with the list (`RoomList.tsx`), the centre
(`SharedScreen.tsx`) and Claude's pane (`ClaudePane.tsx`) apart.

```sh
make lint && make test && make build
```

The tests of the sound need `pulseaudio`, `libasound2-plugins` and `alsa-utils`; without them, those
that hear real sound are skipped (never in CI). `ROOM_TEST_PIPEWIRE=1` also runs them on the PipeWire
of the machine: use a container, they add and remove devices.
