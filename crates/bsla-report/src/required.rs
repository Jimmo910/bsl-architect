//! Identify missing fields when reading enum variants.
use serde_json::Value;

/// Locate a missing required field for schema diagnostics, including enum variants.
pub fn missing_field(value: &Value) -> Option<String> {
    let root: Value = serde_json::from_str(crate::schema()).ok()?;
    missing(value, &root["$defs"]["Report"], &root)
}

fn missing(value: &Value, node: &Value, root: &Value) -> Option<String> {
    if let Some(reference) = node.get("$ref").and_then(Value::as_str) {
        return missing(value, root.pointer(reference.strip_prefix('#')?)?, root);
    }
    if let Some(variants) = node.get("anyOf").and_then(Value::as_array) {
        let variant = variants
            .iter()
            .find(|v| (v["type"] == "null") == value.is_null())?;
        return missing(value, variant, root);
    }
    if let Some(variants) = node.get("oneOf").and_then(Value::as_array) {
        let variants: Vec<_> = variants
            .iter()
            .map(|v| {
                v.get("$ref")
                    .and_then(Value::as_str)
                    .and_then(|r| r.strip_prefix('#'))
                    .and_then(|p| root.pointer(p))
                    .unwrap_or(v)
            })
            .collect();
        let variant = variants.iter().find(|v| {
            v.get("properties")
                .and_then(Value::as_object)
                .is_some_and(|fields| {
                    fields.iter().all(|(field, schema)| {
                        schema.get("const").map_or_else(
                            || value.get(field).is_some(),
                            |constant| value.get(field) == Some(constant),
                        )
                    })
                })
        });
        let tagged_variant = variants.iter().find(|v| {
            v.get("properties")
                .and_then(Value::as_object)
                .is_some_and(|fields| {
                    fields.values().any(|schema| schema.get("const").is_some())
                        && fields.iter().all(|(field, schema)| {
                            schema
                                .get("const")
                                .is_none_or(|constant| value.get(field) == Some(constant))
                        })
                })
        });
        if let Some(variant) = tagged_variant.or(variant) {
            return missing(value, variant, root);
        }
        if variants.iter().all(|variant| {
            variant
                .get("properties")
                .and_then(Value::as_object)
                .is_some_and(|fields| fields.values().all(|schema| schema.get("const").is_none()))
        }) {
            // Losing the external tag leaves an empty object with no variant information.
            let alternatives: std::collections::BTreeSet<_> = variants
                .iter()
                .filter_map(|v| v.get("required").and_then(Value::as_array))
                .flatten()
                .filter_map(Value::as_str)
                .collect();
            return Some(alternatives.into_iter().collect::<Vec<_>>().join("|"));
        }
        // An unknown tag is distinct from a missing field.
        return variants.iter().find_map(|variant| {
            variant
                .get("properties")?
                .as_object()?
                .iter()
                .find_map(|(field, schema)| {
                    (schema.get("const").is_some() && value.get(field).is_none()).then(|| field.clone())
                })
        });
    }
    if let Some(fields) = value.as_object() {
        if let Some(required) = node.get("required").and_then(Value::as_array) {
            for field in required.iter().filter_map(Value::as_str) {
                if !fields.contains_key(field) {
                    return Some(field.into());
                }
            }
        }
        for (field, child) in fields {
            let schema = node
                .get("properties")
                .and_then(|p| p.get(field))
                .or_else(|| node.get("additionalProperties"));
            if let Some(schema) = schema {
                if let Some(field) = missing(child, schema, root) {
                    return Some(field);
                }
            }
        }
    } else if let Some(items) = value.as_array() {
        for (index, child) in items.iter().enumerate() {
            if let Some(schema) = node
                .get("prefixItems")
                .and_then(|p| p.get(index))
                .or_else(|| node.get("items"))
            {
                if let Some(field) = missing(child, schema, root) {
                    return Some(field);
                }
            }
        }
    }
    None
}
