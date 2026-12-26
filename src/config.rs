//! The configuration file: a small subset of TOML (sections, strings, numbers
//! and booleans), read over the built-in defaults in `config.toml`.

use std::collections::BTreeMap;
use std::fmt::Write;

pub const DEFAULTS: &str = include_str!("config.toml");

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Text(String),
    Number(f64),
    Bool(bool),
}

impl Value {
    fn parse(s: &str) -> Option<Value> {
        match s {
            "true" => return Some(Value::Bool(true)),
            "false" => return Some(Value::Bool(false)),
            _ => {}
        }
        if let Some((text, "")) = quoted(s) {
            return Some(Value::Text(text));
        }
        // Single quotes take everything literally, which suits Windows paths.
        if let Some(text) = s.strip_prefix('\'').and_then(|s| s.strip_suffix('\'')) {
            return (!text.contains('\'')).then(|| Value::Text(text.into()));
        }
        s.parse().ok().filter(|n: &f64| n.is_finite()).map(Value::Number)
    }

    pub fn json(&self) -> String {
        match self {
            Value::Text(s) => json_string(s),
            Value::Number(n) => n.to_string(),
            Value::Bool(b) => b.to_string(),
        }
    }

    fn same_kind(&self, other: &Value) -> bool {
        std::mem::discriminant(self) == std::mem::discriminant(other)
    }
}

type Section = BTreeMap<String, Value>;

pub struct Config {
    sections: BTreeMap<String, Section>,
    /// Problems found while reading, one per bad line. Bad lines are skipped,
    /// so a typo never stops the browser from opening.
    pub warnings: Vec<String>,
}

impl Config {
    pub fn parse(user: &str) -> Config {
        let mut config = Config { sections: BTreeMap::new(), warnings: Vec::new() };
        config.read(DEFAULTS, true);
        debug_assert!(config.warnings.is_empty(), "{:?}", config.warnings);
        // Older versions of Notepad start files with a byte order mark.
        config.read(user.trim_start_matches('\u{feff}'), false);
        config
    }

    fn read(&mut self, text: &str, defaults: bool) {
        let mut section = String::new();
        for (n, line) in text.lines().enumerate() {
            if let Err(problem) = self.read_line(line, &mut section, defaults) {
                self.warnings.push(format!("line {}: {problem}", n + 1));
            }
        }
    }

    fn read_line(&mut self, line: &str, section: &mut String, defaults: bool) -> Result<(), String> {
        let line = strip_comment(line).trim();
        if line.is_empty() {
            return Ok(());
        }
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            *section = name.trim().to_string();
            if defaults {
                self.sections.entry(section.clone()).or_default();
            }
            return if self.sections.contains_key(section) {
                Ok(())
            } else {
                Err(format!("unknown section [{section}]"))
            };
        }
        let Some(known) = self.sections.get_mut(section) else {
            return Err("ignored, because its section is unknown".into());
        };
        let (key, rest) = match quoted(line) {
            Some((key, rest)) => (key, rest.trim_start()),
            None => {
                let end = line.find('=').unwrap_or(line.len());
                (line[..end].trim().to_string(), &line[end..])
            }
        };
        let value = rest.strip_prefix('=').ok_or("expected key = value")?.trim();
        let value = Value::parse(value)
            .ok_or_else(|| format!("cannot read {value}; put text in \"quotes\", or in 'single quotes' if it has \\ in it"))?;
        match section.as_str() {
            "binds" => {
                let Value::Text(action) = &value else {
                    return Err("a bind needs an action in quotes".into());
                };
                if !is_action(action) {
                    return Err(format!("unknown action \"{action}\""));
                }
                known.insert(normalize_bind(&key)?, value);
            }
            "prefs" => {
                if matches!(value, Value::Number(n) if n.fract() != 0.0) {
                    return Err("preferences only take whole numbers; quote decimals".into());
                }
                known.insert(key, value);
            }
            _ if defaults => {
                known.insert(key, value);
            }
            _ => match known.get_mut(&key) {
                None => return Err(format!("unknown setting {key} in [{section}]")),
                Some(old) if !old.same_kind(&value) => {
                    return Err(format!("{key} should look like {}", old.json()))
                }
                Some(old) => *old = value,
            },
        }
        Ok(())
    }

    fn get(&self, section: &str, key: &str) -> &Value {
        &self.sections[section][key]
    }

    pub fn text(&self, section: &str, key: &str) -> &str {
        match self.get(section, key) {
            Value::Text(s) => s,
            other => unreachable!("{section}.{key} is {other:?}"),
        }
    }


    pub fn section(&self, name: &str) -> &Section {
        &self.sections[name]
    }

    /// Everything the shell needs, as a JSON object.
    pub fn json(&self) -> String {
        let mut out = String::from("{");
        for (name, section) in &self.sections {
            let _ = write!(out, "{}:{{", json_string(name));
            for (key, value) in section {
                let _ = write!(out, "{}:{},", json_string(key), value.json());
            }
            trim_comma(&mut out);
            out.push_str("},");
        }
        trim_comma(&mut out);
        out.push('}');
        out
    }
}

fn trim_comma(s: &mut String) {
    if s.ends_with(',') {
        s.pop();
    }
}

