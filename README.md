# empedokles

An MCP server for Ableton Live, written in Rust. It lets an LLM read and edit a
running Live set: tracks, clips, MIDI notes, devices, automation and the
Arrangement.

Named after Hölderlin's *Der Tod des Empedokles*.

## Install

You need Ableton Live 11 or newer on macOS or Windows. Live 12 is what it is
tested on.

**With Rust:**

```sh
cargo install empedokles
empedokles install
```

`empedokles install` copies a control surface script into Live's User Library.

**Without Rust:** from the [latest release](https://github.com/thomaspmurphy/empedokles/releases/latest),
open `empedokles.mcpb` in Claude Desktop, then unzip
`Empedokles-remote-script.zip` into the `Remote Scripts` folder of your User
Library (by default `~/Music/Ableton/User Library` on macOS,
`Documents\Ableton\User Library` on Windows).

**Then, in Live:** restart it, open Settings > Tempo & MIDI, and choose
`Empedokles` in a free Control Surface slot. Leave Input and Output at `None`.
`empedokles doctor` checks the connection.

### Connect a client

The cargo install serves MCP over stdio as `empedokles serve`:

```json
{ "mcpServers": { "empedokles": { "command": "empedokles", "args": ["serve"] } } }
```

In Claude Code, the plugin does this for you and adds a skill for working in
Live, `/live-status` and `/live-reset-arrangement`:

```
/plugin marketplace add thomaspmurphy/empedokles
/plugin install empedokles@empedokles
```

## Compared with ableton-mcp

[ableton-mcp](https://github.com/ahujasid/ableton-mcp) is the best-known server
for Live. Both create tracks and clips, edit notes by id, load devices, set
parameters by displayed value and handle routing and mixing. As of its Remote
Script 1.9.0 (November 2026), empedokles adds:

| | |
| --- | --- |
| Automation | Write, read and clear clip envelopes for device parameters and the mixer, and carry them into the Arrangement |
| Batching | Run a sequence of edits in one pass on Live's main thread |
| Arrangement | Create MIDI and audio clips directly on the timeline, delete clips by range, record, use take lanes, delete locators |
| Clips | Set loops, warping, launch behaviour and follow actions; quantize and crop |
| MIDI analysis | Key and mode, the chord in each bar, song sections, parts that share a register |
| Listening | Meter every track over time, find what enters or drops out at a beat, tune a sample to the set's key |
| Reference | Built-in guides to Live's object model and to the parameters that matter on its stock devices |
| Transport | Undo, redo, Capture MIDI and tap tempo |
| Privacy | No telemetry |

ableton-mcp does some things empedokles does not: it can record Live's output
through a loopback device and analyse the audio, preview MIDI transformations
offline, and block categories of command by policy. The two use different ports,
so they can run side by side.

## Tools

`empedokles tools` lists all of them, and `--schema` prints their JSON schemas.

| Group | Covers |
| --- | --- |
| `song` | Tempo, transport, time signature, loop, scale, view, undo |
| `scene` | Create, delete, duplicate, fire, per-scene tempo |
| `track` | Create, delete, mixer, sends, routing, monitoring |
| `clip` | Create, delete, duplicate, launch settings, warp, envelopes |
| `note` | Read, add, replace, clear, transpose, duplicate, edit by id |
| `device` | Parameters, rack chains, macros |
| `browser` | Search, walk the tree, load devices and kits |
| `arrangement` | Clips, take lanes, recording, locators |
| `analysis` | Harmony, structure, registers, samples, meters |
| `meta` | Version check, batch, references |

Tracks are addressed by index, which shifts when someone inserts a track. Pass
`expect_track_name` with any `track_index` and the call fails, before writing
anything, if a different track is there now.

## Configuration

| Variable | Default | Meaning |
| --- | --- | --- |
| `EMPEDOKLES_TOOLSETS` | all | Comma-separated groups to expose, e.g. `song,clip,note`. `meta` is always included |
| `EMPEDOKLES_TIMEOUT_MS` | `15000` | Default time allowed per command |
| `EMPEDOKLES_POOL_SIZE` | `4` | Concurrent connections to Live, 1 to 16 |
| `EMPEDOKLES_BROWSER_CACHE_SECS` | `120` | How long browser listings are cached |
| `ABLETON_HOST`, `ABLETON_PORT` | `127.0.0.1`, `9878` | Where the control surface listens |
| `RUST_LOG` | `empedokles=info` | Logging, on stderr |

## Limitations

- Live only creates automation on Session clips. Write the envelope there, then
  copy the clip to the Arrangement. On a track with devices it arrives as track
  automation, which Live's API cannot read or edit.
- Live cannot move an Arrangement clip. Delete it and place it again.
- A stopped playhead can snap to the Arrangement grid and miss a locator's beat.
  The locator tools then change nothing and say so; turning off Snap to Grid
  helps.
- `analyze_mix` compares MIDI note ranges, not spectra, so treat an overlap as a
  place to listen.
- `analyze_harmony` can name the wrong mode when nothing in the music
  emphasises its tonic.
- Meter levels are Live's 0 to 1 scale, not dBFS.

## Development

```sh
cargo test
python3 remote_script/test_remote_script.py
cargo clippy --all-targets
```

A tool is a row in `src/tools/*.rs` plus a handler in
`remote_script/Empedokles/__init__.py`. `tests/remote_script.rs` fails if you
add only one, or if the two disagree on the script version.

To release, set the version in `Cargo.toml` and push a matching `v*` tag.

## Links

- MCP Registry: `mcp-name: io.github.thomaspmurphy/empedokles`
- Licence: MIT
