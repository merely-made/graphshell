// Copyright 2026 Mark Alan Boykin
// SPDX-License-Identifier: MPL-2.0

pub(crate) fn record_values(
    prefix: &str,
    value: &serde_json::Value,
    values: &mut Vec<chirograph::CardValueV1>,
) {
    match value {
        serde_json::Value::Object(fields) => {
            for (label, value) in fields {
                let label = label.replace('_', " ");
                let label = if prefix.is_empty() {
                    label
                } else {
                    format!("{prefix} · {label}")
                };
                record_values(&label, value, values);
            }
        },
        serde_json::Value::Array(items) => {
            for (index, value) in items.iter().enumerate() {
                record_values(&format!("{prefix} {}", index + 1), value, values);
            }
        },
        serde_json::Value::Null => {},
        value => values.push(chirograph::CardValueV1 {
            label: prefix.into(),
            value: value
                .as_str()
                .map(str::to_owned)
                .unwrap_or_else(|| value.to_string()),
        }),
    }
}
