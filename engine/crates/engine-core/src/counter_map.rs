//! D-208. JSON object keys must be strings. A named counter is a
//! newtype enum variant, which serde_json cannot encode as a key.
//! Change keys only. Leave ordinary counter values, binary formats
//! and the canonical state hash in their original representation.

use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use card_model::{CounterKind, CounterName};
use serde::ser::SerializeMap;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// Use the same representation from manually serialized records.
pub(crate) struct AsCounters<'a, V>(pub &'a BTreeMap<CounterKind, V>);

impl<V: Serialize> Serialize for AsCounters<'_, V> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        serialize(self.0, s)
    }
}

pub fn serialize<S: Serializer, V: Serialize>(
    counters: &BTreeMap<CounterKind, V>,
    s: S,
) -> Result<S::Ok, S::Error> {
    if !s.is_human_readable() {
        return counters.serialize(s);
    }
    let mut map = s.serialize_map(Some(counters.len()))?;
    for (kind, v) in counters {
        match kind {
            CounterKind::PlusOne => map.serialize_entry("PlusOne", v)?,
            CounterKind::MinusOne => map.serialize_entry("MinusOne", v)?,
            CounterKind::Stat {
                subtract,
                power,
                toughness,
            } => {
                let sign = if *subtract { '-' } else { '+' };
                map.serialize_entry(&format!("Stat:{sign}{power}:{toughness}"), v)?
            }
            CounterKind::Named(name) => {
                map.serialize_entry(&format!("Named:{}", name.as_str()), v)?
            }
        }
    }
    map.end()
}

pub fn deserialize<'de, D: Deserializer<'de>, V: Deserialize<'de>>(
    d: D,
) -> Result<BTreeMap<CounterKind, V>, D::Error> {
    if !d.is_human_readable() {
        return BTreeMap::deserialize(d);
    }
    BTreeMap::<String, V>::deserialize(d)?
        .into_iter()
        .map(|(key, v)| {
            let kind = match key.as_str() {
                "PlusOne" => CounterKind::PlusOne,
                "MinusOne" => CounterKind::MinusOne,
                text if text.starts_with("Stat:") => {
                    let parse = || {
                        let (a, b) = text.strip_prefix("Stat:")?.split_once(':')?;
                        let sign = a.chars().next()?;
                        if !matches!(sign, '+' | '-') {
                            return None;
                        }
                        let power = a[1..].parse::<u8>().ok()?;
                        let toughness = b.parse::<u8>().ok()?;
                        if text != format!("Stat:{sign}{power}:{toughness}") {
                            return None;
                        }
                        CounterKind::stat(sign == '-', power, toughness)
                            .filter(|k| matches!(k, CounterKind::Stat { .. }))
                    };
                    parse().ok_or_else(|| serde::de::Error::custom("invalid stat counter key"))?
                }
                // Only the canonical spelling. Two different strings must
                // never silently coalesce into a single counter kind.
                text => {
                    let name = text
                        .strip_prefix("Named:")
                        .and_then(|s| CounterName::new(s).filter(|n| n.as_str() == s))
                        .ok_or_else(|| serde::de::Error::custom("invalid counter key"))?;
                    CounterKind::Named(name)
                }
            };
            Ok((kind, v))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hash::stable_hash;

    #[derive(Serialize, Deserialize)]
    #[serde(transparent)]
    struct Counts(#[serde(with = "super")] BTreeMap<CounterKind, u32>);

    #[test]
    fn original_keys_and_canonical_hash_survive_named_counters() {
        let old = r#"{"PlusOne":1,"MinusOne":2}"#;
        let mut counts: Counts = serde_json::from_str(old).unwrap();
        assert_eq!(serde_json::to_string(&counts).unwrap(), old);
        counts.0.insert(CounterKind::STUN, 2);
        counts
            .0
            .insert(CounterKind::Named(CounterName::new("plusone").unwrap()), 3);
        let json = serde_json::to_string(&counts).unwrap();
        assert!(json.contains(r#""Named:stun":2"#));
        let saved: Counts = serde_json::from_str(&json).unwrap();
        assert_eq!(counts.0, saved.0);
        assert_eq!(stable_hash(&counts), stable_hash(&counts.0));
        assert_eq!(
            serde_json::to_string(&CounterKind::STUN).unwrap(),
            r#"{"Named":"stun"}"#
        );
    }

    #[test]
    fn invalid_and_noncanonical_keys_are_rejected() {
        for bad in [
            r#"{"Named:":1}"#,
            r#"{"Named:stun":1,"Named:STUN":2}"#,
            r#"{"unknown":9}"#,
            r#"{"Stat:+1:1":1}"#,
            r#"{"Stat:-0:0":1}"#,
            r#"{"Stat:-01:0":1}"#,
            r#"{"Stat:+256:1":1}"#,
            r#"{"Stat:+1:-2":1}"#,
        ] {
            assert!(serde_json::from_str::<Counts>(bad).is_err());
        }
    }
}
