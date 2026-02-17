use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq)]
pub enum JsonValue {
    Null,
    Bool(bool),
    Number(i64),
    String(String),
    Object(BTreeMap<String, JsonValue>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct JsonError {
    pub pos: usize,
    pub message: String,
}

impl JsonError {
    fn new(pos: usize, message: impl Into<String>) -> Self {
        Self {
            pos,
            message: message.into(),
        }
    }
}

pub fn parse_json(input: &str) -> Result<JsonValue, JsonError> {
    let mut p = Parser::new(input);
    let value = p.parse_value()?;
    p.skip_ws();
    if !p.eof() {
        return Err(JsonError::new(p.pos, "trailing input"));
    }
    Ok(value)
}

struct Parser<'a> {
    s: &'a [u8],
    pos: usize,
}

impl<'a> Parser<'a> {
    fn new(input: &'a str) -> Self {
        Self {
            s: input.as_bytes(),
            pos: 0,
        }
    }

    fn eof(&self) -> bool {
        self.pos >= self.s.len()
    }

    fn peek(&self) -> Option<u8> {
        self.s.get(self.pos).copied()
    }

    fn bump(&mut self) -> Option<u8> {
        let b = self.peek()?;
        self.pos += 1;
        Some(b)
    }

    fn skip_ws(&mut self) {
        while let Some(b) = self.peek() {
            if matches!(b, b' ' | b'\n' | b'\r' | b'\t') {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn expect_byte(&mut self, expected: u8) -> Result<(), JsonError> {
        match self.bump() {
            Some(b) if b == expected => Ok(()),
            _ => Err(JsonError::new(
                self.pos,
                format!("expected '{}'", expected as char),
            )),
        }
    }

    fn parse_value(&mut self) -> Result<JsonValue, JsonError> {
        self.skip_ws();
        match self.peek() {
            Some(b'{') => self.parse_object(),
            Some(b'"') => self.parse_string().map(JsonValue::String),
            Some(b'-' | b'0'..=b'9') => self.parse_number().map(JsonValue::Number),
            Some(b't') => {
                self.expect_keyword(b"true")?;
                Ok(JsonValue::Bool(true))
            }
            Some(b'f') => {
                self.expect_keyword(b"false")?;
                Ok(JsonValue::Bool(false))
            }
            Some(b'n') => {
                self.expect_keyword(b"null")?;
                Ok(JsonValue::Null)
            }
            Some(_) => Err(JsonError::new(self.pos, "unexpected token")),
            None => Err(JsonError::new(self.pos, "unexpected end of input")),
        }
    }

    fn expect_keyword(&mut self, kw: &[u8]) -> Result<(), JsonError> {
        for &ch in kw {
            if self.bump() != Some(ch) {
                return Err(JsonError::new(self.pos, "invalid keyword"));
            }
        }
        Ok(())
    }

    fn parse_object(&mut self) -> Result<JsonValue, JsonError> {
        self.expect_byte(b'{')?;
        self.skip_ws();

        let mut map = BTreeMap::new();
        if self.peek() == Some(b'}') {
            self.bump();
            return Ok(JsonValue::Object(map));
        }

        loop {
            self.skip_ws();
            let key = self.parse_string()?;
            self.skip_ws();
            self.expect_byte(b':')?;
            let value = self.parse_value()?;
            map.insert(key, value);

            self.skip_ws();
            match self.bump() {
                Some(b',') => continue,
                Some(b'}') => break,
                _ => return Err(JsonError::new(self.pos, "expected ',' or '}'")),
            }
        }

        Ok(JsonValue::Object(map))
    }

    fn parse_string(&mut self) -> Result<String, JsonError> {
        self.expect_byte(b'"')?;
        let mut out = String::new();

        loop {
            match self.bump() {
                Some(b'"') => return Ok(out),
                Some(b'\\') => out.push(self.parse_escape()?),
                Some(c) if c >= 0x20 => out.push(c as char),
                Some(_) => return Err(JsonError::new(self.pos, "control char in string")),
                None => return Err(JsonError::new(self.pos, "unterminated string")),
            }
        }
    }

    fn parse_escape(&mut self) -> Result<char, JsonError> {
        match self.bump() {
            Some(b'"') => Ok('"'),
            Some(b'\\') => Ok('\\'),
            Some(b'/') => Ok('/'),
            Some(b'b') => Ok('\u{0008}'),
            Some(b'f') => Ok('\u{000c}'),
            Some(b'n') => Ok('\n'),
            Some(b'r') => Ok('\r'),
            Some(b't') => Ok('\t'),
            Some(b'u') => self.parse_unicode_escape(),
            _ => Err(JsonError::new(self.pos, "invalid escape")),
        }
    }

    fn parse_unicode_escape(&mut self) -> Result<char, JsonError> {
        let mut value: u32 = 0;
        for _ in 0..4 {
            let Some(c) = self.bump() else {
                return Err(JsonError::new(self.pos, "incomplete unicode escape"));
            };
            let nibble = match c {
                b'0'..=b'9' => (c - b'0') as u32,
                b'a'..=b'f' => (c - b'a' + 10) as u32,
                b'A'..=b'F' => (c - b'A' + 10) as u32,
                _ => return Err(JsonError::new(self.pos, "invalid unicode escape")),
            };
            value = (value << 4) | nibble;
        }
        char::from_u32(value).ok_or_else(|| JsonError::new(self.pos, "invalid unicode scalar"))
    }

    fn parse_number(&mut self) -> Result<i64, JsonError> {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.bump();
        }

        match self.peek() {
            Some(b'0') => {
                self.bump();
            }
            Some(b'1'..=b'9') => {
                self.bump();
                while let Some(b'0'..=b'9') = self.peek() {
                    self.bump();
                }
            }
            _ => return Err(JsonError::new(self.pos, "invalid number")),
        }

        if matches!(self.peek(), Some(b'.' | b'e' | b'E')) {
            return Err(JsonError::new(
                self.pos,
                "only integer numbers are supported",
            ));
        }

        let txt = std::str::from_utf8(&self.s[start..self.pos])
            .map_err(|_| JsonError::new(start, "invalid utf-8 in number"))?;
        txt.parse::<i64>()
            .map_err(|_| JsonError::new(start, "invalid integer range"))
    }
}

#[cfg(test)]
mod tests {
    use super::{parse_json, JsonValue};

    #[test]
    fn parses_simple_object() {
        let v = parse_json("{\"a\":1,\"b\":true,\"c\":null}").expect("parse json");
        let JsonValue::Object(m) = v else {
            panic!("expected object")
        };
        assert_eq!(m.get("a"), Some(&JsonValue::Number(1)));
        assert_eq!(m.get("b"), Some(&JsonValue::Bool(true)));
        assert_eq!(m.get("c"), Some(&JsonValue::Null));
    }

    #[test]
    fn parses_nested_object_and_escapes() {
        let v = parse_json("{\"x\":{\"s\":\"hi\\n\\u263A\"}}").expect("parse nested object");
        let JsonValue::Object(root) = v else {
            panic!("expected root object")
        };
        let JsonValue::Object(inner) = root.get("x").cloned().expect("x") else {
            panic!("expected inner object")
        };
        assert_eq!(
            inner.get("s"),
            Some(&JsonValue::String("hi\n☺".to_string()))
        );
    }

    #[test]
    fn rejects_float_for_simple_parser() {
        let err = parse_json("{\"n\":1.5}").expect_err("must reject float");
        assert!(err.message.contains("only integer numbers"));
    }
}