/// Escapes to plain ASCII, since the engine may read its startup file as Latin-1.
pub fn json_string(s: &str) -> String {
    let mut out = String::from("\"");
    for unit in s.encode_utf16() {
        match unit {
            0x22 | 0x5c => out.extend(['\\', unit as u8 as char]),
            0x20..=0x7e => out.push(unit as u8 as char),
            _ => {
                let _ = write!(out, "\\u{unit:04x}");
            }
        }
    }
    out.push('"');
    out
}

/// Reads a leading "quoted string" and returns it with whatever follows.
fn quoted(s: &str) -> Option<(String, &str)> {
    let mut out = String::new();
    let mut chars = s.strip_prefix('"')?.char_indices();
    while let Some((i, c)) = chars.next() {
        match c {
            '"' => return Some((out, &s[i + 2..])),
            '\\' => out.push(match chars.next()?.1 {
                'n' => '\n',
                't' => '\t',
                c @ ('"' | '\\') => c,
                _ => return None,
            }),
            c => out.push(c),
        }
    }
    None
}

fn strip_comment(line: &str) -> &str {
    let mut quote = None;
    let mut escaped = false;
    for (i, c) in line.char_indices() {
        match (quote, c) {
            _ if escaped => escaped = false,
            (Some('"'), '\\') => escaped = true,
            (Some(q), _) if c == q => quote = None,
            (None, '"' | '\'') => quote = Some(c),
            (None, '#') => return &line[..i],
            _ => {}
        }
    }
    line
}

const ACTIONS: &str = "none new close reopen url customize next previous fullscreen layout split promote bar \
    focus-left focus-down focus-up focus-right swap-left swap-down swap-up swap-right \
    resize-left resize-down resize-up resize-right";

fn is_action(action: &str) -> bool {
    ACTIONS.split_whitespace().any(|a| a == action)
        || ["workspace-", "send-"].iter().any(|prefix| {
            let n = action.strip_prefix(prefix).unwrap_or("");
            matches!(n.as_bytes(), [b'1'..=b'9'])
        })
}

/// Puts modifiers in the fixed order the shell builds them in.
fn normalize_bind(bind: &str) -> Result<String, String> {
    let lower = bind.to_lowercase();
    let mut parts: Vec<&str> = lower.split('+').map(str::trim).collect();
    let key = parts.pop().filter(|k| !k.is_empty()).ok_or("a bind needs a key")?;
    if let Some(bad) = parts.iter().find(|p| !["ctrl", "alt", "shift", "super"].contains(p)) {
        return Err(format!("unknown modifier \"{bad}\""));
    }
    let mut out = String::new();
    for modifier in ["ctrl", "alt", "shift", "super"] {
        if parts.contains(&modifier) {
            out += modifier;
            out.push('+');
        }
    }
    Ok(out + key)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_valid_and_user_values_win() {
        let config = Config::parse("[layout]\ngap_in = 0 # none\ndefault = \"master\"");
        assert!(config.warnings.is_empty(), "{:?}", config.warnings);
        assert_eq!(config.get("layout", "gap_in"), &Value::Number(0.0));
        assert_eq!(config.text("layout", "default"), "master");
        assert_eq!(config.text("style", "accent"), "#89b4fa", "# inside quotes is not a comment");
    }

    #[test]
    fn windows_files_and_paths_work() {
        let text = "\u{feff}[general]\r\nengine = 'C:\\new\\Fire#fox' # mine\r\n";
        let config = Config::parse(text);
        assert!(config.warnings.is_empty(), "{:?}", config.warnings);
        assert_eq!(config.text("general", "engine"), "C:\\new\\Fire#fox");
        let wrong = Config::parse("[general]\nengine = \"C:\\Program Files\"");
        assert!(wrong.warnings[0].contains("'single quotes'"), "{:?}", wrong.warnings);
    }

    #[test]
    fn mistakes_are_reported_by_line_and_skipped() {
        let config = Config::parse(
            "[layout]\ngap_in = \"big\"\ngpa = 1\nmax_tiles = 3\nnonsense\n[nope]\nx = 1\n\
             [binds]\n\"hyper+a\" = \"new\"\n\"alt+a\" = \"fly\"\n\"alt+0\" = \"workspace-0\"",
        );
        let lines: Vec<_> =
            config.warnings.iter().map(|w| w.split(':').next().unwrap()).collect();
        let expected = [2, 3, 5, 6, 7, 9, 10, 11].map(|n| format!("line {n}"));
        assert_eq!(lines, expected, "{:?}", config.warnings);
        assert_eq!(config.get("layout", "max_tiles"), &Value::Number(3.0));
    }

    #[test]
    fn binds_are_normalized_so_overrides_replace_defaults() {
        let config = Config::parse("[binds]\n\"Shift+ALT+H\" = \"none\"");
        assert_eq!(config.text("binds", "alt+shift+h"), "none");
    }

    #[test]
    fn json_is_ascii_and_escaped() {
        assert_eq!(json_string("a\"\\\né"), r#""a\"\\\u000a\u00e9""#);
        assert!(Config::parse("").json().starts_with(r#"{"binds":{"alt+1":"workspace-1","#));
    }
}
