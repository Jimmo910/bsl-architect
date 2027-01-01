//! Pack page data with shared tables for strings, field lists and repeated records.
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// Minimum JSON record length for deduplication.
/// A reference must never increase page size.
const MIN_SHARED_LEN: usize = 20;

/// Store strings once. Records start with a field list index and lists with -1.
/// Negative numbers reference strings. Encode negative numeric values as [-2, value].
pub(crate) fn pack(model: Value) -> Value {
    let mut tables = Tables::default();
    let data = tables.encode(model);
    let (data, records) = share_records(data);
    json!({"strings":sorted_strings(&tables.strings),"layouts":tables.layouts,"records":records,"data":data})
}

#[derive(Default)]
struct Tables {
    strings: Vec<String>,
    layouts: Vec<Vec<String>>,
    string_ids: BTreeMap<String, i64>,
    layout_ids: BTreeMap<Vec<String>, usize>,
}

impl Tables {
    fn encode(&mut self, value: Value) -> Value {
        match value {
            Value::String(s) => {
                let next = i64::try_from(self.strings.len()).unwrap_or(i64::MAX);
                let id = *self.string_ids.entry(s.clone()).or_insert_with(|| {
                    self.strings.push(s);
                    next
                });
                json!(-id - 1)
            }
            Value::Object(map) => {
                let fields: Vec<_> = map.keys().cloned().collect();
                let next = self.layouts.len();
                let id = *self.layout_ids.entry(fields.clone()).or_insert_with(|| {
                    self.layouts.push(fields);
                    next
                });
                let mut row = vec![json!(id)];
                row.extend(map.into_values().map(|v| self.encode(v)));
                Value::Array(row)
            }
            Value::Array(items) => {
                let mut row = vec![json!(-1)];
                row.extend(items.into_iter().map(|v| self.encode(v)));
                Value::Array(row)
            }
            Value::Number(ref n) if n.as_f64().is_some_and(|n| n < 0.0) => json!([-2, value]),
            _ => value,
        }
    }
}

/// Store identical records once across both revisions and reference them from the data.
fn share_records(data: Value) -> (Value, Vec<Value>) {
    let mut counts = BTreeMap::new();
    occurrences(&data, &mut counts);
    let mut records = Vec::new();
    let data = intern(data, &counts, &mut BTreeMap::new(), &mut records);
    (data, records)
}

/// Count records only when references can save space.
fn occurrences(value: &Value, counts: &mut BTreeMap<String, usize>) {
    if let Value::Array(items) = value {
        let key = value.to_string();
        if key.len() > MIN_SHARED_LEN {
            *counts.entry(key).or_default() += 1;
        }
        for item in items {
            occurrences(item, counts);
        }
    }
}

fn intern(
    value: Value,
    counts: &BTreeMap<String, usize>,
    ids: &mut BTreeMap<String, usize>,
    records: &mut Vec<Value>,
) -> Value {
    let Value::Array(items) = &value else {
        return value;
    };
    let key = value.to_string();
    let shared = counts.get(&key).is_some_and(|count| *count > 1);
    if shared && let Some(id) = ids.get(&key) {
        return json!([-3, id]);
    }
    let row = Value::Array(
        items
            .iter()
            .cloned()
            .map(|item| intern(item, counts, ids, records))
            .collect(),
    );
    if shared {
        let id = records.len();
        ids.insert(key, id);
        records.push(row);
        json!([-3, id])
    } else {
        row
    }
}

/// Sort strings lexicographically and share prefixes between adjacent strings.
/// Keep indices stable. Measure prefix lengths in UTF-16 for browser String.slice.
fn sorted_strings(strings: &[String]) -> Vec<Value> {
    let mut sorted: Vec<_> = strings.iter().enumerate().collect();
    sorted.sort_by(|a, b| a.1.cmp(b.1));
    let mut previous = "";
    sorted
        .into_iter()
        .map(|(id, text)| {
            let prefix: String = previous
                .chars()
                .zip(text.chars())
                .take_while(|(a, b)| a == b)
                .map(|(ch, _)| ch)
                .collect();
            let row = json!([id, prefix.encode_utf16().count(), &text[prefix.len()..]]);
            previous = text;
            row
        })
        .collect()
}
