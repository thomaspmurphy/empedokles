// Patching half of the Hyperion device, run by [v8]. It edits and reads the
// device it sits in. hyperion-node.js carries the messages.
inlets = 1;
outlets = 1;

const VERSION = "1.0.0";
const CHUNK = 2000;
const HIDDEN = "hyp_";
const IO = ["plugin~", "plugout~", "midiin", "midiout"];
const KINDS = { 1: "instrument", 2: "audio_effect", 4: "midi_effect" };

let root = this.patcher;
while (root.parentpatcher) root = root.parentpatcher;

let listeningOn = 0;
let identity = {};
const incoming = {};
// [flonum] and [number] both report the class "number", so what was asked for
// is remembered here.
const flonums = new Set();
const defaults = {};

function port(n) {
  listeningOn = n;
}

function request(key, index, count, piece) {
  const r = incoming[key] || (incoming[key] = { pieces: [], received: 0 });
  r.pieces[index] = String(piece).slice(1);
  if (++r.received < count) return;
  delete incoming[key];

  let reply;
  let id = null;
  try {
    const message = JSON.parse(r.pieces.join(""));
    id = message.id;
    const command = commands[message.type];
    if (!command) throw new Error(`this Hyperion device (${VERSION}) does not support \`${message.type}\`; update it with \`install_remote_script\` and load it again`);
    reply = { status: "success", result: command(message.params || {}) };
  } catch (e) {
    reply = { status: "error", message: e.message || String(e) };
  }
  reply.id = id;
  const out = JSON.stringify(reply);
  const pieces = Math.ceil(out.length / CHUNK);
  for (let i = 0; i < pieces; i++) {
    outlet(0, "reply", key, i, pieces, "~" + out.slice(i * CHUNK, (i + 1) * CHUNK));
  }
}

// ── Finding things ──────────────────────────────────────────────────────────

function isHidden(o) {
  return String(o.varname).startsWith(HIDDEN);
}

function boxes(p) {
  const found = [];
  for (let o = p.firstobject; o; o = o.nextobject) if (!isHidden(o)) found.push(o);
  return found.reverse();
}

function find(p, id) {
  const o = String(id).startsWith(HIDDEN) ? null : p.getnamed(String(id));
  if (!o) throw new Error(`there is no object with the id "${id}"`);
  return o;
}

function patcherAt(path) {
  let p = root;
  for (const name of String(path || "").split("/").filter(Boolean)) {
    p = find(p, name).subpatcher();
    if (!p) throw new Error(`"${name}" is not a subpatcher`);
  }
  return p;
}

// Hand-made objects have no scripting name, so give them one to use as an id.
function idOf(p, o) {
  if (!o.varname) {
    let n = 1;
    while (p.getnamed("obj-" + n)) n++;
    o.varname = "obj-" + n;
  }
  return String(o.varname);
}

function key(p, id) {
  const path = [id];
  for (let q = p; q.parentpatcher; q = q.parentpatcher) path.unshift(String(q.box.varname));
  return path.join("/");
}

// ── Reading ─────────────────────────────────────────────────────────────────

const WITH_CONTENT = ["message", "comment", "live.comment"];
const NUMBER_BOXES = ["number", "number~"];

// Whether this is a plain object box, as opposed to a UI object.
function isTextBox(o) {
  return o.boxtext !== "" && !WITH_CONTENT.includes(o.maxclass) && !NUMBER_BOXES.includes(o.maxclass);
}

// What someone would type into an empty box to get this object.
function textOf(p, o) {
  if (WITH_CONTENT.includes(o.maxclass)) return `${o.maxclass} ${o.boxtext}`.trim();
  if (isTextBox(o)) return String(o.boxtext);
  if (flonums.has(key(p, String(o.varname)))) return "flonum";
  return String(o.maxclass);
}

const LAYOUT_ATTRIBUTES = new Set([
  "varname", "rect", "position", "size", "patching_rect", "patching_position", "patching_size",
  "presentation_position", "presentation_size", "param_connect",
]);

