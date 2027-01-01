//! Looking up Max objects in the reference pages Live ships with Max.
//!
//! They are read from the user's own installation, so they match the Max they
//! run and nothing of Cycling '74's is redistributed.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use quick_xml::Reader;
use quick_xml::events::Event;
use serde_json::{Map, Value, json};

/// Names people type that have no page of their own.
const SHORT_NAMES: &[(&str, &str)] = &[
    ("t", "trigger"), ("b", "bangbang"), ("sel", "select"), ("r", "receive"), ("s", "send"),
    ("p", "patcher"), ("i", "int"), ("f", "float"), ("r~", "receive~"), ("s~", "send~"),
    ("v", "value"), ("del", "delay"),
];

struct Page {
    name: String,
    digest: String,
    path: PathBuf,
}

pub fn lookup(name: Option<&str>, query: Option<&str>) -> Result<Value, String> {
    let pages = pages()?;
    match (name, query) {
        (Some(name), _) => describe(pages, name.trim()),
        (None, Some(query)) => Ok(search(pages, query)),
        (None, None) => Err("pass `name` or `query`".to_string()),
    }
}

fn pages() -> Result<&'static [Page], String> {
    static PAGES: OnceLock<Vec<Page>> = OnceLock::new();
    if let Some(pages) = PAGES.get() {
        return Ok(pages);
    }
    let dir = refpages_dir().ok_or(
        "could not find Max's reference pages; set EMPEDOKLES_MAX_REFPAGES to the `refpages` folder inside \
         Live's copy of Max",
    )?;
    let found = read_index(&dir);
    if found.is_empty() {
        return Err(format!("{} holds no reference pages", dir.display()));
    }
    Ok(PAGES.get_or_init(|| found))
}

fn refpages_dir() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("EMPEDOKLES_MAX_REFPAGES") {
        return Some(PathBuf::from(dir));
    }
    let (parent, inside) = if cfg!(target_os = "windows") {
        (PathBuf::from(r"C:\ProgramData\Ableton"), "Resources/Max/resources/docs/refpages")
    } else {
        (
            PathBuf::from("/Applications"),
            "Contents/App-Resources/Max/Max.app/Contents/Resources/C74/docs/refpages",
        )
    };
    let mut apps: Vec<PathBuf> = std::fs::read_dir(parent)
        .ok()?
        .flatten()
        .filter(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            name.starts_with("Ableton Live") || name.starts_with("Live ")
        })
        .map(|e| e.path().join(inside))
        .filter(|p| p.is_dir())
        .collect();
    apps.sort();
    apps.pop()
}

fn read_index(dir: &Path) -> Vec<Page> {
    let mut pages = Vec::new();
    for folder in ["max-ref", "msp-ref", "m4l-ref", "jit-ref"] {
        let Ok(entries) = std::fs::read_dir(dir.join(folder)) else {
            continue;
        };
        for path in entries.flatten().map(|e| e.path()) {
            if !path.to_string_lossy().ends_with(".maxref.xml") {
                continue;
            }
            let Some(page) = std::fs::read_to_string(&path).ok().and_then(|xml| parse(&xml)) else {
                continue;
            };
            if let Some(name) = page.attribute("name") {
                pages.push(Page { name: name.to_string(), digest: page.digest(), path });
            }
        }
    }
    pages
}

fn describe(pages: &[Page], name: &str) -> Result<Value, String> {
    let full = SHORT_NAMES.iter().find(|(short, _)| *short == name).map_or(name, |(_, full)| full);
    let Some(page) = pages.iter().find(|p| p.name == full) else {
        let near: Vec<&str> = pages
            .iter()
            .filter(|p| p.name.contains(name) || (p.name.len() > 2 && name.contains(p.name.as_str())))
            .map(|p| p.name.as_str())
            .take(10)
            .collect();
        return Err(format!("no Max object called \"{name}\". Similar names: {}", near.join(", ")));
    };
    let node = std::fs::read_to_string(&page.path)
        .ok()
        .and_then(|xml| parse(&xml))
        .ok_or_else(|| format!("could not read {}", page.path.display()))?;

    let list = |container: &str, fields: &[&str]| -> Vec<Value> {
        node.child(container)
            .into_iter()
            .flat_map(|c| &c.children)
            .map(|item| {
                let mut entry = Map::new();
                for field in fields {
                    if let Some(value) = item.attribute(field).filter(|v| !v.ends_with("_TYPE")) {
                        entry.insert((*field).to_string(), json!(value));
                    }
                }
                let arguments: Vec<&str> = item
                    .child("arglist")
                    .into_iter()
                    .flat_map(|a| &a.children)
                    .filter_map(|a| a.attribute("name"))
                    .collect();
                if !arguments.is_empty() {
                    entry.insert("arguments".into(), json!(arguments));
                }
                entry.insert("digest".into(), json!(item.digest()));
                Value::Object(entry)
            })
            .collect()
    };
    Ok(json!({
        "name": page.name,
        "digest": page.digest,
        "description": node.child("description").map(Node::prose).unwrap_or_default(),
        "arguments": list("objarglist", &["name", "type", "optional"]),
        "inlets": list("inletlist", &["id"]),
        "outlets": list("outletlist", &["id"]),
        "messages": list("methodlist", &["name"]),
        "attributes": list("attributelist", &["name", "type", "size"]),
    }))
}

