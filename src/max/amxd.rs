//! Reading and writing `.amxd` files.
//!
//! A device is a small binary header followed by the patcher as JSON. Patches
//! are exchanged with Hyperion in a flatter shape: each object has an `id`, the
//! `text` you would type to make it, a position, and optionally `attributes`,
//! a Live `parameter` and a nested `patch`; each connection is
//! `[from, outlet, to, inlet]`.

use serde_json::{Map, Value, json};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    AudioEffect,
    Instrument,
    MidiEffect,
}

impl Kind {
    pub const ALL: [Self; 3] = [Self::AudioEffect, Self::Instrument, Self::MidiEffect];

    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "audio_effect" => Some(Self::AudioEffect),
            "instrument" => Some(Self::Instrument),
            "midi_effect" => Some(Self::MidiEffect),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::AudioEffect => "audio_effect",
            Self::Instrument => "instrument",
            Self::MidiEffect => "midi_effect",
        }
    }

    fn code(self) -> [u8; 4] {
        match self {
            Self::AudioEffect => *b"aaaa",
            Self::Instrument => *b"iiii",
            Self::MidiEffect => *b"mmmm",
        }
    }

    pub fn preset_folder(self) -> [&'static str; 2] {
        match self {
            Self::AudioEffect => ["Audio Effects", "Max Audio Effect"],
            Self::Instrument => ["Instruments", "Max Instrument"],
            Self::MidiEffect => ["MIDI Effects", "Max MIDI Effect"],
        }
    }
}

/// Box keys that hold structure, not attributes a person would set.
const STRUCTURAL: &[&str] = &[
    "id", "maxclass", "numinlets", "numoutlets", "outlettype", "patching_rect", "parameter_enable",
    "saved_attribute_attributes", "saved_object_attributes", "varname", "patcher", "patcher_text",
];

/// UI objects whose text is their contents.
const WITH_CONTENT: &[&str] = &["message", "comment", "live.comment"];

/// Parameter fields whose file name is not simply `parameter_<field>`.
const RANGE_MIN: &str = "parameter_mmin";
const RANGE_MAX: &str = "parameter_mmax";
const ENUM: &str = "parameter_enum";
/// `_parameter_type` of a menu or toggle, whose range is a list of names.
const TYPE_ENUM: u64 = 2;

pub fn write(kind: Kind, patch: &Value) -> Vec<u8> {
    let mut patcher = patcher(patch, "box");
    let presented = patch["objects"].as_array().into_iter().flatten().any(|o| {
        o.pointer("/attributes/presentation").and_then(Value::as_f64).is_some_and(|v| v != 0.0)
    });
    patcher.insert("openinpresentation".into(), json!(u8::from(presented)));
    patcher.insert("openrect".into(), json!([0.0, 0.0, 0.0, 169.0]));
    patcher.insert("devicewidth".into(), json!(0.0));
    patcher.insert("dependency_cache".into(), json!([]));
    patcher.insert("latency".into(), json!(0));
    patcher.insert("autosave".into(), json!(0));
    // Max does not check that these exist: without `searchpath` it follows a
    // null pointer and takes Live down. Keep every key Live's own blank
    // devices have (App-Resources/Misc/Max Devices).
    patcher.insert(
        "project".into(),
        json!({
            "version": 1,
            "creationdate": 3590052493u32,
            "modificationdate": 3590052493u32,
            "viewrect": [0.0, 0.0, 300.0, 500.0],
            "autoorganize": 1,
            "hideprojectwindow": 1,
            "showdependencies": 1,
            "autolocalize": 0,
            "contents": { "patchers": {} },
            "layout": {},
            "searchpath": {},
            "detailsvisible": 0,
            "amxdtype": u32::from_be_bytes(kind.code()),
            "readonly": 0,
            "devpathtype": 0,
            "devpath": ".",
            "sortmode": 0,
            "viewmode": 0,
        }),
    );

    let mut body = serde_json::to_vec_pretty(&json!({ "patcher": patcher })).expect("JSON values serialise");
    body.extend(b"\n\0");

    let mut file = Vec::with_capacity(body.len() + 32);
    file.extend(b"ampf");
    file.extend(4u32.to_le_bytes());
    file.extend(kind.code());
    file.extend(b"meta");
    file.extend(4u32.to_le_bytes());
    file.extend(0u32.to_le_bytes());
    file.extend(b"ptch");
    file.extend(u32::try_from(body.len()).expect("a device is far below 4 GB").to_le_bytes());
    file.extend(body);
    file
}

