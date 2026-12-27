use serde_json::json;

use crate::mcp::ToolDef;
use crate::tools::CommonArgs;

pub fn tools() -> Vec<ToolDef> {
    vec![
        ToolDef::new(
            "get_tracks",
            "get_tracks",
            "List every track (regular, return and master) with its index, name, colour, type, \
             mixer levels, sends and arm, mute and solo state. Use it to find the `track_index` \
             other tools need. `get_session_info` is cheaper when names are enough, and \
             `get_track_info` also covers one track's clips.",
        )
        .read_only()
        .opt_bool("include_devices", "Include each track's device chain.")
        .default(json!(true))
        .opt_bool("include_clips", "Include a summary of each track's Session clips.")
        .default(json!(false)),

        ToolDef::new(
            "get_track_info",
            "get_track_info",
            "Read one track in full: mixer levels and sends, devices, Session clip slots and \
             Arrangement clips, with the indices needed to address them. Use `get_tracks` to \
             compare all tracks, `get_track_routing` for inputs and outputs, and \
             `get_device_parameters` for a device's settings.",
        )
        .read_only()
        .track_ref(),

        ToolDef::new(
            "create_midi_track",
            "create_midi_track",
            "Add a MIDI track, for instruments and MIDI clips. Inserting it anywhere but the end \
             raises the index of every track after it, so re-read `get_tracks` before reusing old \
             indices. It makes no sound until you add an instrument with `load_device`. Use \
             `create_audio_track` for samples and recordings.",
        )
        .opt_int("index", "Where to insert it. -1 appends to the end.")
        .default(json!(-1)),

        ToolDef::new(
            "create_audio_track",
            "create_audio_track",
            "Add an audio track, for samples, stems and recordings. Inserting it anywhere but the \
             end raises the index of every track after it, so re-read `get_tracks` before reusing \
             old indices. Put a file on it with `create_audio_clip`. Use `create_midi_track` for \
             instruments.",
        )
        .opt_int("index", "Where to insert it. -1 appends to the end.")
        .default(json!(-1)),

        ToolDef::new(
            "create_return_track",
            "create_return_track",
            "Add a return track after the existing ones, for effects such as reverb and delay \
             shared across tracks. Every track gains a send to it: put an effect on it with \
             `load_device` (`track_type: \"return\"`), then feed it with `set_track_send`.",
        ),

        ToolDef::new(
            "delete_track",
            "delete_track",
            "Delete a regular or return track with all its clips and devices. The tracks after it \
             move down one index, so re-read `get_tracks` before deleting another. The master track \
             cannot be deleted. To silence a track and keep it, mute it with `set_track_mixer`.",
        )
        .destructive()
        .track_ref(),

        ToolDef::new(
            "duplicate_track",
            "duplicate_track",
            "Copy a regular track with its devices and clips, inserting the copy to its right and \
             raising the index of every track after it. Return and master tracks cannot be \
             duplicated. To copy a single clip use `duplicate_clip`.",
        )
        .track_ref(),

        ToolDef::new(
            "set_track_name",
            "set_track_name",
            "Rename a track and get back its old and new names. The index stays the same, but from \
             then on `expect_track_name` must be given the new name. Clip names are separate \
             (`set_clip_properties`), and a track's colour is set with `set_track_mixer`.",
        )
        .track_ref()
        .text("name", "New track name."),

        ToolDef::new(
            "set_track_mixer",
            "set_track_mixer",
            "Change any combination of a track's volume, pan, mute, solo, arm, monitoring, colour \
             and crossfader side in one call. Omit anything you do not want to touch, and give \
             `volume` or `volume_db`, not both. The reply shows the level as Live displays it. \
             Sends are set with `set_track_send`.",
        )
        .track_ref()
        .opt_num(
            "volume",
            "Fader position from 0.0 to 1.0, not decibels. 0.85 is unity (0 dB), 1.0 is +6 dB.",
        )
        .opt_num(
            "volume_db",
            "Fader in decibels instead of `volume`, e.g. -6. Found with Live's own display, \
             so it lands on what the fader shows.",
        )
        .opt_num("panning", "-1.0 hard left, 0.0 centre, 1.0 hard right.")
        .opt_bool("mute", "Mute the track.")
        .opt_bool("solo", "Solo the track.")
        .opt_bool("arm", "Arm the track for recording. Return and master tracks cannot be armed.")
        .opt_int("color", "Colour as 0xRRGGBB, e.g. 65280 for green.")
        .opt_bool("folded", "For a group track, whether it is collapsed.")
        .opt_text("crossfade_assign", "Crossfader assignment.")
        .choices(&["a", "none", "b"])
        .opt_text("monitoring_state", "Input monitoring mode.")
        .choices(&["in", "auto", "off"]),

        ToolDef::new(
            "set_track_send",
            "set_track_send",
            "Set how much of one track feeds a return track, such as a shared reverb. Give `value` \
             or `value_db`; decibels are matched against Live's own display, and the reply shows \
             the level reached. A send exists only if its return track does: add one with \
             `create_return_track`.",
        )
        .track_ref()
        .int("send_index", "0-based index of the return track: 0 is Send A, 1 is Send B.")
        .opt_num("value", "Send amount from 0.0 (off) to 1.0.")
        .opt_num("value_db", "Send level in decibels instead of `value`, e.g. -12."),

        ToolDef::new(
            "get_track_routing",
            "get_track_routing",
            "Read a track's input and output routing, together with every routing type and \
             channel Live will accept for it. Call this before `set_track_routing`. The valid \
             names depend on the set's tracks and the machine's audio and MIDI hardware.",
        )
        .read_only()
        .track_ref(),

        ToolDef::new(
            "set_track_routing",
            "set_track_routing",
            "Point a track's input or output somewhere else: feeding a track into another \
             track, picking a hardware input, or choosing a MIDI channel. Names must match \
             those reported by `get_track_routing` exactly.",
        )
        .track_ref()
        .opt_text("input_type", "Input source, e.g. \"Ext. In\", \"Resampling\", or a track name.")
        .opt_text("input_channel", "Channel within the input source, e.g. \"1/2\" or \"Ch. 1\".")
        .opt_text("output_type", "Output destination, e.g. \"Master\", \"Ext. Out\", or a track name.")
        .opt_text("output_channel", "Channel within the output destination."),
    ]
}