function attributesOf(o) {
  const found = {};
  for (const name of o.getboxattrnames() || []) {
    const value = o.getboxattr(name);
    // Gradient fills read as a handle that means nothing outside this patch.
    const isHandle = value !== null && typeof value === "object" && !Array.isArray(value);
    if (!LAYOUT_ATTRIBUTES.has(name) && !isHandle) found[name] = value;
  }
  return found;
}

// The attributes that differ from a freshly made object of the same type.
function changedAttributes(p, o) {
  const type = isTextBox(o) ? "newobj" : textOf(p, o).split(" ")[0];
  if (!defaults[type]) {
    const fresh = root.newdefault(3000, 3000, type === "newobj" ? "t" : type);
    defaults[type] = attributesOf(fresh);
    root.remove(fresh);
  }
  const changed = {};
  for (const [name, value] of Object.entries(attributesOf(o))) {
    if (value === null || value === undefined) continue;
    if (name === "presentation_rect" && !o.getboxattr("presentation")) continue;
    if (JSON.stringify(value) !== JSON.stringify(defaults[type][name])) changed[name] = value;
  }
  return changed;
}

const PARAMETER_FIELDS = [
  "longname", "shortname", "type", "range", "unitstyle", "units", "exponent", "steps",
  "initial_enable", "initial", "order", "linknames", "modmode", "invisible", "speedlim", "defer",
];

function parameterOf(o) {
  if (!String(o.maxclass).startsWith("live.") || o.getattr("_parameter_longname") === null) return undefined;
  const found = {};
  for (const field of PARAMETER_FIELDS) {
    const value = o.getattr("_parameter_" + field);
    if (value !== null && value !== undefined && value !== "") found[field] = value;
  }
  return found;
}

// Objects that hold no value answer with a description such as
// "object (cycle~)".
function valueOf(o) {
  const value = o.getvalueof();
  if (value === null || String(value).startsWith("object (")) return undefined;
  return value;
}

function readPatch(p, options) {
  const found = boxes(p);
  const ids = found.map((o) => idOf(p, o));
  const connections = [];
  const objects = found.map((o, i) => {
    const [left, top, right, bottom] = Array.from(o.rect).map(Math.round);
    const entry = { id: ids[i], text: textOf(p, o), x: left, y: top, width: right - left, height: bottom - top };
    if (o.maxclass === "jbogus") entry.error = "Max does not know this object";
    if (options.attributes) {
      const attributes = changedAttributes(p, o);
      if (Object.keys(attributes).length) entry.attributes = attributes;
      const parameter = parameterOf(o);
      if (parameter) entry.parameter = parameter;
    }
    if (options.values) {
      const value = valueOf(o);
      if (value !== undefined) {
        entry.value = Array.isArray(value) && value.length > 64 ? value.slice(0, 64) : value;
      }
    }
    const inner = o.maxclass === "jpatcher" || o.maxclass === "gen~" || o.maxclass === "gen" ? o.subpatcher() : null;
    if (inner) entry.patch = readPatch(inner, options);
    for (const cord of (o.patchcords && o.patchcords.outputs) || []) {
      if (!isHidden(cord.dstobject)) connections.push([ids[i], cord.srcoutlet, idOf(p, cord.dstobject), cord.dstinlet]);
    }
    return entry;
  });
  return { objects, connections };
}

// ── Writing ─────────────────────────────────────────────────────────────────

// Split box text into atoms. They stay strings: Max parses "1." as a float,
// while the number 1.0 would arrive as an int and turn [* 1.] into [* 1].
function atoms(text) {
  return (text.match(/"(?:[^"\\]|\\.)*"|(?:\\.|[^\s"\\])+/g) || []).map((a) => (a.length > 1 && a[0] === '"' ? a.slice(1, -1) : a));
}

