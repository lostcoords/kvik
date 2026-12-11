//! A small JSON parser for `package.json`: objects keep the order of their keys, as the conditions of `exports` need.

/// A JSON value. Booleans and numbers keep no payload: no field of `package.json` that kvik reads is one.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Json {
    Null,
    Other,
    String(String),
    Array(Vec<Json>),
    Object(Vec<(String, Json)>),
}

impl Json {
    /// The value of `key` of an object: the last one, as `JSON.parse` keeps it.
    pub(crate) fn get(&self, key: &str) -> Option<&Json> {
        match self {
            Self::Object(entries) => entries.iter().rev().find(|(name, _)| name == key).map(|(_, v)| v),
            _ => None,
        }
    }

    /// The text of a string.
    pub(crate) fn as_str(&self) -> Option<&str> {
        match self {
            Self::String(text) => Some(text),
            _ => None,
        }
    }
}

/// The value of the JSON text `text`, or `None` when it is no valid JSON.
pub(crate) fn parse(text: &str) -> Option<Json> {
    let mut parser = Parser(text.as_bytes());
    let value = parser.value(0)?;
    parser.space();
    parser.0.is_empty().then_some(value)
}

/// The depth past which a document counts as broken, so a deep nest cannot overflow the stack.
const MAX_DEPTH: usize = 512;

struct Parser<'t>(&'t [u8]);

impl Parser<'_> {
    fn space(&mut self) {
        let end = self
            .0
            .iter()
            .position(|b| !matches!(b, b' ' | b'\t' | b'\n' | b'\r'))
            .unwrap_or(self.0.len());
        self.0 = &self.0[end..];
    }

    fn eat(&mut self, byte: u8) -> bool {
        self.space();
        if let Some(rest) = self.0.strip_prefix(&[byte]) {
            self.0 = rest;
            true
        } else {
            false
        }
    }

    fn word(&mut self, word: &[u8], value: Json) -> Option<Json> {
        self.0 = self.0.strip_prefix(word)?;
        Some(value)
    }

    fn value(&mut self, depth: usize) -> Option<Json> {
        if depth > MAX_DEPTH {
            return None;
        }
        self.space();
        match *self.0.first()? {
            b'{' => {
                self.0 = &self.0[1..];
                let mut entries = Vec::new();
                if !self.eat(b'}') {
                    loop {
                        self.space();
                        let key = self.string()?;
                        if !self.eat(b':') {
                            return None;
                        }
                        entries.push((key, self.value(depth + 1)?));
                        if self.eat(b'}') {
                            break;
                        }
                        if !self.eat(b',') {
                            return None;
                        }
                    }
                }
                Some(Json::Object(entries))
            }
            b'[' => {
                self.0 = &self.0[1..];
                let mut items = Vec::new();
                if !self.eat(b']') {
                    loop {
                        items.push(self.value(depth + 1)?);
                        if self.eat(b']') {
                            break;
                        }
                        if !self.eat(b',') {
                            return None;
                        }
                    }
                }
                Some(Json::Array(items))
            }
            b'"' => self.string().map(Json::String),
            b't' => self.word(b"true", Json::Other),
            b'f' => self.word(b"false", Json::Other),
            b'n' => self.word(b"null", Json::Null),
            b'-' | b'0'..=b'9' => self.number().then_some(Json::Other),
            _ => None,
        }
    }

    fn digits(&mut self) -> usize {
        let count = self.0.iter().take_while(|b| b.is_ascii_digit()).count();
        self.0 = &self.0[count..];
        count
    }

    /// Skip a number of the JSON grammar: `-? (0 | [1-9][0-9]*) (. [0-9]+)? ([eE] [+-]? [0-9]+)?`.
    fn number(&mut self) -> bool {
        if let Some(rest) = self.0.strip_prefix(b"-") {
            self.0 = rest;
        }
        let leading_zero = self.0.first() == Some(&b'0');
        let integer = self.digits();
        if integer == 0 || (leading_zero && integer > 1) {
            return false;
        }
        if let Some(rest) = self.0.strip_prefix(b".") {
            self.0 = rest;
            if self.digits() == 0 {
                return false;
            }
        }
        if let Some(rest) = self.0.strip_prefix(b"e").or_else(|| self.0.strip_prefix(b"E")) {
            self.0 = rest
                .strip_prefix(b"+")
                .or_else(|| rest.strip_prefix(b"-"))
                .unwrap_or(rest);
            if self.digits() == 0 {
                return false;
            }
        }
        true
    }

    /// A string at the parser, with its escapes. A lone surrogate becomes U+FFFD.
    fn string(&mut self) -> Option<String> {
        self.0 = self.0.strip_prefix(b"\"")?;
        let mut text = Vec::new();
        loop {
            let (&byte, rest) = self.0.split_first()?;
            self.0 = rest;
            match byte {
                b'"' => return String::from_utf8(text).ok(),
                b'\\' => {
                    let (&escape, rest) = self.0.split_first()?;
                    self.0 = rest;
                    let character = match escape {
                        b'"' => '"',
                        b'\\' => '\\',
                        b'/' => '/',
                        b'b' => '\u{8}',
                        b'f' => '\u{c}',
                        b'n' => '\n',
                        b'r' => '\r',
                        b't' => '\t',
                        b'u' => {
                            let high = self.hex()?;
                            let low = (0xd800..0xdc00)
                                .contains(&high)
                                .then(|| self.0.strip_prefix(b"\\u").and_then(|s| hex4(s.get(..4)?)))
                                .flatten()
                                .filter(|low| (0xdc00..0xe000).contains(low));
                            if let Some(low) = low {
                                self.0 = &self.0[6..];
                                char::from_u32(0x10000 + ((high - 0xd800) << 10) + (low - 0xdc00))?
                            } else {
                                char::from_u32(high).unwrap_or('\u{fffd}')
                            }
                        }
                        _ => return None,
                    };
                    text.extend_from_slice(character.encode_utf8(&mut [0; 4]).as_bytes());
                }
                0..0x20 => return None,
                _ => text.push(byte),
            }
        }
    }

    fn hex(&mut self) -> Option<u32> {
        let (head, rest) = self.0.split_at_checked(4)?;
        self.0 = rest;
        hex4(head)
    }
}

