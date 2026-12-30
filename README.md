# empedokles

An MCP server for Ableton Live. Ask Claude, Cursor or another MCP client to read
and edit the set you have open: tracks, clips, MIDI notes, devices, automation
and the Arrangement.

[![empedokles on Glama](https://glama.ai/mcp/servers/thomaspmurphy/empedokles/badges/score.svg)](https://glama.ai/mcp/servers/thomaspmurphy/empedokles)

## Install

You need Live 11 or newer. It is tested on Live 12.

**macOS**, in Terminal:

```sh
curl -LsSf https://raw.githubusercontent.com/thomaspmurphy/empedokles/main/install.sh | sh
```

**Windows**, in PowerShell:

```powershell
irm https://raw.githubusercontent.com/thomaspmurphy/empedokles/main/install.ps1 | iex
```

This downloads empedokles, puts its control surface in Live's User Library and
offers to add it to the MCP clients it finds. Then restart Live, open Settings >
Tempo & MIDI, and choose `Empedokles` in a free Control Surface slot. Leave Input
and Output at `None`. `empedokles doctor` checks the connection.

<details>
<summary>Other ways to install</summary>

- **Claude Desktop:** open `empedokles.mcpb` from the
  [latest release](https://github.com/thomaspmurphy/empedokles/releases/latest),
  then ask Claude to install the control surface.
- **Rust:** `cargo install empedokles`, then `empedokles setup`.
- **Claude Code plugin:** install empedokles as above but decline Claude Code,
  then run `/plugin marketplace add thomaspmurphy/empedokles` and
  `/plugin install empedokles@empedokles`. It adds a skill for working in Live.
- **Any other client:** set it to run `empedokles serve`.

</details>

## What it does

It has 107 tools; `empedokles tools` lists them. Besides the basics (tracks,
clips, notes, devices, mixing, routing), it can:

- **Automate:** write, read and clear clip envelopes, and carry them into the
  Arrangement.
- **Arrange:** place MIDI and audio clips on the timeline, record, and use take
  lanes.
- **Analyse:** find the key, the chord in each bar, song sections and parts that
  share a register.
- **Listen:** meter every track over time, find what enters or drops out at a
  beat, and tune a sample to the set's key.
- **Batch:** make many edits in one step.
- **Build Max for Live devices:** patch, test and save new devices from inside Live.

[ableton-mcp](https://github.com/ahujasid/ableton-mcp) is the best-known server
for Live and covers the same basics. As of November 2026 it lacks the list above,
but it can record and analyse Live's output, preview MIDI changes offline and
block kinds of command by policy. The two can run side by side.

Tracks are addressed by index, which shifts when someone inserts a track. Pass
`expect_track_name` and a call fails, before changing anything, if a different
track is there now.

## Building Max for Live devices

This needs Max for Live and Live 12.2 or newer. Setup puts three Hyperion devices
in the User Library's `Hyperion` folder: an audio effect, an instrument and a
MIDI effect. Load one on a track, or ask your client to, and the `max_` tools can
build a patch inside it, listen to what it does, and save it with `max_export` as
a normal device without Hyperion in it.

- The patch is lost when the set closes, so export it. `max_import` opens an
  exported device again.
- To watch a patch being built, open the Max editor first. Opening it later starts
  the device again empty, so export the patch and import it back.
- Dials and menus become Live parameters once the device is exported.
- Files a patch loads, such as samples and scripts, are not exported with it.

The idea of driving Max from inside a patch comes from Julien Bayle's
[max-mcp-server](https://github.com/gluon/max-mcp-server).

## Limitations

- Live only creates automation on Session clips. Write it there, then copy the
  clip to the Arrangement, where Live's API can no longer read or edit it.
- Live cannot move an Arrangement clip. Delete it and place it again.
- If a locator tool says the playhead missed its beat, turn off Snap to Grid.
- `analyze_mix` compares MIDI note ranges, not audio, and `analyze_harmony` can
  name the wrong mode when nothing emphasises the tonic.

<details>
<summary>Configuration</summary>

Set these in the client's `env` block.

| Variable | Default | Meaning |
| --- | --- | --- |
| `EMPEDOKLES_TOOLSETS` | all | Comma-separated groups to expose, e.g. `song,clip,note`. `meta` is always included |
| `EMPEDOKLES_TIMEOUT_MS` | `15000` | Default time allowed per command |
| `EMPEDOKLES_POOL_SIZE` | `4` | Concurrent connections to Live, 1 to 16 |
| `EMPEDOKLES_BROWSER_CACHE_SECS` | `120` | How long browser listings are cached |
| `ABLETON_HOST`, `ABLETON_PORT` | `127.0.0.1`, `9878` | Where the control surface listens |
| `EMPEDOKLES_MAX_REFPAGES` | found in Live | Max's `refpages` folder, for `max_object_reference` |
| `RUST_LOG` | `empedokles=info` | Logging, on stderr |

</details>

<details>
<summary>Development</summary>

```sh
cargo test
python3 remote_script/test_remote_script.py
cargo clippy --all-targets
```

A tool is a row in `src/tools/*.rs` plus a handler in
`remote_script/Empedokles/__init__.py`. `tests/remote_script.rs` fails if you
add only one, or if the two disagree on the script version. The `max_` tools use
`max_device/hyperion.js` instead, checked by `tests/max.rs`. Try changes to
`src/max/amxd.rs` in an empty set: Live crashes on a malformed device.

To release, set the version in `Cargo.toml` and push a matching `v*` tag.

</details>

Named after Hölderlin's *Der Tod des Empedokles*. MIT licensed.

`mcp-name: io.github.thomaspmurphy/empedokles`
