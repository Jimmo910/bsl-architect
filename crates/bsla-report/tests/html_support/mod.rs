//! Independent reader for the HTML page tables.
use serde_json::{Value, json};

/// Read the contents of the report script.
pub fn embedded(html: &str) -> &str {
    html.split_once("<script type=\"application/json\" id=\"report\">")
        .unwrap()
        .1
        .split_once("</script>")
        .unwrap()
        .0
}

/// Read a nonnegative table index.
pub fn index(value: &Value) -> usize {
    usize::try_from(value.as_u64().unwrap()).unwrap()
}

/// Decode strings in order from the UTF-16 prefix length shared with the previous string and the suffix.
pub fn string_rows(packed: &Value) -> Vec<(usize, String)> {
    let mut previous = String::new();
    packed["strings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| {
            let prefix: Vec<_> = previous.encode_utf16().take(index(&row[1])).collect();
            previous = String::from_utf16(&prefix).unwrap() + row[2].as_str().unwrap();
            (index(&row[0]), previous.clone())
        })
        .collect()
}

fn decode(value: &Value, packed: &Value) -> Value {
    if let Some(n) = value.as_i64().filter(|n| *n < 0) {
        return packed["strings"][usize::try_from(-n - 1).unwrap()].clone();
    }
    let Some(row) = value.as_array() else {
        return value.clone();
    };
    match row[0].as_i64().unwrap() {
        -2 => row[1].clone(),
        -3 => decode(&packed["records"][index(&row[1])], packed),
        -1 => Value::Array(row[1..].iter().map(|v| decode(v, packed)).collect()),
        layout => Value::Object(
            packed["layouts"][usize::try_from(layout).unwrap()]
                .as_array()
                .unwrap()
                .iter()
                .zip(&row[1..])
                .map(|(key, v)| (key.as_str().unwrap().into(), decode(v, packed)))
                .collect(),
        ),
    }
}

// Read the tables independently and compare counts and records with the page definitions.
pub fn page(html: &str) -> Value {
    let mut packed: Value = serde_json::from_str(embedded(html)).unwrap();
    let mut strings = vec![Value::Null; packed["strings"].as_array().unwrap().len()];
    for (id, text) in string_rows(&packed) {
        strings[id] = json!(text);
    }
    packed["strings"] = json!(strings);
    let mut model = decode(&packed["data"], &packed);
    for side in ["head", "base"] {
        if let Some(modules) = model
            .get_mut(side)
            .and_then(|side| side.get_mut("modules"))
            .and_then(Value::as_array_mut)
        {
            for module in modules {
                if let Some(methods) = module.get_mut("methods").and_then(Value::as_array_mut) {
                    for method in methods {
                        method["label"] = json!(
                            method["label"]
                                .as_array()
                                .unwrap()
                                .iter()
                                .map(|p| p.as_str().unwrap())
                                .collect::<String>()
                        );
                    }
                }
            }
        }
    }
    model
}