fn hex4(bytes: &[u8]) -> Option<u32> {
    u32::from_str_radix(std::str::from_utf8(bytes).ok()?, 16).ok()
}

#[cfg(test)]
mod tests {
    use super::{Json, parse};

    #[test]
    fn an_object_keeps_the_order_of_its_keys_and_the_escapes_of_its_strings() {
        let parsed =
            parse(r#" { "b": [0, 1, -2.5e3, true, null], "a": "q\"é\ud83d\ude00\n", "c": {}, "c": 1 } "#).unwrap();
        let Json::Object(entries) = &parsed else {
            panic!("an object")
        };
        let keys: Vec<_> = entries.iter().map(|(key, _)| key.as_str()).collect();
        assert_eq!(keys, ["b", "a", "c", "c"]);
        assert_eq!(parsed.get("c"), Some(&Json::Other));
        assert_eq!(parsed.get("a").and_then(Json::as_str), Some("q\"é😀\n"));
    }

    #[test]
    fn a_broken_document_gives_none_and_a_lone_surrogate_gives_a_replacement() {
        assert_eq!(parse(r#""\ud800\u0061""#), Some(Json::String("\u{fffd}a".to_owned())));
        for text in [
            "",
            "{",
            r#"{"a" 1}"#,
            "[1,]",
            r#"{"a":1} x"#,
            "tru",
            r#""a\x""#,
            "01",
            "1.",
            "-",
            "1e",
            &"[".repeat(600),
        ] {
            assert_eq!(parse(text), None, "{text}");
        }
    }
}