/// Read a device back into the flat shape, dropping Hyperion's own objects.
pub fn read(bytes: &[u8]) -> Result<(Kind, Value), String> {
    let code = bytes.get(8..12).filter(|_| bytes.starts_with(b"ampf"));
    let kind = Kind::ALL
        .into_iter()
        .find(|k| code == Some(&k.code()))
        .ok_or("this is not an audio effect, instrument or MIDI effect made with Max for Live")?;
    // A frozen device has a second header here, then the same JSON.
    let start = bytes.iter().position(|b| *b == b'{').ok_or("the device holds no patcher")?;
    let document: Value = serde_json::Deserializer::from_slice(&bytes[start..])
        .into_iter()
        .next()
        .ok_or("the device holds no patcher")?
        .map_err(|e| format!("could not read the patcher: {e}"))?;
    Ok((kind, flatten(&document["patcher"])))
}

fn patcher(patch: &Value, namespace: &str) -> Map<String, Value> {
    let items = |key: &str| patch[key].as_array().cloned().unwrap_or_default();
    let boxes: Vec<Value> = items("objects").iter().map(|o| json!({ "box": object_box(o) })).collect();
    let lines: Vec<Value> = items("connections")
        .iter()
        .map(|c| json!({ "patchline": { "source": [c[0], c[1]], "destination": [c[2], c[3]] } }))
        .collect();
    let document = json!({
        "fileversion": 1,
        "appversion": { "major": 9, "minor": 0, "revision": 0, "architecture": "x64", "modernui": 1 },
        "classnamespace": namespace,
        "rect": [80.0, 100.0, 1000.0, 700.0],
        "bglocked": 0,
        "openinpresentation": 0,
        "default_fontsize": 10.0,
        "default_fontface": 0,
        "default_fontname": "Arial Bold",
        "gridonopen": 1,
        "gridsize": [8.0, 8.0],
        "gridsnaponopen": 1,
        "objectsnaponopen": 1,
        "statusbarvisible": 2,
        "toolbarvisible": 1,
        "lefttoolbarpinned": 0,
        "toptoolbarpinned": 0,
        "righttoolbarpinned": 0,
        "bottomtoolbarpinned": 0,
        "toolbars_unpinned_last_save": 0,
        "tallnewobj": 0,
        "boxanimatetime": 500,
        "enablehscroll": 1,
        "enablevscroll": 1,
        "description": "",
        "digest": "",
        "tags": "",
        "style": "",
        "subpatcher_template": "",
        "boxes": boxes,
        "lines": lines,
    });
    match document {
        Value::Object(map) => map,
        _ => unreachable!("json! built an object"),
    }
}