function create(p, x, y, text) {
  const [, type, rest] = /^\s*(\S+)\s*([\s\S]*)$/.exec(text) || [];
  if (!type) throw new Error("`text` is empty");
  if (type === "message") {
    // [newdefault] drops a message's text and `set` escapes its commas. This
    // parses it as typed.
    const name = HIDDEN + "new";
    p.message("script", "newobject", "message", "@text", rest, "@varname", name, "@patching_rect", x, y, 50, 22);
    return p.getnamed(name);
  }
  if (WITH_CONTENT.includes(type)) {
    const o = p.newdefault(x, y, type);
    o.message("set", rest);
    return o;
  }
  return p.newdefault(x, y, type, ...atoms(rest));
}

function applyAttributes(o, attributes) {
  const failed = [];
  const known = new Set([...(o.getboxattrnames() || []), ...(o.getattrnames() || [])]);
  for (const [name, value] of Object.entries(attributes || {})) {
    if (known.has(name) && name !== "varname") o.setattr(name, value);
    else failed.push(name);
  }
  return failed;
}

function applyParameter(o, parameter) {
  if (!parameter) return [];
  if (o.getattr("_parameter_longname") === null) return ["parameter"];
  parameter = { ...parameter };
  if (parameter.longname !== undefined) parameter.shortname ??= parameter.longname;
  // Max ignores an initial value until this is on.
  if (parameter.initial !== undefined) parameter.initial_enable ??= 1;
  const failed = Object.keys(parameter).filter((f) => !PARAMETER_FIELDS.includes(f));
  // The initial value is clamped to the range, so the range has to come first.
  for (const field of PARAMETER_FIELDS) {
    if (parameter[field] === undefined) continue;
    const value = parameter[field];
    o.setattr("_parameter_" + field, field === "initial" && !Array.isArray(value) ? [value] : value);
  }
  if (parameter.initial !== undefined) {
    o.message("float", Number([].concat(parameter.initial)[0]) || 0);
  }
  return failed;
}

function place(o, spec) {
  const [left, top, right, bottom] = Array.from(o.rect);
  const x = spec.x ?? left;
  const y = spec.y ?? top;
  const typed = isTextBox(o) || o.maxclass === "message";
  const width = spec.width ?? (typed ? Math.max(40, 14 + 7 * o.boxtext.length) : right - left);
  // A new box has no height until Max draws it.
  const height = spec.height ?? (bottom - top || 22);
  o.rect = [x, y, x + width, y + height];
}

// Positions for objects that came without one: signal flows downwards, and
// [inlet]s and [outlet]s keep their listed order, which sets their numbers.
function layout(objects, connections, left, top) {
  const depth = {};
  const next = {};
  const waitingFor = {};
  for (const o of objects) {
    depth[o.id] = 0;
    next[o.id] = [];
    waitingFor[o.id] = 0;
  }
  for (const [from, , to] of connections) {
    if (from in depth && to in depth && from !== to) {
      next[from].push(to);
      waitingFor[to]++;
    }
  }
  const ready = objects.map((o) => o.id).filter((id) => !waitingFor[id]);
  const placed = new Set();
  while (placed.size < objects.length) {
    // Nothing ready means a feedback loop, so break it at the first one left.
    const id = ready.shift() ?? objects.find((o) => !placed.has(o.id)).id;
    if (placed.has(id)) continue;
    placed.add(id);
    for (const to of next[id]) {
      if (placed.has(to)) continue;
      depth[to] = Math.max(depth[to], depth[id] + 1);
      if (--waitingFor[to] === 0) ready.push(to);
    }
  }
  const last = Math.max(0, ...Object.values(depth)) + 1;
  const rowEnd = {};
  const positions = {};
  for (const o of objects) {
    const row = /^\s*outlet\b/.test(o.text) ? last : depth[o.id];
    const x = rowEnd[row] ?? left;
    positions[o.id] = [x, top + row * 60];
    rowEnd[row] = x + Math.max(60, o.width ?? 14 + 7 * Math.min(40, String(o.text).length)) + 20;
  }
  return positions;
}

