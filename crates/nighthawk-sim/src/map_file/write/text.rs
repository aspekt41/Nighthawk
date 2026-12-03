//! Writing a map file's text by hand, one row, piece or tile per line, so
//! a change shows up as a small diff.

use super::items::Spec;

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
