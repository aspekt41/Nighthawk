//! The action keys (`data/tui/keys.json`): which key does each action
//! (`data/actions/`) in the interact menu, and, for a shortcut action,
//! straight from playing.
//!
//! ```json
//! { "actions": { "open": "o", "close": "c", "cut": "x" } }
//! ```
//!
//! The game's own keys (moving, `e` to interact, `i` for the inventory…)
//! are in `keys.rs`; an action's key may not clash with them (see
//! `keys::check_action_keys`).

use std::collections::{BTreeMap, HashMap};

use nighthawk_sim::{Action, Content};
use schemars::JsonSchema;
use serde::Deserialize;

use super::{check_ids, one_char, unique};

/// The key for each action, by action id.
#[derive(Debug, Clone, Default)]
pub struct ActionKeys {
    keys: HashMap<String, char>,
}

impl ActionKeys {
    /// The key that does the action `id`, if it has one. (A saved game's
    /// content may have an action the data folder's keys don't know.)
    pub fn key(&self, id: &str) -> Option<char> {
        self.keys.get(id).copied()
    }

    /// The key to show beside `action` in a menu or a hint: its key, or a
    /// blank if it has none.
    pub fn shown(&self, action: &Action) -> char {
        self.key(&action.id).unwrap_or(' ')
    }

    /// The number, in `actions`, of the action whose key is `key`.
    pub fn action_for(&self, key: char, actions: &[Action]) -> Option<u16> {
        (0..)
            .zip(actions)
            .find(|(_, action)| self.key(&action.id) == Some(key))
            .map(|(number, _)| number)
    }

    /// Parses `data/tui/keys.json` and checks it against `content`: a key
    /// for every action and for nothing else, each one character, no two
    /// the same, and none the game already uses.
    pub fn parse(text: &str, content: &Content) -> Result<ActionKeys, String> {
        let file: KeysFile = serde_json::from_str(text).map_err(|e| e.to_string())?;
        let actions = content.actions();
        let ids = actions.iter().map(|a| a.id.as_str());
        check_ids("action", "actions", file.actions.keys(), ids, "key")?;
        let keys = file.actions.iter().map(|(id, key)| {
            let key = one_char(key, || format!("action {id:?}'s key"))?;
            Ok((id.clone(), key))
        });
        let keys = ActionKeys {
            keys: keys.collect::<Result<_, String>>()?,
        };
        keys.check_unique(actions)?;
        crate::keys::check_action_keys(actions, &keys)?;
        Ok(keys)
    }

    /// No two actions share a key, or it's "actions "a" and "b" both use
    /// the key 'x'", naming them in `actions`' order.
    fn check_unique(&self, actions: &[Action]) -> Result<(), String> {
        for (i, second) in actions.iter().enumerate() {
            let key = self.key(&second.id);
            if let Some(first) = actions[..i].iter().find(|a| self.key(&a.id) == key) {
                let (first, second) = (&first.id, &second.id);
                let key = key.unwrap_or(' ');
                return Err(format!(
                    "actions {first:?} and {second:?} both use the key {key:?}"
                ));
            }
        }
        Ok(())
    }

    /// Gives the action `id` the key `key`, for tests of what a key may be.
    #[cfg(test)]
    pub fn set(&mut self, id: &str, key: char) {
        self.keys.insert(id.to_string(), key);
    }
}

/// `data/tui/keys.json` as written.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct KeysFile {
    /// Optional: the JSON Schema this file follows, so editors can check
    /// it as you type (`"$schema": "schema/keys.schema.json"`).
    #[serde(rename = "$schema", default)]
    _schema: Option<String>,
    /// The key for each action (`data/actions/`), by id: one character,
    /// like `"x"` for cut.
    #[serde(deserialize_with = "unique")]
    actions: BTreeMap<String, String>,
}

/// The file's JSON Schema.
#[cfg(test)]
pub(super) fn schema() -> schemars::Schema {
    schemars::schema_for!(KeysFile)
}
