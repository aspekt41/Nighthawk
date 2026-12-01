//! Writing a map file's text by hand, in the layout people write them in:
//! one legend entry per line, one row per line, so a map reads as a
//! picture and a change shows up as a small diff.

use super::items::Spec;
use super::legend::{Key, Legend};

/// A JSON string, quoted and escaped.
pub fn quote(text: &str) -> String {
    serde_json::to_string(text).expect("a string always becomes JSON")
}

/// One item list entry: `{ "item": "scrap", "count": 4 }`.
fn spec(spec: &Spec) -> String {
    let mut parts = vec![format!("\"item\": {}", quote(&spec.item))];
    if let Some(m) = &spec.material {
        parts.push(format!("\"material\": {}", quote(m)));
    }
    if spec.count != 1 {
        parts.push(format!("\"count\": {}", spec.count));
    }
    if let Some(p) = spec.charge_percent {
        parts.push(format!("\"charge_percent\": {p}"));
    }
    format!("{{ {} }}", parts.join(", "))
}

/// An item list: `[ { ... }, { ... } ]`.
pub fn specs(list: &[Spec]) -> String {
    let inner: Vec<String> = list.iter().map(spec).collect();
    format!("[ {} ]", inner.join(", "))
}

/// A legend entry: just the structure's id if that's all it says, or an
/// object with only the fields that aren't their defaults.
pub fn entry(key: &Key) -> String {
    let only_structure = key.material.is_none()
        && key.items.is_empty()
        && key.furniture.is_none()
        && key.contents.is_empty();
    if only_structure {
        return quote(&key.structure);
    }
    let mut parts = vec![format!("\"structure\": {}", quote(&key.structure))];
    if let Some(m) = &key.material {
        parts.push(format!("\"material\": {}", quote(m)));
    }
    if !key.items.is_empty() {
        parts.push(format!("\"items\": {}", specs(&key.items)));
    }
    if let Some(f) = &key.furniture {
        parts.push(format!("\"furniture\": {}", quote(f)));
    }
    if key.turned {
        parts.push("\"turned\": true".to_string());
    }
    if !key.contents.is_empty() {
        parts.push(format!("\"contents\": {}", specs(&key.contents)));
    }
    format!("{{ {} }}", parts.join(", "))
}

/// `"name": { ... }` with one entry per line, indented by `indent`.
pub fn legend(name: &str, legend: &[(char, String)], indent: &str) -> String {
    let lines: Vec<String> = legend
        .iter()
        .map(|(c, json)| format!("{indent}  {}: {json}", quote(&c.to_string())))
        .collect();
    format!("{indent}\"{name}\": {{\n{}\n{indent}}}", lines.join(",\n"))
}

/// A legend of keys, written out.
pub fn key_legend(legend: &Legend) -> Vec<(char, String)> {
    legend.iter().map(|(c, k)| (*c, entry(k))).collect()
}

/// `"name": [ ... ]` with one string per line, indented by `indent`.
pub fn lines(name: &str, lines: &[String], indent: &str) -> String {
    let quoted: Vec<String> = lines
        .iter()
        .map(|l| format!("{indent}  {}", quote(l)))
        .collect();
    format!("{indent}\"{name}\": [\n{}\n{indent}]", quoted.join(",\n"))
}

/// `"name": [ ... ]` with one JSON value (already written) per line.
pub fn objects(name: &str, lines: &[String], indent: &str) -> String {
    let lines: Vec<String> = lines.iter().map(|l| format!("{indent}  {l}")).collect();
    format!("{indent}\"{name}\": [\n{}\n{indent}]", lines.join(",\n"))
}
