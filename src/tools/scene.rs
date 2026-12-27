use serde_json::json;

use crate::mcp::ToolDef;

pub fn tools() -> Vec<ToolDef> {
    vec![
        ToolDef::new(
            "get_scenes",
            "get_scenes",
            "List every scene with its name, colour, and per-scene tempo and time signature \
             where those are enabled.",
        )
        .read_only(),

        ToolDef::new(
            "create_scene",
            "create_scene",
            "Insert an empty scene, a new row of clip slots across every track. Scenes below it \
             move down, and their clip slot indices with them. Use `duplicate_scene` to start from \
             an existing row, or `capture_and_insert_scene` to keep what is playing now.",
        )
        .opt_int("index", "Where to insert it. -1 appends to the end.")
        .default(json!(-1)),

        ToolDef::new(
            "delete_scene",
            "delete_scene",
            "Delete a scene and the clips in it on every track. Scenes below it move up one index, \
             so re-read `get_scenes` before deleting another. Use `delete_clip` to empty one slot \
             and keep the row.",
        )
        .destructive()
        .int("index", "0-based scene index."),

        ToolDef::new(
            "duplicate_scene",
            "duplicate_scene",
            "Copy a scene with all its clips and insert the copy directly below, moving later \
             scenes down one index. The usual way to build a variation of a section. Use \
             `duplicate_clip` to copy a single clip, or `create_scene` for an empty row.",
        )
        .int("index", "0-based scene index."),

        ToolDef::new(
            "capture_and_insert_scene",
            "capture_and_insert_scene",
            "Capture whatever is currently playing into a new scene below the selected one, as \
             Live's Capture and Insert Scene does. The fastest way to commit a good-sounding \
             combination of clips.",
        ),

        ToolDef::new(
            "fire_scene",
            "fire_scene",
            "Launch a scene: every clip in it starts together at the next launch quantization \
             point, along with the transport if it was stopped. A tempo or time signature enabled \
             on the scene is applied to the set. Use `fire_clip` to change one track and leave the \
             others playing.",
        )
        .int("index", "0-based scene index."),

        ToolDef::new(
            "set_scene_properties",
            "set_scene_properties",
            "Rename or recolour a scene, or give it its own tempo and time signature. Those two \
             apply only when the scene is launched and only while their `is_..._enabled` switch is \
             on. Omit anything you do not want to change. For the set's current tempo use \
             `set_tempo`.",
        )
        .int("index", "0-based scene index.")
        .opt_text("name", "New scene name. An empty string clears it.")
        .opt_int("color", "Colour as 0xRRGGBB, e.g. 16711680 for red.")
        .opt_num("tempo", "Tempo this scene switches the set to, in BPM.")
        .opt_bool("is_tempo_enabled", "Whether the scene applies its tempo when launched.")
        .opt_int("time_signature_numerator", "Beats per bar for this scene.")
        .opt_int("time_signature_denominator", "Beat unit for this scene: 1, 2, 4, 8, 16, 32 or 64.")
        .opt_bool("is_time_signature_enabled", "Whether the scene applies its time signature when launched."),
    ]
}
