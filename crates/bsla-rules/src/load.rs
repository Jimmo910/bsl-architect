//! Each settings section has a module and a branch in parse.
use bsla_core::*;
use std::{fmt, path::Path};
use toml::Value;

macro_rules! decode {
    ($reader:expr, $key:expr, $value:expr, $expected:expr) => {
        $value
            .clone()
            .try_into()
            .map_err(|_: toml::de::Error| $reader.error($key, $expected))?
    };
}
macro_rules! assign {
    ($reader:expr, $key:expr, $value:expr, $target:expr) => {
        assign!($reader, $key, $value, $target, $target.expected())
    };
    ($reader:expr, $key:expr, $value:expr, $target:expr, $expected:expr) => {{
        fn typed<T>(_: &T, value: T) -> T {
            value
        }
        let decoded = typed(&$target, decode!($reader, $key, $value, $expected));
        if $target != decoded {
            let old = Value::try_from(&$target).map_err(|e| $reader.error($key, e.to_string()))?;
            let new = Value::try_from(&decoded).map_err(|e| $reader.error($key, e.to_string()))?;
            $reader.deviations.push(Deviation {
                key: $key.into(),
                default: compact(&old),
                value: compact(&new),
            });
        }
        $target = decoded;
    }};
}

trait Expected {
    fn expected(&self) -> &'static str;
}
macro_rules! expected {
    ($($ty:ty => $message:literal),* $(,)?) => {
        $(impl Expected for $ty {
            fn expected(&self) -> &'static str { $message }
        })*
    };
}
expected! {
    u32 => "expected an integer from 0 to 4294967295",
    f64 => "expected a number",
    u64 => "expected an integer from 0 to 18446744073709551615",
    bool => "expected a boolean (true or false)",
    Vec<String> => "expected a list of strings",
    Vec<TopicRule> => "expected a list of topic records",
    Vec<ByNameFunction> => "expected a list of function records",
    RuleLevel => "expected a severity string: off, info, warn, block",
}

fn quoted(text: &str) -> String {
    let mut result = String::from("\"");
    for ch in text.chars() {
        match ch {
            '"' => result.push_str("\\\""),
            '\\' => result.push_str("\\\\"),
            '\u{8}' => result.push_str("\\b"),
            '\t' => result.push_str("\\t"),
            '\n' => result.push_str("\\n"),
            '\u{c}' => result.push_str("\\f"),
            '\r' => result.push_str("\\r"),
            ch if ch.is_control() => result.push_str(&format!("\\u{:04x}", u32::from(ch))),
            ch => result.push(ch),
        }
    }
    result.push('"');
    result
}

fn compact(value: &Value) -> String {
    match value {
        Value::String(text) => quoted(text),
        Value::Array(items) => format!("[{}]", items.iter().map(compact).collect::<Vec<_>>().join(", ")),
        Value::Table(table) => format!(
            "{{{}}}",
            table
                .iter()
                .map(|(key, value)| format!("{} = {}", quoted(key), compact(value)))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        _ => value.to_string(),
    }
}

/// Effective settings and configured differences from defaults.
#[derive(Clone, Debug, PartialEq)]
pub struct LoadedSettings {
    pub settings: Settings,
    pub deviations: Vec<Deviation>,
    pub file: Option<String>,
}

/// Settings read or validation error with relative filename and key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingsError {
    pub file: String,
    pub key: String,
    pub reason: String,
}
impl fmt::Display for SettingsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: key {}: {}", self.file, self.key, self.reason)
    }
}
impl std::error::Error for SettingsError {}

/// Read settings relative to the root. Missing files use defaults.
/// Configured lists replace the entire default list.
pub fn load(repo_root: &Path, explicit: Option<&Path>) -> Result<LoadedSettings, SettingsError> {
    load_settings(repo_root, explicit, false, None)
}

/// Read base settings without contracts and use head subsystem quality settings.
pub fn load_base(
    repo_root: &Path,
    explicit: Option<&Path>,
    components: Option<&ComponentsSettings>,
) -> Result<LoadedSettings, SettingsError> {
    load_settings(repo_root, explicit, true, components)
}

fn load_settings(
    repo_root: &Path,
    explicit: Option<&Path>,
    skip_architecture: bool,
    components: Option<&ComponentsSettings>,
) -> Result<LoadedSettings, SettingsError> {
    let requested = explicit.unwrap_or_else(|| Path::new("bsl-architect.toml"));
    let repo_root = std::path::absolute(repo_root).map_err(|_| SettingsError {
        file: fs::rel_path(repo_root, requested),
        key: "<file>".into(),
        reason: "could not determine the absolute path to the repository root".into(),
    })?;
    let path = if requested.is_absolute() {
        requested.to_path_buf()
    } else {
        repo_root.join(requested)
    };
    let file = fs::rel_path(&repo_root, &path);
    let text = match fs::read_text(&path) {
        Ok(text) => text,
        Err(error) => {
            if error.chain().any(|cause| {
                cause
                    .downcast_ref::<std::io::Error>()
                    .is_some_and(|io| io.kind() == std::io::ErrorKind::NotFound)
            }) {
                return Ok(LoadedSettings {
                    settings: Settings {
                        components: components.cloned().unwrap_or_default(),
                        ..Default::default()
                    },
                    deviations: vec![],
                    file: None,
                });
            }
            return Err(SettingsError {
                file,
                key: "<file>".into(),
                reason: format!("Read error: {}", error.root_cause()),
            });
        }
    };
    parse_settings(&text, file, skip_architecture, components)
}

