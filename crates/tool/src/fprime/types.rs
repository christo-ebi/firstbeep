//! What the types of an F´ dictionary look like in a packet. Structures and
//! arrays are taken apart into the numbers they consist of.

use std::collections::HashMap;

use serde_json::Value;

use super::{key, list, text};

/// Structures within structures. More would be a dictionary that refers to
/// itself.
const DEEPEST: usize = 8;
/// Numbers in one structure or array.
const MOST: usize = 256;

/// A number, as the mission file names it.
#[derive(Clone, PartialEq, Debug)]
pub struct Kind {
    pub name: String,
    pub states: Option<Vec<(String, i64)>>,
}

/// A number within a structure or an array. The path is empty for a plain one.
#[derive(Clone, PartialEq, Debug)]
pub struct Field {
    pub path: String,
    pub kind: Kind,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Shape {
    Fields(Vec<Field>),
    /// A text of at most so many bytes.
    Text(u64),
}

pub struct Types<'a> {
    definitions: HashMap<&'a str, &'a Value>,
}

impl<'a> Types<'a> {
    pub fn read(json: &'a Value) -> Types<'a> {
        let named = list(json, "typeDefinitions").map(|definition| (text(definition, "qualifiedName"), definition));
        Types { definitions: named.collect() }
    }

    /// Bytes of the length in front of a text. The build of F´ decides it.
    pub fn text_length(&self) -> u64 {
        let definition = self.definitions.get("FwSizeStoreType").and_then(|d| d.get("underlyingType"));
        definition.and_then(|d| d.get("size")).and_then(Value::as_u64).map_or(2, |bits| bits / 8)
    }

    /// None for a type that is not known, or holds texts among numbers.
    pub fn shape(&self, json: &Value) -> Option<Shape> {
        if text(json, "kind") == "string" {
            return Some(Shape::Text(json.get("size").and_then(Value::as_u64).unwrap_or(80).clamp(2, 1024)));
        }
        let mut fields = vec![];
        self.collect(json, String::new(), 0, &mut fields)?;
        Some(Shape::Fields(fields))
    }

    fn collect(&self, json: &Value, path: String, depth: usize, to: &mut Vec<Field>) -> Option<()> {
        if depth > DEEPEST || to.len() > MOST {
            return None;
        }
        let bits = || json.get("size").and_then(Value::as_u64);
        let kind = match text(json, "kind") {
            "integer" => {
                let sign = if json.get("signed").and_then(Value::as_bool)? { 'i' } else { 'u' };
                Kind { name: format!("{sign}{}", bits()?), states: None }
            }
            "float" => Kind { name: format!("f{}", bits()?), states: None },
            // F´ sends 0xFF for true.
            "bool" => Kind { name: "u8".into(), states: Some(vec![("FALSE".into(), 0), ("TRUE".into(), 255)]) },
            "qualifiedIdentifier" => {
                return self.collect_named(self.definitions.get(text(json, "name"))?, path, depth + 1, to);
            }
            _ => return None,
        };
        to.push(Field { path, kind });
        Some(())
    }

    fn collect_named(&self, definition: &Value, path: String, depth: usize, to: &mut Vec<Field>) -> Option<()> {
        let within = |name: &str| if path.is_empty() { name.to_string() } else { format!("{path}_{name}") };
        let repeat = |json: &Value, name: String, count: u64, to: &mut Vec<Field>| {
            (0..count.min(MOST as u64 + 1))
                .try_for_each(|i| self.collect(json, within(&format!("{name}{i}")), depth + 1, to))
        };
        match text(definition, "kind") {
            "alias" => self.collect(definition.get("underlyingType")?, path, depth + 1, to),
            "enum" => {
                let states = list(definition, "enumeratedConstants");
                let states = states.map(|state| Some((key(text(state, "name")), state.get("value")?.as_i64()?)));
                let states = states.collect::<Option<Vec<_>>>()?;
                let mut number = vec![];
                self.collect(definition.get("representationType")?, path, depth + 1, &mut number)?;
                to.extend(number.into_iter().map(|field| {
                    let kind = Kind { states: Some(states.clone()).filter(|s| !s.is_empty()), ..field.kind };
                    Field { kind, ..field }
                }));
                Some(())
            }
            "array" => repeat(definition.get("elementType")?, String::new(), definition.get("size")?.as_u64()?, to),
            "struct" => {
                let members = definition.get("members")?.as_object()?;
                let mut members: Vec<(&String, &Value)> = members.iter().collect();
                // The order in the packet, not in the file.
                members.sort_by_key(|(_, member)| member.get("index").and_then(Value::as_u64));
                members.into_iter().try_for_each(|(name, member)| match member.get("size").and_then(Value::as_u64) {
                    Some(count) => repeat(member.get("type")?, format!("{name}_"), count, to),
                    None => self.collect(member.get("type")?, within(name), depth + 1, to),
                })
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn structures_are_taken_apart_in_the_order_of_the_packet() {
        let u8 = json!({"kind": "integer", "size": 8, "signed": false});
        let dictionary = json!({"typeDefinitions": [
            {"kind": "struct", "qualifiedName": "A.S", "members": {
                "late": {"type": u8, "index": 1, "size": 2},
                "early": {"type": {"kind": "qualifiedIdentifier", "name": "A.Pair"}, "index": 0},
            }},
            {"kind": "array", "qualifiedName": "A.Pair", "size": 2, "elementType": {"kind": "float", "size": 32}},
            {"kind": "struct", "qualifiedName": "A.Loop", "members": {
                "self": {"type": {"kind": "qualifiedIdentifier", "name": "A.Loop"}, "index": 0}}},
        ]});
        let types = Types::read(&dictionary);
        let named = |name: &str| types.shape(&json!({"kind": "qualifiedIdentifier", "name": name}));
        let Some(Shape::Fields(fields)) = named("A.S") else { panic!("no fields") };
        let found: Vec<_> = fields.iter().map(|f| (f.path.as_str(), f.kind.name.as_str())).collect();
        assert_eq!(found, [("early_0", "f32"), ("early_1", "f32"), ("late_0", "u8"), ("late_1", "u8")]);
        assert_eq!((named("A.Loop"), named("A.None"), types.text_length()), (None, None, 2));
    }
}