function connect(p, cords, failed) {
  for (const [from, outlet, to, inlet] of cords) {
    try {
      const a = find(p, from);
      const b = find(p, to);
      p.connect(a, outlet, b, inlet);
      const made = ((a.patchcords && a.patchcords.outputs) || []).some(
        (c) => c.srcoutlet === outlet && c.dstinlet === inlet && String(c.dstobject.varname) === String(to)
      );
      if (!made) throw new Error("Max refused it; check that the outlet and inlet exist");
    } catch (e) {
      failed.push({ connection: [from, outlet, to, inlet], reason: e.message });
    }
  }
}

function checkObjects(p, objects, where) {
  const seen = new Set();
  for (const o of objects) {
    if (!o.id || !o.text) throw new Error(`every object needs an \`id\` and a \`text\`${where}`);
    if (String(o.id).startsWith(HIDDEN)) throw new Error(`ids cannot start with "${HIDDEN}"`);
    if (String(o.id).includes("/")) throw new Error(`"${o.id}": ids cannot contain a slash`);
    if (seen.has(o.id) || (p && p.getnamed(String(o.id)))) throw new Error(`the id "${o.id}" is already used${where}`);
    seen.add(o.id);
    if (o.patch) checkObjects(null, o.patch.objects || [], ` inside "${o.id}"`);
  }
}

function build(p, objects, connections, failed, prefix) {
  const fresh = objects.filter((o) => o.x === undefined || o.y === undefined);
  const right = Math.max(0, ...boxes(p).map((o) => o.rect[2]));
  const positions = layout(fresh, connections, right ? right + 40 : 40, 40);
  let made = 0;
  for (const spec of objects) {
    const [x, y] = positions[spec.id] || [spec.x, spec.y];
    const o = create(p, x, y, spec.text);
    if (o.maxclass === "jbogus") {
      p.remove(o);
      failed.push({ id: prefix + spec.id, text: spec.text, reason: "Max does not know this object" });
      continue;
    }
    o.varname = String(spec.id);
    if (/^\s*flonum\b/.test(spec.text)) flonums.add(key(p, String(spec.id)));
    place(o, { ...spec, x, y });
    const unknown = [...applyAttributes(o, spec.attributes), ...applyParameter(o, spec.parameter)];
    if (unknown.length) failed.push({ id: prefix + spec.id, reason: `no such attribute: ${unknown.join(", ")}` });
    made++;
    if (spec.patch) {
      const inner = o.subpatcher();
      if (!inner) {
        failed.push({ id: prefix + spec.id, reason: "only `p` and `gen~` objects can hold a `patch`" });
        continue;
      }
      // [gen~] starts with example contents.
      boxes(inner).forEach((b) => inner.remove(b));
      made += build(inner, spec.patch.objects || [], spec.patch.connections || [], failed, `${prefix}${spec.id}/`);
    }
  }
  connect(p, connections, failed);
  return made;
}

// Swap an object for one with new text, keeping its id, place and cords.
function retype(p, o, text, failed) {
  const id = String(o.varname);
  const outputs = (o.patchcords.outputs || []).map((c) => [id, c.srcoutlet, idOf(p, c.dstobject), c.dstinlet]);
  const inputs = (o.patchcords.inputs || [])
    .map((c) => [idOf(p, c.srcobject), c.srcoutlet, id, c.dstinlet])
    .filter((c) => c[0] !== id);
  const [x, y] = o.rect;
  const replacement = create(p, x, y, text);
  if (replacement.maxclass === "jbogus") {
    p.remove(replacement);
    throw new Error(`Max does not know "${text}", so it was left as it was`);
  }
  p.remove(o);
  replacement.varname = id;
  flonums.delete(key(p, id));
  if (/^\s*flonum\b/.test(text)) flonums.add(key(p, id));
  place(replacement, { x, y });
  connect(p, [...inputs, ...outputs], failed);
  return replacement;
}