struct Reader {
    file: String,
    deviations: Vec<Deviation>,
}
impl Reader {
    fn error(&self, key: &str, reason: impl Into<String>) -> SettingsError {
        SettingsError {
            file: self.file.clone(),
            key: key.into(),
            reason: reason.into(),
        }
    }
    fn set_override(
        &mut self,
        key: &str,
        value: &Value,
        target: &mut Option<u32>,
    ) -> Result<(), SettingsError> {
        let decoded: u32 = decode!(self, key, value, 0_u32.expected());
        if *target != Some(decoded) {
            self.deviations.push(Deviation {
                key: key.into(),
                default: target.map(|v| v.to_string()).unwrap_or_else(|| "null".into()),
                value: decoded.to_string(),
            });
        }
        *target = Some(decoded);
        Ok(())
    }
    fn table<'a>(&self, key: &str, value: &'a Value) -> Result<&'a toml::Table, SettingsError> {
        value
            .as_table()
            .ok_or_else(|| self.error(key, "expected a TOML section"))
    }
    fn array_fields(&self, key: &str, value: &Value, fields: &[(&str, bool)]) -> Result<(), SettingsError> {
        let array = value
            .as_array()
            .ok_or_else(|| self.error(key, "expected a list"))?;
        for (index, item) in array.iter().enumerate() {
            let prefix = format!("{key}[{index}]");
            let table = self.table(&prefix, item)?;
            for (name, value) in table {
                let full = format!("{prefix}.{name}");
                let Some((_, string)) = fields.iter().find(|(field, _)| field == name) else {
                    return Err(self.error(&full, "unknown key"));
                };
                if *string {
                    let _: String = decode!(self, &full, value, "expected a string");
                } else if name == "argument" {
                    let _: u32 = decode!(self, &full, value, 0_u32.expected());
                } else {
                    let _: Vec<String> = decode!(self, &full, value, "expected a list of strings");
                }
            }
            for (name, _) in fields {
                if !table.contains_key(*name) {
                    return Err(self.error(&format!("{prefix}.{name}"), "required key missing"));
                }
            }
        }
        Ok(())
    }
}

macro_rules! sections {
    ($($name:literal => $module:ident = $path:literal),* $(,)?) => {
        $(#[path = $path] mod $module;)*
        fn parse_section(section: &str, reader: &mut Reader, value: &Value, settings: &mut Settings) -> Result<(), SettingsError> {
            match section {
                $($name => $module::parse(reader, value, settings),)*
                _ => Err(reader.error(section, "unknown section")),
            }
        }
    };
}
// Keep each section parser in its own module.
sections! {
    "projects" => projects = "sections/projects.rs",
    "thresholds" => thresholds = "sections/thresholds.rs",
    "rules" => rules = "sections/rules.rs",
    "public_api" => public_api = "sections/public_api.rs",
    "dynamic" => dynamic = "sections/dynamic.rs",
    "by_name" => by_name = "sections/by_name.rs",
    "external" => external = "sections/external.rs",
    "lsp" => lsp = "sections/lsp.rs",
    "topics" => topics = "sections/topics.rs",
    "history" => history = "sections/history.rs",
    "boundaries" => boundaries = "sections/boundaries.rs",

    "usage" => usage = "sections/usage.rs",
    "architecture" => architecture = "sections/architecture.rs",
    "components" => components = "sections/components.rs",
}

#[cfg(test)]
fn parse(text: &str, file: String) -> Result<LoadedSettings, SettingsError> {
    parse_settings(text, file, false, None)
}

fn parse_settings(
    text: &str,
    file: String,
    skip_architecture: bool,
    components: Option<&ComponentsSettings>,
) -> Result<LoadedSettings, SettingsError> {
    let mut reader = Reader {
        file,
        deviations: vec![],
    };
    let architecture_filtered;
    let text = if skip_architecture {
        architecture_filtered = crate::base_architecture::without_architecture(text);
        &architecture_filtered
    } else {
        text
    };
    let components_filtered;
    let text = if components.is_some() {
        components_filtered = crate::base_architecture::without_components(text);
        &components_filtered
    } else {
        text
    };
    let root: Value =
        toml::from_str(text).map_err(|e: toml::de::Error| reader.error("<TOML>", e.to_string()))?;
    let mut settings = Settings::default();
    for (section, value) in reader.table("<root>", &root)? {
        if section == "architecture" && skip_architecture || section == "components" && components.is_some() {
            continue;
        }
        parse_section(section, &mut reader, value, &mut settings)?;
    }
    if let Some(components) = components {
        settings.components = components.clone();
    }
    reader.deviations.sort_by(|a, b| a.key.cmp(&b.key));
    Ok(LoadedSettings {
        settings,
        deviations: reader.deviations,
        file: Some(reader.file),
    })
}