fn search(pages: &[Page], query: &str) -> Value {
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    let mut hits: Vec<(usize, &Page)> = pages
        .iter()
        .filter_map(|p| {
            let (name, digest) = (p.name.to_lowercase(), p.digest.to_lowercase());
            let score = words.iter().map(|w| 2 * usize::from(name.contains(w)) + usize::from(digest.contains(w))).sum();
            (score > 0).then_some((score, p))
        })
        .collect();
    hits.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.name.cmp(&b.1.name)));
    json!({
        "query": query,
        "matches": hits.iter().take(25).map(|(_, p)| json!({ "name": p.name, "digest": p.digest })).collect::<Vec<_>>(),
    })
}

#[derive(Default)]
struct Node {
    tag: String,
    attributes: Vec<(String, String)>,
    children: Vec<Node>,
    text: String,
}

impl Node {
    fn attribute(&self, name: &str) -> Option<&str> {
        self.attributes.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
    }

    fn child(&self, tag: &str) -> Option<&Node> {
        self.children.iter().find(|c| c.tag == tag)
    }

    fn digest(&self) -> String {
        self.child("digest").map(Node::prose).unwrap_or_default()
    }

    fn prose(&self) -> String {
        let text = self.text.split_whitespace().collect::<Vec<_>>().join(" ");
        if text == "TEXT_HERE" { String::new() } else { text }
    }
}

/// Parse a page into a tree. Text also flows up into every parent, so prose
/// broken up by inline tags such as `<o>metro</o>` reads whole.
fn parse(xml: &str) -> Option<Node> {
    let mut reader = Reader::from_str(xml);
    reader.config_mut().check_end_names = false;
    let mut stack = vec![Node::default()];
    loop {
        let (start, empty) = match reader.read_event().ok()? {
            Event::Eof => break,
            Event::Start(e) => (e, false),
            Event::Empty(e) => (e, true),
            Event::Text(t) => {
                stack.last_mut()?.text.push_str(&t.unescape().unwrap_or_default());
                continue;
            }
            Event::End(_) => {
                if stack.len() > 1 {
                    let node = stack.pop()?;
                    let parent = stack.last_mut()?;
                    parent.text.push_str(&node.text);
                    parent.children.push(node);
                }
                continue;
            }
            _ => continue,
        };
        let node = Node {
            tag: String::from_utf8_lossy(start.name().as_ref()).into_owned(),
            attributes: start
                .attributes()
                .flatten()
                .map(|a| {
                    let value = a.unescape_value().map(|v| v.into_owned()).unwrap_or_default();
                    (String::from_utf8_lossy(a.key.as_ref()).into_owned(), value)
                })
                .collect(),
            ..Node::default()
        };
        if empty {
            stack.last_mut()?.children.push(node);
        } else {
            stack.push(node);
        }
    }
    let mut root = stack.into_iter().next()?;
    let at = root.children.iter().position(|c| c.tag == "c74object")?;
    Some(root.children.swap_remove(at))
}

#[cfg(test)]
mod tests {
    use super::*;

    const METRO: &str = r#"<?xml version="1.0"?>
<c74object name="metro" module="max">
  <digest>Output a bang at regular intervals</digest>
  <description>The <o>metro</o> object &amp; its interval.</description>
  <inletlist><inlet id="0" type="INLET_TYPE"><digest>Start/Stop</digest></inlet></inletlist>
  <outletlist><outlet id="0" type="OUTLET_TYPE"><digest>TEXT_HERE</digest></outlet></outletlist>
  <objarglist><objarg name="interval" optional="1" type="number"><digest>Interval</digest></objarg></objarglist>
  <methodlist><method name="int"><arglist><arg name="on" type="int" /></arglist><digest>Start</digest></method></methodlist>
</c74object>"#;

    #[test]
    fn describes_an_object_from_its_page() {
        let dir = std::env::temp_dir().join(format!("empedokles-refpages-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("max-ref")).unwrap();
        std::fs::write(dir.join("max-ref/metro.maxref.xml"), METRO).unwrap();
        let pages = read_index(&dir);

        let metro = describe(&pages, "metro").unwrap();
        assert_eq!(metro["description"], "The metro object & its interval.");
        assert_eq!(metro["inlets"], json!([{ "id": "0", "digest": "Start/Stop" }]));
        assert_eq!(metro["outlets"][0]["digest"], "");
        assert_eq!(metro["arguments"][0]["name"], "interval");
        assert_eq!(metro["messages"][0]["arguments"], json!(["on"]));

        assert!(describe(&pages, "metronome").unwrap_err().contains("metro"));
        assert_eq!(search(&pages, "regular bang")["matches"][0]["name"], "metro");
        std::fs::remove_dir_all(&dir).ok();
    }
}