const commands = {
  get_info() {
    const device = new LiveAPI(null, "this_device");
    // Opening the Max editor starts a second copy of the device from its file.
    // This one keeps running with its patch, but Live no longer knows it.
    const detached = !Number(device.id);
    if (!detached) {
      const track = new LiveAPI(null, "this_device canonical_parent");
      identity = { track: String(track.get("name")), kind: KINDS[Number(device.get("type"))] || "unknown" };
    }
    return {
      hyperion: VERSION,
      port: listeningOn,
      ...identity,
      detached,
      objects: boxes(root).length,
      max_version: String(max.version),
    };
  },

  get_patch(params) {
    return readPatch(patcherAt(params.patcher), params);
  },

  build_patch(params) {
    const p = patcherAt(params.patcher);
    checkObjects(p, params.objects || [], "");
    const failed = [];
    const created = build(p, params.objects || [], params.connections || [], failed, "");
    return { created, failed };
  },

  // Replace everything, device inputs and outputs included.
  load_patch(params) {
    checkObjects(null, params.objects || [], "");
    boxes(root).forEach((o) => root.remove(o));
    flonums.clear();
    return commands.build_patch({ objects: params.objects, connections: params.connections });
  },

  edit_patch(params) {
    const p = patcherAt(params.patcher);
    const failed = [];
    const attempt = (what, action) => {
      try {
        action();
      } catch (e) {
        failed.push({ ...what, reason: e.message });
      }
    };
    if (params.clear) boxes(p).filter((o) => p !== root || !IO.includes(String(o.maxclass))).forEach((o) => p.remove(o));
    for (const id of params.remove || []) attempt({ id }, () => p.remove(find(p, id)));
    for (const cord of params.disconnect || []) {
      attempt({ connection: cord }, () => p.disconnect(find(p, cord[0]), cord[1], find(p, cord[2]), cord[3]));
    }
    for (const change of params.change || []) {
      attempt({ id: change.id }, () => {
        let o = find(p, change.id);
        if (change.text !== undefined) o = retype(p, o, change.text, failed);
        if (["x", "y", "width", "height"].some((k) => change[k] !== undefined)) {
          const [left, top, right, bottom] = Array.from(o.rect);
          place(o, { x: left, y: top, width: right - left, height: bottom - top, ...change });
        }
        const boxOnly = {};
        const typed = [];
        for (const [name, value] of Object.entries(change.attributes || {})) {
          // An object attribute set on the side is lost on export, so it is
          // written into the box as `@name value`.
          if (isTextBox(o) && !(o.getboxattrnames() || []).includes(name) && (o.getattrnames() || []).includes(name)) {
            typed.push([name, [].concat(value).join(" ")]);
          } else boxOnly[name] = value;
        }
        if (typed.length) {
          let text = String(o.boxtext);
          for (const [name, value] of typed) {
            text = text.replace(new RegExp(`\\s@${name}\\s[^@]*(?=@|$)`), " ").trimEnd() + ` @${name} ${value}`;
          }
          o = retype(p, o, text, failed);
        }
        const unknown = [...applyAttributes(o, boxOnly), ...applyParameter(o, change.parameter)];
        if (unknown.length) throw new Error(`no such attribute: ${unknown.join(", ")}`);
      });
    }
    connect(p, params.connect || [], failed);
    return { objects: boxes(p).length, failed };
  },

  send_message(params) {
    const o = find(patcherAt(params.patcher), params.id);
    const [first, ...rest] = [].concat(params.message);
    if (typeof first === "number") {
      if (rest.length) o.message("list", first, ...rest);
      else o.message(Number.isInteger(first) ? "int" : "float", first);
    } else o.message(first, ...rest);
    const value = valueOf(o);
    return value === undefined ? { sent: true } : { sent: true, value };
  },
};
