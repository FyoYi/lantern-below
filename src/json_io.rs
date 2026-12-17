use std::fmt::Write as _;

#[derive(Clone, Debug, PartialEq)]
pub enum JsonValue {
    Null,
    Bool(bool),
    Number(f64),
    String(String),
    Array(Vec<JsonValue>),
    Object(Vec<(String, JsonValue)>),
}

impl JsonValue {
    /// Merge only fields that changed in the typed editor. Preserve sparse files,
    /// unknown fields, and the original precision of unedited arrays and numbers.
    pub fn save_changes(&self, path: &std::path::Path, previous: &Self) -> std::io::Result<()> {
        use std::fs;
        let mut root = match fs::read_to_string(path) {
            Ok(raw) => Self::parse(&raw).ok_or_else(|| std::io::Error::other("invalid JSON"))?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => self.clone(),
            Err(e) => return Err(e),
        };
        if !matches!(root, Self::Object(_)) {
            return Err(std::io::Error::other("expected JSON object"));
        }
        if path.exists() && self == previous {
            return Ok(());
        }
        root.merge_changes(previous, self);
        let temp = path.with_extension("json.tmp");
        fs::write(&temp, root.to_pretty_string())?;
        fs::rename(temp, path)
    }

    fn merge_changes(&mut self, old: &Self, new: &Self) {
        if old == new { return; }
        match (self, old, new) {
            (Self::Object(dst), Self::Object(before), Self::Object(after)) => {
                dst.retain(|(key, _)| !before.iter().any(|(k, _)| k == key) || new.get(key).is_some());
                for (key, value) in after {
                    if old.get(key) == Some(value) { continue; }
                    if let Some((_, item)) = dst.iter_mut().find(|(k, _)| k == key) {
                        item.merge_changes(old.get(key).unwrap_or(&Self::Null), value);
                    } else {
                        dst.push((key.clone(), value.clone()));
                    }
                }
            }
            (Self::Array(dst), Self::Array(before), Self::Array(after))
                if dst.len() == after.len() && before.len() == after.len() => {
                for ((item, a), b) in dst.iter_mut().zip(before).zip(after) {
                    item.merge_changes(a, b);
                }
            }
            (dst, _, value) => *dst = value.clone(),
        }
    }

    pub fn as_f32(&self) -> Option<f32> {
        match self {
            Self::Number(n) if n.is_finite() => Some(*n as f32),
            _ => None,
        }
    }

    pub fn as_u32(&self) -> Option<u32> {
        match self {
            Self::Number(n) if n.is_finite() && *n >= 0.0 => Some(n.round() as u32),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Self::Bool(b) => Some(*b),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::String(s) => Some(s.as_str()),
            _ => None,
        }
    }

    pub fn as_array(&self) -> Option<&[JsonValue]> {
        match self {
            Self::Array(items) => Some(items.as_slice()),
            _ => None,
        }
    }

    pub fn get(&self, key: &str) -> Option<&JsonValue> {
        match self {
            Self::Object(entries) => entries.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    pub fn f32_field(&self, key: &str) -> Option<f32> {
        self.get(key).and_then(Self::as_f32)
    }

    pub fn bool_field(&self, key: &str) -> Option<bool> {
        self.get(key).and_then(Self::as_bool)
    }

    pub fn parse(input: &str) -> Option<Self> {
        let mut p = Parser {
            bytes: input.as_bytes(),
            pos: 0,
        };
        let val = p.parse_value()?;
        p.skip_ws();
        (p.pos == p.bytes.len()).then_some(val)
    }

    pub fn to_pretty_string(&self) -> String {
        let mut out = String::new();
        self.write_pretty(&mut out, 0);
        out.push('\n');
        out
    }

    fn write_pretty(&self, out: &mut String, indent: usize) {
        match self {
            Self::Null => out.push_str("null"),
            Self::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
            Self::Number(n) => {
                if !n.is_finite() {
                    out.push('0');
                } else if f64::from(*n as f32) == *n {
                    // Shortest round-tripping decimal for edited gameplay values.
                    let _ = write!(out, "{}", *n as f32);
                } else {
                    let _ = write!(out, "{n}");
                }
            }
            Self::String(s) => write_escaped_str(out, s),
            Self::Array(items) => {
                if items.is_empty() {
                    out.push_str("[]");
                    return;
                }
                let flat = items
                    .iter()
                    .all(|v| !matches!(v, Self::Object(_) | Self::Array(_)))
                    && items.len() <= 8;
                if flat {
                    out.push('[');
                    for (idx, item) in items.iter().enumerate() {
                        if idx > 0 {
                            out.push_str(", ");
                        }
                        item.write_pretty(out, 0);
                    }
                    out.push(']');
                    return;
                }
                out.push_str("[\n");
                for (idx, item) in items.iter().enumerate() {
                    push_indent(out, indent + 2);
                    item.write_pretty(out, indent + 2);
                    if idx + 1 < items.len() {
                        out.push(',');
                    }
                    out.push('\n');
                }
                push_indent(out, indent);
                out.push(']');
            }
            Self::Object(entries) => {
                if entries.is_empty() {
                    out.push_str("{}");
                    return;
                }
                out.push_str("{\n");
                for (idx, (k, v)) in entries.iter().enumerate() {
                    push_indent(out, indent + 2);
                    write_escaped_str(out, k);
                    out.push_str(": ");
                    v.write_pretty(out, indent + 2);
                    if idx + 1 < entries.len() {
                        out.push(',');
                    }
                    out.push('\n');
                }
                push_indent(out, indent);
                out.push('}');
            }
        }
    }
}

fn push_indent(out: &mut String, indent: usize) {
    for _ in 0..indent {
        out.push(' ');
    }
}

fn write_escaped_str(out: &mut String, s: &str) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

struct Parser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Parser<'a> {
    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn skip_ws(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\n' | b'\r' | b'\t')) {
            self.pos += 1;
        }
    }

