use serde_json::json;

use crate::mcp::ToolDef;

pub const DEVICES: &str = "__local_max_devices";
pub const READ: &str = "__local_max_read";
pub const BUILD: &str = "__local_max_build";
pub const EDIT: &str = "__local_max_edit";
pub const SEND: &str = "__local_max_send";
pub const EXPORT: &str = "__local_max_export";
pub const IMPORT: &str = "__local_max_import";
pub const REFERENCE: &str = "__local_max_object_reference";

fn in_device(def: ToolDef) -> ToolDef {
    def.opt_text(
        "device",
        "Which Hyperion device, by its track's name or its port. Only needed when several are running.",
    )
}

fn in_patcher(def: ToolDef) -> ToolDef {
    in_device(def).opt_text(
        "patcher",
        "Work inside a subpatcher instead of the top level, by the id of its box. Nest with slashes: \
         \"voice/filter\".",
    )
}

pub fn tools() -> Vec<ToolDef> {
    vec![
        ToolDef::new(
            "max_devices",
            DEVICES,
            "List the running Hyperion devices: the Max for Live devices empedokles can build patches in. \
             Each has a track, a kind (audio_effect, instrument or midi_effect) and a port. To start one, \
             load it from \"user_library/Hyperion\" with `load_device`. When the user opens the Max editor, \
             the device restarts empty, and the copy holding the patch is listed as `detached`: save that \
             with `max_export`, passing its port as `device`, then `max_import` it into the new one.",
        )
        .read_only(),

        in_patcher(ToolDef::new(
            "max_read",
            READ,
            "Read the Max patch inside a Hyperion device: every object with its id, text and position, \
             every connection as [from, outlet, to, inlet], and the contents of subpatchers. Includes \
             anything the user added by hand.",
        ))
        .read_only()
        .opt_bool("attributes", "Include changed attributes and Live parameter settings.")
        .default(json!(false))
        .opt_bool(
            "values",
            "Include each object's current value. To check a signal, connect it to `peakamp~ 50` and a \
             flonum, then read the flonum.",
        )
        .default(json!(false)),

        in_patcher(ToolDef::new(
            "max_build",
            BUILD,
            "Add objects and connections to the Max patch inside a Hyperion device. They take effect at \
             once, so a connection to `audio_out` is heard. Give the whole graph in one call; objects \
             without a position are laid out for you. Anything Max refuses is listed in `failed`. The \
             device starts with `audio_in` (plugin~) wired straight to `audio_out` (plugout~), or \
             `midi_in` and `audio_out` for an instrument, or `midi_in` wired to `midi_out` for a MIDI \
             effect; use `max_edit` to disconnect that. Look objects up with `max_object_reference` when \
             unsure of an inlet or outlet. The result lives only in the running device until you save it \
             with `max_export`.",
        ))
        .max_objects(
            "objects",
            "Objects to make. Live parameters such as live.dial can be automated only once exported.",
        )
        .opt_max_connections(
            "connections",
            "Patch cords between new or existing objects, as [from id, outlet, to id, inlet], 0-based.",
        ),

        in_patcher(ToolDef::new(
            "max_edit",
            EDIT,
            "Change what is already in the Max patch inside a Hyperion device: remove objects, disconnect \
             and connect cords, and change an object's text, position, attributes or Live parameter. \
             Applied in the order remove, disconnect, change, connect. An object given new text keeps its \
             id and cords but loses its state. Whatever could not be done is listed in `failed`.",
        ))
        .destructive()
        .opt_bool("clear", "First remove everything except the device's own inputs and outputs.")
        .default(json!(false))
        .opt_str_list("remove", "Ids of objects to remove, with their cords.")
        .opt_max_connections("disconnect", "Cords to remove, as [from id, outlet, to id, inlet].")
        .opt_max_changes("change", "Objects to change. Only the fields given are touched.")
        .opt_max_connections("connect", "Cords to add, as [from id, outlet, to id, inlet]."),

        in_patcher(ToolDef::new(
            "max_send",
            SEND,
            "Send a message to one object in the Max patch, as if through its left inlet, and return its \
             value if it has one. Use it to turn a dial, press a button or test a patch.",
        ))
        .text("id", "The object's id.")
        .any("message", "A number, a word such as \"bang\", or a list such as [\"set\", 1, 2]."),

        in_device(ToolDef::new(
            "max_export",
            EXPORT,
            "Save the patch inside a Hyperion device as a normal Max for Live device in the User Library, \
             without Hyperion's own objects. Find it with `search_browser` after a few seconds and load it \
             with `load_device`. Objects shown in Live need the attributes `presentation: 1` and \
             `presentation_rect: [x, y, width, height]`, within a height of 169. Contents held outside the \
             patch, such as coll data, samples and script files, are not included.",
        ))
        .text("name", "Name of the new device, without the extension.")
        .opt_bool("overwrite", "Replace a device of the same name.")
        .default(json!(false)),

        in_device(ToolDef::new(
            "max_import",
            IMPORT,
            "Open a saved Max for Live device in a running Hyperion device of the same kind, to keep working on it. \
             Replaces everything in that device. Made for devices saved by `max_export`; one made elsewhere \
             may lose embedded files, presets or modulation settings, so never export over the original.",
        ))
        .destructive()
        .text("path", "Path to the .amxd file."),

        ToolDef::new(
            "max_object_reference",
            REFERENCE,
            "Look up a Max object in the documentation that comes with Live: its arguments, inlets, \
             outlets, messages and attributes. Check here before using an object you are not sure of. \
             Works with Live closed.",
        )
        .read_only()
        .opt_text("name", "The object, e.g. \"cycle~\", \"live.dial\", \"trigger\".")
        .opt_text("query", "Or search names and summaries, e.g. \"lowpass filter\"."),
    ]
}
