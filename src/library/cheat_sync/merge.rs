//! Three-way merge of exchanged record bodies.
//!
//! Fields changed on one side since the common base take that side. A field both sides
//! changed differently becomes a pending conflict that keeps both values as candidates;
//! the field shows the first candidate in a fixed order, so every device that merges the
//! same changes writes the same body and the exchange settles. Conflicts travel inside the
//! body (`conflicts`), so a choice made on one device resolves them everywhere.
//!
//! Deleting a resource (`deleted`) while the other side edited it keeps the edit and asks.
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};

pub(super) const CONFLICTS: &str = "conflicts";
pub(super) const DELETED: &str = "deleted";
const TOUCHED: &str = "touched";

/// `(path, candidate)` pairs, candidates in their JSON text so they order and compare.
type Pairs = BTreeSet<(String, String)>;

fn take_conflicts(body: &Value) -> (Value, Pairs) {
    let mut body = body.clone();
    let mut pairs = Pairs::new();
    if let Some(object) = body.as_object_mut()
        && let Some(Value::Array(conflicts)) = object.remove(CONFLICTS)
    {
        for conflict in conflicts {
            let path = conflict["path"].as_str().unwrap_or_default().to_owned();
            for candidate in conflict["candidates"].as_array().into_iter().flatten() {
                pairs.insert((path.clone(), candidate.to_string()));
            }
        }
    }
    (body, pairs)
}

fn is_deleted(body: &Value) -> bool {
    body.get(DELETED).and_then(Value::as_bool).unwrap_or(false)
}

/// The fields other than the deletion marker and the pending conflicts.
fn content(body: &Value) -> Value {
    let mut body = body.clone();
    if let Some(object) = body.as_object_mut() {
        object.remove(DELETED);
        object.remove(CONFLICTS);
    }
    body
}

/// Merge `local` and `remote`, both descended from `base` (`Null` when they share none).
pub(super) fn merge(base: &Value, local: &Value, remote: &Value) -> Value {
    let (base_fields, base_pairs) = take_conflicts(base);
    let (local_fields, local_pairs) = take_conflicts(local);
    let (remote_fields, remote_pairs) = take_conflicts(remote);
    let mut found = Pairs::new();
    let mut merged = field(&base_fields, &local_fields, &remote_fields, "", &mut found);

    // A conflict stays unless one side resolved it since the base; new ones from either side join.
    let mut pairs: Pairs = local_pairs
        .union(&remote_pairs)
        .filter(|pair| {
            !base_pairs.contains(pair) || (local_pairs.contains(pair) && remote_pairs.contains(pair))
        })
        .cloned()
        .collect();
    pairs.extend(found);

    // Deleted on one side, edited on the other: keep the edit and let the player decide.
    let deleted_by = |side: &Value, other: &Value| {
        is_deleted(side) && !is_deleted(base) && !is_deleted(other) && content(other) != content(base)
    };
    if deleted_by(local, remote) || deleted_by(remote, local) {
        if let Some(object) = merged.as_object_mut() {
            object.remove(DELETED);
        }
        pairs.insert((format!("/{DELETED}"), "true".into()));
        pairs.insert((format!("/{DELETED}"), "false".into()));
    }

    let mut grouped = BTreeMap::<String, Vec<Value>>::new();
    for (path, candidate) in pairs {
        if let Ok(value) = serde_json::from_str(&candidate) {
            grouped.entry(path).or_default().push(value);
        }
    }
    let conflicts: Vec<Value> = grouped
        .into_iter()
        .filter(|(_, candidates)| candidates.len() > 1)
        .map(|(path, candidates)| serde_json::json!({ "path": path, "candidates": candidates }))
        .collect();
    if !conflicts.is_empty()
        && let Some(object) = merged.as_object_mut()
    {
        object.insert(CONFLICTS.into(), Value::Array(conflicts));
    }
    merged
}

fn field(base: &Value, local: &Value, remote: &Value, path: &str, found: &mut Pairs) -> Value {
    if local == remote || remote == base {
        return local.clone();
    }
    if local == base {
        return remote.clone();
    }
    // Activity markers only say "something happened here": the later one stands for both.
    if path == format!("/{TOUCHED}") {
        return if local.as_str() >= remote.as_str() { local.clone() } else { remote.clone() };
    }
    match (local, remote) {
        (Value::Object(l), Value::Object(r)) => {
            let empty = Map::new();
            let b = base.as_object().unwrap_or(&empty);
            let keys: BTreeSet<&String> = l.keys().chain(r.keys()).collect();
            let mut merged = Map::new();
            for key in keys {
                let pick = |m: &Map<String, Value>| m.get(key).cloned().unwrap_or(Value::Null);
                let value = field(&pick(b), &pick(l), &pick(r), &format!("{path}/{key}"), found);
                if !value.is_null() || l.contains_key(key) || r.contains_key(key) {
                    merged.insert(key.clone(), value);
                }
            }
            Value::Object(merged)
        }
        (Value::Array(l), Value::Array(r))
            if l.len() == r.len() && base.as_array().is_some_and(|b| b.len() == l.len()) =>
        {
            let b = base.as_array().unwrap();
            Value::Array(
                (0..l.len())
                    .map(|i| field(&b[i], &l[i], &r[i], &format!("{path}/{i}"), found))
                    .collect(),
            )
        }
        _ => {
            let (l, r) = (local.to_string(), remote.to_string());
            found.insert((path.to_owned(), l.clone()));
            found.insert((path.to_owned(), r.clone()));
            if l <= r { local.clone() } else { remote.clone() }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn merging_is_the_same_from_either_side() {
        let base = json!({"a": 1, "b": 1, "c": [1, 2]});
        let left = json!({"a": 2, "b": 1, "c": [1, 3]});
        let right = json!({"a": 3, "b": 4, "c": [1, 2]});
        let merged = merge(&base, &left, &right);
        assert_eq!(merged, merge(&base, &right, &left));
        assert_eq!(merged["b"], 4);
        assert_eq!(merged["c"], json!([1, 3]));
        assert_eq!(merged[CONFLICTS], json!([{"path": "/a", "candidates": [2, 3]}]));
    }
}
