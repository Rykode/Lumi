//! A small JSON reader, enough to pull numbers and strings out of the log lines AI tools write.

#[derive(Clone, Debug, PartialEq)]
pub enum Json {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<Json>),
    Obj(Vec<(String, Json)>),
}

impl Json {
    pub fn get(&self, key: &str) -> Option<&Json> {
        match self {
            Json::Obj(fields) => fields.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    /// Follows `a.b.c` through nested objects.
    pub fn path(&self, path: &str) -> Option<&Json> {
        path.split('.').try_fold(self, |at, key| at.get(key))
    }

    pub fn num(&self) -> Option<f64> {
        if let Json::Num(n) = self { Some(*n) } else { None }
    }

    pub fn str(&self) -> Option<&str> {
        if let Json::Str(s) = self { Some(s) } else { None }
    }
}

pub fn parse(text: &str) -> Option<Json> {
    let mut p = Parser { b: text.as_bytes(), i: 0, depth: 0 };
    let value = p.value()?;
    p.space();
    (p.i == p.b.len()).then_some(value)
}

struct Parser<'a> {
    b: &'a [u8],
    i: usize,
    depth: u32,
}

impl Parser<'_> {
    fn space(&mut self) {
        while self.i < self.b.len() && self.b[self.i].is_ascii_whitespace() {
            self.i += 1;
        }
    }

    fn eat(&mut self, c: u8) -> Option<()> {
        self.space();
        (self.b.get(self.i) == Some(&c)).then(|| self.i += 1)
    }

    fn word(&mut self, w: &str, v: Json) -> Option<Json> {
        self.b[self.i..].starts_with(w.as_bytes()).then(|| {
            self.i += w.len();
            v
        })
    }

    fn value(&mut self) -> Option<Json> {
        self.space();
        self.depth += 1;
        // Logs nest a few levels; anything much deeper is not something to follow.
        let out = if self.depth > 64 {
            None
        } else {
            match *self.b.get(self.i)? {
                b'{' => self.object(),
                b'[' => self.array(),
                b'"' => self.string().map(Json::Str),
                b't' => self.word("true", Json::Bool(true)),
                b'f' => self.word("false", Json::Bool(false)),
                b'n' => self.word("null", Json::Null),
                _ => self.number(),
            }
        };
        self.depth -= 1;
        out
    }

    fn number(&mut self) -> Option<Json> {
        let start = self.i;
        while self.i < self.b.len() && matches!(self.b[self.i], b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9') {
            self.i += 1;
        }
        std::str::from_utf8(&self.b[start..self.i]).ok()?.parse().ok().map(Json::Num)
    }

    fn string(&mut self) -> Option<String> {
        self.eat(b'"')?;
        let mut out = Vec::new();
        loop {
            match *self.b.get(self.i)? {
                b'"' => {
                    self.i += 1;
                    return String::from_utf8(out).ok();
                }
                b'\\' => {
                    let e = *self.b.get(self.i + 1)?;
                    self.i += 2;
                    match e {
                        b'n' => out.push(b'\n'),
                        b't' => out.push(b'\t'),
                        b'r' => out.push(b'\r'),
                        b'b' => out.push(8),
                        b'f' => out.push(12),
                        b'u' => {
                            let hex = std::str::from_utf8(self.b.get(self.i..self.i + 4)?).ok()?;
                            let unit = u16::from_str_radix(hex, 16).ok()?;
                            self.i += 4;
                            let mut c = char::REPLACEMENT_CHARACTER;
                            if (0xD800..0xDC00).contains(&unit) && self.b.get(self.i..self.i + 2) == Some(b"\\u") {
                                let low = std::str::from_utf8(self.b.get(self.i + 2..self.i + 6)?).ok().and_then(|h| u16::from_str_radix(h, 16).ok());
                                if let Some(Ok(pair)) = low.map(|l| char::decode_utf16([unit, l]).next().unwrap_or(Ok('?'))) {
                                    c = pair;
                                    self.i += 6;
                                }
                            } else if let Some(ch) = char::from_u32(unit as u32) {
                                c = ch;
                            }
                            let mut buf = [0u8; 4];
                            out.extend_from_slice(c.encode_utf8(&mut buf).as_bytes());
                        }
                        other => out.push(other),
                    }
                }
                c => {
                    out.push(c);
                    self.i += 1;
                }
            }
        }
    }

    fn array(&mut self) -> Option<Json> {
        self.eat(b'[')?;
        let mut items = Vec::new();
        self.space();
        if self.b.get(self.i) == Some(&b']') {
            self.i += 1;
            return Some(Json::Arr(items));
        }
        loop {
            items.push(self.value()?);
            self.space();
            match *self.b.get(self.i)? {
                b',' => self.i += 1,
                b']' => {
                    self.i += 1;
                    return Some(Json::Arr(items));
                }
                _ => return None,
            }
        }
    }

    fn object(&mut self) -> Option<Json> {
        self.eat(b'{')?;
        let mut fields = Vec::new();
        self.space();
        if self.b.get(self.i) == Some(&b'}') {
            self.i += 1;
            return Some(Json::Obj(fields));
        }
        loop {
            self.space();
            let key = self.string()?;
            self.eat(b':')?;
            fields.push((key, self.value()?));
            self.space();
            match *self.b.get(self.i)? {
                b',' => self.i += 1,
                b'}' => {
                    self.i += 1;
                    return Some(Json::Obj(fields));
                }
                _ => return None,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_nested_objects_numbers_and_strings() {
        let j = parse(r#" {"a": {"b": [1, 2.5, -3e2], "c": "x\nyé😀"}, "t": true, "n": null} "#).unwrap();
        assert_eq!(j.path("a.c").unwrap().str(), Some("x\ny\u{e9}\u{1f600}"));
        assert_eq!(j.path("a.b"), Some(&Json::Arr(vec![Json::Num(1.0), Json::Num(2.5), Json::Num(-300.0)])));
        assert_eq!(j.get("t"), Some(&Json::Bool(true)));
        assert_eq!(j.get("n"), Some(&Json::Null));
        assert_eq!(j.path("a.zzz"), None);
    }

    #[test]
    fn broken_or_trailing_text_is_refused() {
        for bad in ["", "{", r#"{"a":}"#, r#"{"a":1} x"#, r#"[1,]"#, "tru", r#""abc"#] {
            assert_eq!(parse(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn absurd_nesting_does_not_overflow_the_stack() {
        let deep = "[".repeat(10_000);
        assert_eq!(parse(&deep), None);
    }

    #[test]
    fn utf8_text_passes_through() {
        assert_eq!(parse("\"caf\u{e9} \u{4e2d}\"").unwrap().str(), Some("caf\u{e9} \u{4e2d}"));
    }
}
