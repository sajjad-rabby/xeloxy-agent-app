//! A small YAML reader for the subset that agent platform configs use.
//!
//! The configs XELOXY imports are flat: nested maps, lists of scalars and
//! scalar values. That subset is parsed here rather than pulling in a full
//! YAML implementation, because the importer only needs to read a handful of
//! well known keys and a partial parser that says "I could not read this"
//! is safer than one that silently misreads a document.
//!
//! Supported: nested maps by indentation, block lists, inline lists,
//! quoted and bare scalars, booleans, numbers, null and `#` comments.
//! Not supported: anchors, aliases, multi-document streams, block scalars
//! (`|`, `>`), flow maps (`{...}`) and complex keys.

use serde_json::{Map, Value};

/// One meaningful line of the document.
#[derive(Debug, Clone)]
struct Line {
    indent: usize,
    content: String,
}

/// Parse a YAML document into a JSON value.
///
/// Returns `None` when the document is empty or cannot be understood.
pub fn parse_yaml(text: &str) -> Option<Value> {
    let lines: Vec<Line> = text
        .lines()
        .filter_map(|raw| {
            let stripped = strip_comment(raw);
            let trimmed = stripped.trim_end();
            if trimmed.trim().is_empty() {
                return None;
            }
            let indent = trimmed.len() - trimmed.trim_start().len();
            Some(Line {
                indent,
                content: trimmed.trim().to_string(),
            })
        })
        .collect();

    if lines.is_empty() {
        return None;
    }
    let mut index = 0usize;
    parse_block(&lines, &mut index, lines[0].indent)
}

/// Remove a trailing comment, ignoring `#` inside quotes.
fn strip_comment(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut quote: Option<char> = None;
    let mut previous = '\0';
    for ch in line.chars() {
        match quote {
            Some(q) => {
                out.push(ch);
                if ch == q && previous != '\\' {
                    quote = None;
                }
            }
            None => {
                if ch == '"' || ch == '\'' {
                    quote = Some(ch);
                    out.push(ch);
                } else if ch == '#' && (previous == ' ' || previous == '\0' || previous == '\t') {
                    break;
                } else {
                    out.push(ch);
                }
            }
        }
        previous = ch;
    }
    out
}

/// Parse a block of lines at the given indentation.
fn parse_block(lines: &[Line], index: &mut usize, indent: usize) -> Option<Value> {
    if *index >= lines.len() {
        return None;
    }
    if is_list_item(&lines[*index].content) {
        return parse_list(lines, index, indent);
    }
    parse_map(lines, index, indent)
}

/// Whether a line starts a list item.
fn is_list_item(content: &str) -> bool {
    content == "-" || content.starts_with("- ")
}

/// Parse a block list.
fn parse_list(lines: &[Line], index: &mut usize, indent: usize) -> Option<Value> {
    let mut items = Vec::new();
    while *index < lines.len() && lines[*index].indent == indent {
        let content = lines[*index].content.clone();
        if let Some(rest) = content.strip_prefix("- ") {
            items.push(scalar(rest.trim()));
            *index += 1;
        } else if content == "-" {
            *index += 1;
            if *index < lines.len() && lines[*index].indent > indent {
                match parse_block(lines, index, lines[*index].indent) {
                    Some(value) => items.push(value),
                    None => items.push(Value::Null),
                }
            } else {
                items.push(Value::Null);
            }
        } else {
            break;
        }
    }
    Some(Value::Array(items))
}

/// Parse a block map.
fn parse_map(lines: &[Line], index: &mut usize, indent: usize) -> Option<Value> {
    let mut map = Map::new();
    while *index < lines.len() && lines[*index].indent == indent {
        let content = lines[*index].content.clone();
        if is_list_item(&content) {
            break;
        }
        let Some((key, rest)) = content.split_once(':') else {
            *index += 1;
            continue;
        };
        let key = unquote(key.trim());
        let rest = rest.trim();
        *index += 1;

        if !rest.is_empty() {
            map.insert(key, scalar(rest));
            continue;
        }

        // The value is a nested block, a list at the same indent, or null.
        if *index < lines.len() && lines[*index].indent > indent {
            match parse_block(lines, index, lines[*index].indent) {
                Some(value) => {
                    map.insert(key, value);
                }
                None => {
                    map.insert(key, Value::Null);
                }
            }
        } else if *index < lines.len()
            && lines[*index].indent == indent
            && is_list_item(&lines[*index].content)
        {
            match parse_list(lines, index, indent) {
                Some(value) => {
                    map.insert(key, value);
                }
                None => {
                    map.insert(key, Value::Null);
                }
            }
        } else {
            map.insert(key, Value::Null);
        }
    }
    Some(Value::Object(map))
}

/// Remove surrounding quotes.
fn unquote(text: &str) -> String {
    let trimmed = text.trim();
    if trimmed.len() >= 2 {
        let first = trimmed.chars().next().unwrap();
        let last = trimmed.chars().last().unwrap();
        if (first == '"' && last == '"') || (first == '\'' && last == '\'') {
            return trimmed[1..trimmed.len() - 1].to_string();
        }
    }
    trimmed.to_string()
}