fn object_box(object: &Value) -> Map<String, Value> {
    let mut out = Map::new();
    let text = object["text"].as_str().unwrap_or_default().trim();
    let (first, rest) = text.split_once(char::is_whitespace).unwrap_or((text, ""));
    let rest = rest.trim_start();

    for (name, value) in object["attributes"].as_object().into_iter().flatten() {
        out.insert(name.clone(), value.clone());
    }
    out.insert("id".into(), object["id"].clone());
    out.insert("varname".into(), object["id"].clone());
    let number = |key: &str, default: f64| object[key].as_f64().unwrap_or(default);
    out.insert(
        "patching_rect".into(),
        json!([number("x", 0.0), number("y", 0.0), number("width", 100.0), number("height", 22.0)]),
    );

    if WITH_CONTENT.contains(&first) {
        out.insert("maxclass".into(), json!(first));
        out.insert("text".into(), json!(rest));
    } else if is_ui(first) {
        out.insert("maxclass".into(), json!(first));
    } else {
        out.insert("maxclass".into(), json!("newobj"));
        out.insert("text".into(), json!(text));
    }

    if let Some(parameter) = object["parameter"].as_object() {
        out.insert("parameter_enable".into(), json!(1));
        out.insert("saved_attribute_attributes".into(), json!({ "valueof": saved_parameter(parameter) }));
    }
    if object["patch"].is_object() {
        let namespace = if first.starts_with("gen") { "dsp.gen" } else { "box" };
        out.insert("patcher".into(), Value::Object(patcher(&object["patch"], namespace)));
    }
    out
}

/// UI objects are stored under their own class; everything else is a `newobj`
/// with text. Max will not load one stored the other way round.
fn is_ui(class: &str) -> bool {
    const UI: &[&str] = &[
        "attrui", "bpatcher", "button", "codebox", "dial", "dropfile", "ezadc~", "ezdac~", "filtergraph~",
        "flonum", "fpic", "function", "gain~", "gswitch", "gswitch2", "hint", "incdec", "itable", "jit.cellblock",
        "jit.fpsgui", "jit.pwindow", "jsui", "jweb", "kslider", "led", "levelmeter~", "matrixctrl", "meter~",
        "multislider", "nodes", "nslider", "number", "number~", "panel", "pictctrl", "pictslider", "playbar",
        "plot~", "preset", "radiogroup", "rslider", "scope~", "slider", "spectroscope~", "swatch", "tab",
        "textbutton", "textedit", "toggle", "ubutton", "umenu", "v8.codebox", "v8ui", "waveform~", "zplane~",
        "live.adsrui", "live.arrows", "live.button", "live.dial", "live.drop", "live.gain~",
        "live.grid", "live.line", "live.menu", "live.meter~", "live.numbox", "live.scope~", "live.slider",
        "live.step", "live.tab", "live.text", "live.toggle",
    ];
    UI.contains(&class)
}

fn saved_parameter(parameter: &Map<String, Value>) -> Map<String, Value> {
    let mut saved = Map::new();
    let is_enum = parameter.get("type").and_then(Value::as_u64) == Some(TYPE_ENUM);
    for (field, value) in parameter {
        match (field.as_str(), value.as_array()) {
            ("range", _) if is_enum => {
                saved.insert(ENUM.into(), value.clone());
            }
            ("range", Some(range)) if range.len() == 2 => {
                saved.insert(RANGE_MIN.into(), range[0].clone());
                saved.insert(RANGE_MAX.into(), range[1].clone());
            }
            ("initial", None) => {
                saved.insert("parameter_initial".into(), json!([value]));
            }
            _ => {
                saved.insert(format!("parameter_{field}"), value.clone());
            }
        }
    }
    saved
}

fn read_parameter(saved: &Map<String, Value>) -> Map<String, Value> {
    let mut parameter = Map::new();
    for (key, value) in saved {
        match key.as_str() {
            RANGE_MIN | RANGE_MAX => {}
            ENUM => {
                parameter.insert("range".into(), value.clone());
            }
            _ => {
                if let Some(field) = key.strip_prefix("parameter_") {
                    parameter.insert(field.to_string(), value.clone());
                }
            }
        }
    }
    // Max omits whichever end of the range is at its default, 0 or 127.
    if !parameter.contains_key("range") && (saved.contains_key(RANGE_MIN) || saved.contains_key(RANGE_MAX)) {
        let end = |key: &str, default: f64| saved.get(key).cloned().unwrap_or(json!(default));
        parameter.insert("range".into(), json!([end(RANGE_MIN, 0.0), end(RANGE_MAX, 127.0)]));
    }
    // These need Live 12's modulation settings, which Hyperion does not set.
    parameter.retain(|field, _| field != "modmin" && field != "modmax");
    parameter
}

