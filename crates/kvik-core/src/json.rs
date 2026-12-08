//! A small JSON parser for `package.json`: objects keep the order of their keys, as the conditions of `exports` need.

/// A JSON value. A number keeps no value: no field of `package.json` that kvik reads is a number.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Json {
    Null,
    Bool(bool),
    Number,
    String(String),
    Array(Vec<Json>),
    Object(Vec<(String, Json)>),
}

impl Json {
    /// The value of `key` of an object: the last one, as `JSON.parse` keeps it.
    pub(crate) fn get(&self, key: &str) -> Option<&Json> {
        match self {
            Self::Object(entries) => entries
                .iter()
                .rev()
                .find(|(name, _)| name == key)
                .map(|(_, value)| value),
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
    let mut parser = Parser {
        bytes: text.as_bytes(),
        at: 0,
    };
    let value = parser.value(0)?;
    parser.space();
    (parser.at == parser.bytes.len()).then_some(value)
}

/// The depth past which a document counts as broken, so a deep nest cannot overflow the stack.
const MAX_DEPTH: usize = 512;

struct Parser<'t> {
    bytes: &'t [u8],
    at: usize,
}

impl Parser<'_> {
    fn space(&mut self) {
        while self
            .bytes
            .get(self.at)
            .is_some_and(|byte| matches!(byte, b' ' | b'\t' | b'\n' | b'\r'))
        {
            self.at += 1;
        }
    }

    fn eat(&mut self, byte: u8) -> bool {
        self.space();
        let found = self.bytes.get(self.at) == Some(&byte);
        if found {
            self.at += 1;
        }
        found
    }

    fn word(&mut self, word: &[u8], value: Json) -> Option<Json> {
        self.bytes[self.at..].starts_with(word).then(|| {
            self.at += word.len();
            value
        })
    }

    fn value(&mut self, depth: usize) -> Option<Json> {
        if depth > MAX_DEPTH {
            return None;
        }
        self.space();
        match *self.bytes.get(self.at)? {
            b'{' => {
                self.at += 1;
                let mut entries = Vec::new();
                if self.eat(b'}') {
                    return Some(Json::Object(entries));
                }
                loop {
                    self.space();
                    let key = self.string()?;
                    if !self.eat(b':') {
                        return None;
                    }
                    entries.push((key, self.value(depth + 1)?));
                    if self.eat(b'}') {
                        return Some(Json::Object(entries));
                    }
                    if !self.eat(b',') {
                        return None;
                    }
                }
            }
            b'[' => {
                self.at += 1;
                let mut items = Vec::new();
                if self.eat(b']') {
                    return Some(Json::Array(items));
                }
                loop {
                    items.push(self.value(depth + 1)?);
                    if self.eat(b']') {
                        return Some(Json::Array(items));
                    }
                    if !self.eat(b',') {
                        return None;
                    }
                }
            }
            b'"' => self.string().map(Json::String),
            b't' => self.word(b"true", Json::Bool(true)),
            b'f' => self.word(b"false", Json::Bool(false)),
            b'n' => self.word(b"null", Json::Null),
            b'-' | b'0'..=b'9' => self.number().then_some(Json::Number),
            _ => None,
        }
    }

    /// Skip a number of the JSON grammar: `-? (0 | [1-9][0-9]*) (. [0-9]+)? ([eE] [+-]? [0-9]+)?`.
    fn number(&mut self) -> bool {
        let digits = |parser: &mut Self| {
            let start = parser.at;
            while parser.bytes.get(parser.at).is_some_and(u8::is_ascii_digit) {
                parser.at += 1;
            }
            parser.at - start
        };
        if self.bytes.get(self.at) == Some(&b'-') {
            self.at += 1;
        }
        let leading_zero = self.bytes.get(self.at) == Some(&b'0');
        let integer = digits(self);
        if integer == 0 || (leading_zero && integer > 1) {
            return false;
        }
        if self.bytes.get(self.at) == Some(&b'.') {
            self.at += 1;
            if digits(self) == 0 {
                return false;
            }
        }
        if matches!(self.bytes.get(self.at), Some(b'e' | b'E')) {
            self.at += 1;
            if matches!(self.bytes.get(self.at), Some(b'+' | b'-')) {
                self.at += 1;
            }
            if digits(self) == 0 {
                return false;
            }
        }
        true
    }

    /// A string at the parser, with its escapes. A lone surrogate, which a Rust string cannot hold, becomes U+FFFD.
    fn string(&mut self) -> Option<String> {
        if self.bytes.get(self.at) != Some(&b'"') {
            return None;
        }
        self.at += 1;
        let mut text = Vec::new();
        loop {
            let byte = *self.bytes.get(self.at)?;
            self.at += 1;
            match byte {
                b'"' => return String::from_utf8(text).ok(),
                b'\\' => {
                    let escape = *self.bytes.get(self.at)?;
                    self.at += 1;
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
                            let low = self.bytes[self.at..]
                                .starts_with(b"\\u")
                                .then(|| self.bytes.get(self.at + 2..self.at + 6))
                                .flatten()
                                .and_then(|digits| u32::from_str_radix(std::str::from_utf8(digits).ok()?, 16).ok())
                                .filter(|low| (0xdc00..0xe000).contains(low));
                            match low {
                                Some(low) if (0xd800..0xdc00).contains(&high) => {
                                    self.at += 6;
                                    char::from_u32(0x10000 + ((high - 0xd800) << 10) + (low - 0xdc00))?
                                }
                                _ => char::from_u32(high).unwrap_or('\u{fffd}'),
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
        let digits = std::str::from_utf8(self.bytes.get(self.at..self.at + 4)?).ok()?;
        self.at += 4;
        u32::from_str_radix(digits, 16).ok()
    }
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
        assert_eq!(parsed.get("c"), Some(&Json::Number));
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