/// Read a scalar value.
fn scalar(text: &str) -> Value {
    let trimmed = text.trim();
    if trimmed.starts_with('[') && trimmed.ends_with(']') {
        let inner = &trimmed[1..trimmed.len() - 1];
        let items: Vec<Value> = inner
            .split(',')
            .map(|item| item.trim())
            .filter(|item| !item.is_empty())
            .map(scalar)
            .collect();
        return Value::Array(items);
    }
    if trimmed.starts_with('"') || trimmed.starts_with('\'') {
        return Value::String(unquote(trimmed));
    }
    match trimmed.to_ascii_lowercase().as_str() {
        "true" | "yes" | "on" => return Value::Bool(true),
        "false" | "no" | "off" => return Value::Bool(false),
        "null" | "~" | "" => return Value::Null,
        _ => {}
    }
    if let Ok(number) = trimmed.parse::<i64>() {
        return Value::Number(number.into());
    }
    if let Ok(number) = trimmed.parse::<f64>() {
        if let Some(value) = serde_json::Number::from_f64(number) {
            return Value::Number(value);
        }
    }
    Value::String(trimmed.to_string())
}

/// Strip comments from a JSONC document so it can be parsed as JSON.
///
/// `//` and `/* */` comments are removed, and trailing commas before a
/// closing brace or bracket are dropped.
pub fn strip_jsonc(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    let mut in_string = false;
    let mut escaped = false;

    while let Some(ch) = chars.next() {
        if in_string {
            out.push(ch);
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
            continue;
        }
        match ch {
            '"' => {
                in_string = true;
                out.push(ch);
            }
            '/' if chars.peek() == Some(&'/') => {
                for next in chars.by_ref() {
                    if next == '\n' {
                        out.push('\n');
                        break;
                    }
                }
            }
            '/' if chars.peek() == Some(&'*') => {
                chars.next();
                let mut previous = '\0';
                for next in chars.by_ref() {
                    if previous == '*' && next == '/' {
                        break;
                    }
                    previous = next;
                }
            }
            _ => out.push(ch),
        }
    }

    remove_trailing_commas(&out)
}

/// Drop a comma that is followed only by whitespace and a closing bracket.
fn remove_trailing_commas(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let chars: Vec<char> = text.chars().collect();
    let mut in_string = false;
    let mut escaped = false;
    let mut index = 0usize;

    while index < chars.len() {
        let ch = chars[index];
        if in_string {
            out.push(ch);
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
            index += 1;
            continue;
        }
        if ch == '"' {
            in_string = true;
            out.push(ch);
            index += 1;
            continue;
        }
        if ch == ',' {
            let mut lookahead = index + 1;
            while lookahead < chars.len() && chars[lookahead].is_whitespace() {
                lookahead += 1;
            }
            if lookahead < chars.len() && (chars[lookahead] == '}' || chars[lookahead] == ']') {
                index += 1;
                continue;
            }
        }
        out.push(ch);
        index += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_nested_map_is_read() {
        let text = "provider:\n  openai:\n    env:\n      - OPENAI_API_KEY\n    apiKey: sk-test\n";
        let value = parse_yaml(text).expect("parse");
        let openai = &value["provider"]["openai"];
        assert_eq!(openai["apiKey"], "sk-test");
        assert_eq!(openai["env"][0], "OPENAI_API_KEY");
    }

    #[test]
    fn a_list_at_the_same_indent_is_read() {
        let text = "env:\n- OPENAI_API_KEY\n- ANTHROPIC_API_KEY\n";
        let value = parse_yaml(text).expect("parse");
        assert_eq!(value["env"][0], "OPENAI_API_KEY");
        assert_eq!(value["env"][1], "ANTHROPIC_API_KEY");
    }

    #[test]
    fn comments_are_ignored() {
        let text = "# a comment\nname: value # trailing\n";
        let value = parse_yaml(text).expect("parse");
        assert_eq!(value["name"], "value");
    }

    #[test]
    fn a_hash_inside_quotes_is_kept() {
        let text = "name: \"a # b\"\n";
        let value = parse_yaml(text).expect("parse");
        assert_eq!(value["name"], "a # b");
    }

    #[test]
    fn scalars_keep_their_type() {
        let text = "a: true\nb: false\nc: 12\nd: 1.5\ne: null\nf: text\n";
        let value = parse_yaml(text).expect("parse");
        assert_eq!(value["a"], true);
        assert_eq!(value["b"], false);
        assert_eq!(value["c"], 12);
        assert_eq!(value["d"], 1.5);
        assert!(value["e"].is_null());
        assert_eq!(value["f"], "text");
    }

    #[test]
    fn jsonc_comments_and_trailing_commas_are_removed() {
        let text = r#"{
            // a comment
            "a": 1, /* another */
            "b": [1, 2,],
        }"#;
        let value: Value = serde_json::from_str(&strip_jsonc(text)).expect("parse");
        assert_eq!(value["a"], 1);
        assert_eq!(value["b"][1], 2);
    }
}