    fn eat(&mut self, ch: u8) -> bool {
        self.skip_ws();
        if self.peek() == Some(ch) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn parse_value(&mut self) -> Option<JsonValue> {
        self.skip_ws();
        match self.peek()? {
            b'{' => self.parse_object(),
            b'[' => self.parse_array(),
            b'"' => self.parse_string().map(JsonValue::String),
            b't' => self.expect_bytes(b"true").then_some(JsonValue::Bool(true)),
            b'f' => self.expect_bytes(b"false").then_some(JsonValue::Bool(false)),
            b'n' => self.expect_bytes(b"null").then_some(JsonValue::Null),
            b'-' | b'0'..=b'9' => self.parse_number(),
            _ => None,
        }
    }

    fn expect_bytes(&mut self, lit: &[u8]) -> bool {
        if self.bytes[self.pos..].starts_with(lit) {
            self.pos += lit.len();
            true
        } else {
            false
        }
    }

    fn parse_number(&mut self) -> Option<JsonValue> {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        let mut digits = false;
        while matches!(self.peek(), Some(b'0'..=b'9')) {
            digits = true;
            self.pos += 1;
        }
        if !digits {
            return None;
        }
        if self.peek() == Some(b'.') {
            self.pos += 1;
            let mut frac = false;
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                frac = true;
                self.pos += 1;
            }
            if !frac {
                return None;
            }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.pos += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.pos += 1;
            }
            let mut exp = false;
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                exp = true;
                self.pos += 1;
            }
            if !exp {
                return None;
            }
        }
        let text = std::str::from_utf8(&self.bytes[start..self.pos]).ok()?;
        let num = text.parse::<f64>().ok()?;
        num.is_finite().then_some(JsonValue::Number(num))
    }

    fn parse_string(&mut self) -> Option<String> {
        if self.peek() != Some(b'"') {
            return None;
        }
        self.pos += 1;
        let mut out = String::new();
        while let Some(b) = self.peek() {
            if b == b'"' {
                self.pos += 1;
                return Some(out);
            }
            if b == b'\\' {
                self.pos += 1;
                let esc = self.peek()?;
                self.pos += 1;
                match esc {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    b'b' => out.push('\u{0008}'),
                    b'f' => out.push('\u{000C}'),
                    b'u' => {
                        let hex = self.bytes.get(self.pos..self.pos + 4)?;
                        let s = std::str::from_utf8(hex).ok()?;
                        let code = u32::from_str_radix(s, 16).ok()?;
                        self.pos += 4;
                        let code = if (0xd800..=0xdbff).contains(&code) {
                            if !self.expect_bytes(b"\\u") {
                                return None;
                            }
                            let low = u32::from_str_radix(
                                std::str::from_utf8(self.bytes.get(self.pos..self.pos + 4)?)
                                    .ok()?,
                                16,
                            )
                            .ok()?;
                            self.pos += 4;
                            if !(0xdc00..=0xdfff).contains(&low) {
                                return None;
                            }
                            0x10000 + ((code - 0xd800) << 10) + low - 0xdc00
                        } else {
                            code
                        };
                        out.push(char::from_u32(code)?);
                    }
                    _ => return None,
                }
            } else {
                let slice = std::str::from_utf8(&self.bytes[self.pos..]).ok()?;
                let ch = slice.chars().next()?;
                out.push(ch);
                self.pos += ch.len_utf8();
            }
        }
        None
    }

    fn parse_array(&mut self) -> Option<JsonValue> {
        if !self.eat(b'[') {
            return None;
        }
        let mut items = Vec::new();
        self.skip_ws();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Some(JsonValue::Array(items));
        }
        loop {
            items.push(self.parse_value()?);
            if self.eat(b']') {
                return Some(JsonValue::Array(items));
            }
            if !self.eat(b',') {
                return None;
            }
        }
    }

    fn parse_object(&mut self) -> Option<JsonValue> {
        if !self.eat(b'{') {
            return None;
        }
        let mut entries = Vec::new();
        self.skip_ws();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Some(JsonValue::Object(entries));
        }
        loop {
            self.skip_ws();
            let key = self.parse_string()?;
            if !self.eat(b':') {
                return None;
            }
            let val = self.parse_value()?;
            entries.push((key, val));
            if self.eat(b'}') {
                return Some(JsonValue::Object(entries));
            }
            if !self.eat(b',') {
                return None;
            }
        }
    }
}