fn flatten(patcher: &Value) -> Value {
    let boxes: Vec<&Map<String, Value>> = patcher["boxes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|b| b["box"].as_object())
        .collect();

    // The file links boxes by `id`; the running patch knows them by `varname`.
    let mut ids: Vec<(String, String)> = Vec::new();
    for b in &boxes {
        let file_id = b.get("id").and_then(Value::as_str).unwrap_or_default();
        let name = b.get("varname").and_then(Value::as_str).unwrap_or(file_id).replace('/', "-");
        if name.starts_with("hyp_") {
            continue;
        }
        let taken = |n: &str| ids.iter().any(|(_, used)| used == n);
        let mut unique = name.clone();
        let mut n = 2;
        while taken(&unique) {
            unique = format!("{name}-{n}");
            n += 1;
        }
        ids.push((file_id.to_string(), unique));
    }
    let id_of = |file_id: &Value| {
        let file_id = file_id.as_str()?;
        ids.iter().find(|(f, _)| f == file_id).map(|(_, id)| id.clone())
    };

    let objects: Vec<Value> = boxes
        .iter()
        .filter_map(|b| Some(flat_object(b, id_of(b.get("id")?)?)))
        .collect();
    let connections: Vec<Value> = patcher["lines"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|line| {
            let (from, to) = (&line["patchline"]["source"], &line["patchline"]["destination"]);
            Some(json!([id_of(&from[0])?, from[1], id_of(&to[0])?, to[1]]))
        })
        .collect();
    json!({ "objects": objects, "connections": connections })
}

fn flat_object(b: &Map<String, Value>, id: String) -> Value {
    let class = b.get("maxclass").and_then(Value::as_str).unwrap_or_default();
    let content = b.get("text").and_then(Value::as_str).unwrap_or_default();
    let (text, text_is_content) = match class {
        "newobj" => (content.to_string(), true),
        _ if WITH_CONTENT.contains(&class) => (format!("{class} {content}").trim().to_string(), true),
        _ => (class.to_string(), false),
    };
    let rect = &b.get("patching_rect").cloned().unwrap_or(Value::Null);
    let mut object = json!({
        "id": id, "text": text,
        "x": rect[0], "y": rect[1], "width": rect[2], "height": rect[3],
    });

    let attributes: Map<String, Value> = b
        .iter()
        .filter(|(k, _)| !STRUCTURAL.contains(&k.as_str()) && (*k != "text" || !text_is_content))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    if !attributes.is_empty() {
        object["attributes"] = Value::Object(attributes);
    }
    if let Some(saved) = b.get("saved_attribute_attributes").and_then(|s| s["valueof"].as_object()) {
        object["parameter"] = Value::Object(read_parameter(saved));
    }
    if let Some(inner) = b.get("patcher") {
        object["patch"] = flatten(inner);
    }
    object
}

#[cfg(test)]
mod tests {
    use super::*;

    fn patch() -> Value {
        json!({
            "objects": [
                { "id": "osc", "text": "cycle~ 440", "x": 40.0, "y": 40.0, "width": 90.0, "height": 22.0 },
                { "id": "ramp", "text": "message 1, 0 500", "x": 40.0, "y": 80.0, "width": 60.0, "height": 22.0 },
                { "id": "cutoff", "text": "live.dial", "x": 40.0, "y": 120.0, "width": 41.0, "height": 48.0,
                  "attributes": { "presentation": 1, "presentation_rect": [8.0, 8.0, 41.0, 48.0] },
                  "parameter": { "longname": "Cutoff", "type": 0, "range": [20.0, 20000.0], "initial": [440.0] } },
                { "id": "shape", "text": "live.menu", "x": 90.0, "y": 120.0, "width": 60.0, "height": 15.0,
                  "parameter": { "longname": "Shape", "type": 2, "range": ["Sine", "Saw"] } },
                { "id": "voice", "text": "p voice", "x": 40.0, "y": 200.0, "width": 60.0, "height": 22.0,
                  "patch": { "objects": [
                      { "id": "in", "text": "inlet", "x": 10.0, "y": 10.0, "width": 30.0, "height": 30.0 },
                      { "id": "out", "text": "outlet", "x": 10.0, "y": 90.0, "width": 30.0, "height": 30.0 }
                  ], "connections": [["in", 0, "out", 0]] } }
            ],
            "connections": [["ramp", 0, "osc", 0], ["osc", 0, "voice", 0]]
        })
    }

    #[test]
    fn a_patch_survives_being_written_and_read_back() {
        for kind in Kind::ALL {
            assert_eq!(read(&write(kind, &patch())).unwrap(), (kind, patch()));
        }
    }

    #[test]
    fn the_header_matches_the_devices_live_ships() {
        let file = write(Kind::Instrument, &patch());
        assert_eq!(&file[..32 - 4], b"ampf\x04\0\0\0iiiimeta\x04\0\0\0\0\0\0\0ptch");
        let size = u32::from_le_bytes(file[28..32].try_into().unwrap()) as usize;
        assert_eq!(size, file.len() - 32);
        assert!(file.ends_with(b"}\n\0"));
    }

    #[test]
    fn the_project_block_has_every_key_max_reads_unchecked() {
        let file = write(Kind::AudioEffect, &patch());
        let document: Value = serde_json::from_slice(&file[32..file.len() - 1]).unwrap();
        let project = document["patcher"]["project"].as_object().unwrap();
        for key in ["contents", "layout", "searchpath"] {
            assert!(project[key].is_object(), "`{key}` is missing, which crashes Live");
        }
        assert_eq!(project.len(), 18);
    }

    #[test]
    fn parameters_are_stored_the_way_max_stores_them() {
        let boxes = |i: usize| object_box(&patch()["objects"][i]);
        let dial = &boxes(2)["saved_attribute_attributes"]["valueof"];
        assert_eq!(dial["parameter_mmin"], 20.0);
        assert_eq!(dial["parameter_mmax"], 20000.0);
        assert_eq!(boxes(2)["parameter_enable"], 1);
        assert_eq!(boxes(3)["saved_attribute_attributes"]["valueof"]["parameter_enum"], json!(["Sine", "Saw"]));
    }

    #[test]
    fn a_device_opens_in_presentation_only_if_something_is_presented() {
        let opens = |patch: &Value| {
            let file = write(Kind::AudioEffect, patch);
            let document: Value = serde_json::from_slice(&file[32..file.len() - 1]).unwrap();
            document["patcher"]["openinpresentation"].clone()
        };
        assert_eq!(opens(&patch()), 1);
        assert_eq!(opens(&json!({ "objects": [], "connections": [] })), 0);
    }

    #[test]
    fn hyperions_own_objects_are_dropped_and_repeated_names_kept_apart() {
        let file = write(
            Kind::AudioEffect,
            &json!({ "objects": [{ "id": "hyp_socket", "text": "node.script x" }, { "id": "a", "text": "t b b" }],
                     "connections": [["hyp_socket", 0, "a", 0]] }),
        );
        let (_, read_back) = read(&file).unwrap();
        assert_eq!(read_back["objects"].as_array().unwrap().len(), 1);
        assert_eq!(read_back["connections"], json!([]));

        let twins = json!({ "boxes": [
            { "box": { "id": "obj-1", "maxclass": "newobj", "text": "+ 1", "varname": "x" } },
            { "box": { "id": "obj-2", "maxclass": "newobj", "text": "+ 2", "varname": "x" } },
        ], "lines": [{ "patchline": { "source": ["obj-1", 0], "destination": ["obj-2", 0] } }] });
        assert_eq!(flatten(&twins)["connections"], json!([["x", 0, "x-2", 0]]));
    }

    #[test]
    fn other_files_are_refused() {
        assert!(read(b"RIFF....WAVE").is_err());
        assert!(read(b"").is_err());
    }
}
