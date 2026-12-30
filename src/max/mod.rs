//! Building Max for Live devices.
//!
//! The Remote Script cannot see inside a Max device, so this talks to Hyperion
//! instead: a device that holds an adapter able to edit the patch it sits in.

pub mod amxd;
pub mod client;
pub mod reference;

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde_json::{Value, json};

pub use amxd::Kind;

pub const ADAPTER: &str = include_str!("../../max_device/hyperion.js");
pub const SOCKET_SCRIPT: &str = include_str!("../../max_device/hyperion-node.js");

/// Where the Hyperion devices go, inside the User Library.
pub const FOLDER: &str = "Hyperion";

/// The version declared by the bundled adapter.
pub fn adapter_version() -> &'static str {
    ADAPTER
        .lines()
        .find_map(|line| line.strip_prefix("const VERSION = \"")?.split('"').next())
        .expect("hyperion.js declares VERSION")
}

pub fn device_name(kind: Kind) -> &'static str {
    match kind {
        Kind::AudioEffect => "Hyperion Audio Effect",
        Kind::Instrument => "Hyperion Instrument",
        Kind::MidiEffect => "Hyperion MIDI Effect",
    }
}

/// The empty device a patch is built in.
fn hyperion_device(kind: Kind) -> Vec<u8> {
    let (mut objects, mut connections) = match kind {
        Kind::AudioEffect => (
            vec![
                json!({ "id": "audio_in", "text": "plugin~", "x": 40, "y": 40, "width": 60, "height": 22 }),
                json!({ "id": "audio_out", "text": "plugout~", "x": 40, "y": 560, "width": 60, "height": 22 }),
            ],
            vec![json!(["audio_in", 0, "audio_out", 0]), json!(["audio_in", 1, "audio_out", 1])],
        ),
        Kind::Instrument => (
            vec![
                json!({ "id": "midi_in", "text": "midiin", "x": 40, "y": 40, "width": 60, "height": 22 }),
                json!({ "id": "audio_out", "text": "plugout~", "x": 40, "y": 560, "width": 60, "height": 22 }),
            ],
            vec![],
        ),
        Kind::MidiEffect => (
            vec![
                json!({ "id": "midi_in", "text": "midiin", "x": 40, "y": 40, "width": 60, "height": 22 }),
                json!({ "id": "midi_out", "text": "midiout", "x": 40, "y": 560, "width": 60, "height": 22 }),
            ],
            vec![json!(["midi_in", 0, "midi_out", 0])],
        ),
    };
    objects.push(json!({ "id": "hyp_socket", "text": "node.script hyperion-node.js @autostart 1 @watch 0",
                         "x": 40, "y": 700, "width": 320, "height": 22 }));
    objects.push(json!({ "id": "hyp_adapter", "text": "v8 hyperion.js",
                         "x": 40, "y": 740, "width": 120, "height": 22 }));
    connections.push(json!(["hyp_socket", 0, "hyp_adapter", 0]));
    connections.push(json!(["hyp_adapter", 0, "hyp_socket", 0]));
    amxd::write(kind, &json!({ "objects": objects, "connections": connections }))
}

/// Write the Hyperion devices and the scripts they load into the User Library.
pub fn install(user_library: &Path) -> Result<PathBuf> {
    let dir = user_library.join(FOLDER);
    std::fs::create_dir_all(&dir).with_context(|| format!("could not create {}", dir.display()))?;
    let mut files = vec![
        ("hyperion.js".to_string(), ADAPTER.as_bytes().to_vec()),
        ("hyperion-node.js".to_string(), SOCKET_SCRIPT.as_bytes().to_vec()),
    ];
    for kind in Kind::ALL {
        files.push((format!("{}.amxd", device_name(kind)), hyperion_device(kind)));
    }
    for (name, bytes) in files {
        let path = dir.join(name);
        std::fs::write(&path, bytes).with_context(|| format!("could not write {}", path.display()))?;
    }
    Ok(dir)
}

/// Save a patch read from Hyperion as a device of its own.
pub fn export(
    user_library: &Path,
    kind: Kind,
    name: &str,
    overwrite: bool,
    patch: &Value,
) -> Result<PathBuf, String> {
    let name = name.trim().trim_end_matches(".amxd");
    if name.is_empty() || name.starts_with('.') || name.contains(['/', '\\', ':']) {
        return Err("`name` must be a plain file name".to_string());
    }
    let dir = kind.preset_folder().iter().fold(user_library.join("Presets"), |dir, part| dir.join(part));
    let path = dir.join(format!("{name}.amxd"));
    if path.exists() && !overwrite {
        return Err(format!("{} already exists; pass `overwrite: true` to replace it", path.display()));
    }
    std::fs::create_dir_all(&dir)
        .and_then(|()| std::fs::write(&path, amxd::write(kind, patch)))
        .map_err(|e| format!("could not write {}: {e}", path.display()))?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installs_three_devices_beside_their_scripts() {
        let library = std::env::temp_dir().join(format!("empedokles-max-install-{}", std::process::id()));
        let dir = install(&library).unwrap();
        for file in [
            "hyperion.js",
            "hyperion-node.js",
            "Hyperion Audio Effect.amxd",
            "Hyperion Instrument.amxd",
            "Hyperion MIDI Effect.amxd",
        ] {
            assert!(dir.join(file).is_file(), "{file}");
        }
        std::fs::remove_dir_all(&library).ok();
    }

    #[test]
    fn export_refuses_to_replace_a_device_unless_told_to() {
        let library = std::env::temp_dir().join(format!("empedokles-max-export-{}", std::process::id()));
        let patch = json!({ "objects": [], "connections": [] });
        let save = |name: &str, overwrite| export(&library, Kind::MidiEffect, name, overwrite, &patch);

        let path = save("Echo", false).unwrap();
        assert!(path.ends_with("Presets/MIDI Effects/Max MIDI Effect/Echo.amxd"));
        assert!(save("Echo.amxd", false).unwrap_err().contains("already exists"));
        assert_eq!(save("Echo", true).unwrap(), path);
        assert!(save("../Echo", false).is_err());
        std::fs::remove_dir_all(&library).ok();
    }

    #[test]
    fn the_adapter_declares_a_version() {
        assert_eq!(adapter_version().split('.').count(), 3);
    }
}
