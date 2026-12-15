//! Minimal JSON decoder for the standard library.
//!
//! Encoding lives on `Value` so the runtime does not depend on this module.

use std::collections::BTreeMap;

use crate::value::Value;

const MAX_DEPTH: usize = 256;

pub fn decode(text: &str) -> Result<Value, String> {
    let mut parser = Parser {
        chars: text.chars().collect(),
        i: 0,
        depth: 0,
    };
    parser.ws();
    let value = parser.value()?;
    parser.ws();
    if parser.i != parser.chars.len() {
        return Err(format!(
            "unexpected trailing JSON at character {}",
            parser.i + 1
        ));
    }
    Ok(value)
}

struct Parser {
    chars: Vec<char>,
    i: usize,
    depth: usize,
}

impl Parser {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.i).copied()
    }

    fn bump(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.i += 1;
        Some(c)
    }

    fn ws(&mut self) {
        while matches!(self.peek(), Some(' ' | '\n' | '\r' | '\t')) {
            self.i += 1;
        }
    }

    fn value(&mut self) -> Result<Value, String> {
        if self.depth >= MAX_DEPTH {
            return Err(format!("JSON is nested too deeply (limit {MAX_DEPTH})"));
        }
        self.depth += 1;
        let result = self.value_inner();
        self.depth -= 1;
        result
    }

    fn value_inner(&mut self) -> Result<Value, String> {
        self.ws();
        match self.peek() {
            Some('n') => {
                self.keyword("null")?;
                Ok(Value::Nil)
            }
            Some('t') => {
                self.keyword("true")?;
                Ok(Value::Bool(true))
            }
            Some('f') => {
                self.keyword("false")?;
                Ok(Value::Bool(false))
            }
            Some('"') => Ok(Value::text(self.string()?)),
            Some('[') => self.array(),
            Some('{') => self.object(),
            Some('-') | Some('0'..='9') => self.number(),
            Some(other) => Err(format!(
                "unexpected `{other}` in JSON at character {}",
                self.i + 1
            )),
            None => Err("unexpected end of JSON input".into()),
        }
    }

    fn keyword(&mut self, word: &str) -> Result<(), String> {
        for expected in word.chars() {
            if self.bump() != Some(expected) {
                return Err(format!("invalid JSON literal; expected `{word}`"));
            }
        }
        Ok(())
    }

    fn string(&mut self) -> Result<String, String> {
        if self.bump() != Some('"') {
            return Err("expected a JSON string".into());
        }
        let mut out = String::new();
        loop {
            match self.bump() {
                Some('"') => return Ok(out),
                Some('\\') => match self.bump() {
                    Some('"') => out.push('"'),
                    Some('\\') => out.push('\\'),
                    Some('/') => out.push('/'),
                    Some('b') => out.push('\u{08}'),
                    Some('f') => out.push('\u{0c}'),
                    Some('n') => out.push('\n'),
                    Some('r') => out.push('\r'),
                    Some('t') => out.push('\t'),
                    Some('u') => {
                        let mut code = self.hex4()? as u32;
                        if (0xD800..=0xDBFF).contains(&code) {
                            if self.bump() != Some('\\') || self.bump() != Some('u') {
                                return Err(
                                    "high surrogate without a matching low surrogate".into()
                                );
                            }
                            let low = self.hex4()? as u32;
                            if !(0xDC00..=0xDFFF).contains(&low) {
                                return Err("invalid low surrogate in JSON string".into());
                            }
                            code = 0x10000 + ((code - 0xD800) << 10) + (low - 0xDC00);
                        }
                        let ch = char::from_u32(code)
                            .ok_or_else(|| "invalid unicode escape in JSON string".to_string())?;
                        out.push(ch);
                    }
                    Some(other) => {
                        return Err(format!("invalid escape `\\{other}` in JSON string"))
                    }
                    None => return Err("unterminated JSON string escape".into()),
                },
                Some(c) if (c as u32) < 0x20 => {
                    return Err("unescaped control character in JSON string".into())
                }
                Some(c) => out.push(c),
                None => return Err("unterminated JSON string".into()),
            }
        }
    }

    fn hex4(&mut self) -> Result<u16, String> {
        let mut value = 0u16;
        for _ in 0..4 {
            let Some(c) = self.bump() else {
                return Err("unterminated unicode escape".into());
            };
            let digit = c
                .to_digit(16)
                .ok_or_else(|| "invalid unicode escape in JSON".to_string())?;
            value = value * 16 + digit as u16;
        }
        Ok(value)
    }

    fn number(&mut self) -> Result<Value, String> {
        let start = self.i;
        if self.peek() == Some('-') {
            self.i += 1;
        }
        while matches!(self.peek(), Some('0'..='9')) {
            self.i += 1;
        }
        if self.peek() == Some('.') {
            self.i += 1;
            let frac = self.i;
            while matches!(self.peek(), Some('0'..='9')) {
                self.i += 1;
            }
            if self.i == frac {
                return Err("expected digits after the decimal point in JSON".into());
            }
        }
        if matches!(self.peek(), Some('e' | 'E')) {
            self.i += 1;
            if matches!(self.peek(), Some('+' | '-')) {
                self.i += 1;
            }
            let exp = self.i;
            while matches!(self.peek(), Some('0'..='9')) {
                self.i += 1;
            }
            if self.i == exp {
                return Err("expected digits in JSON exponent".into());
            }
        }
        let raw: String = self.chars[start..self.i].iter().collect();
        if raw.contains('.') || raw.contains('e') || raw.contains('E') {
            raw.parse::<f64>()
                .map(Value::Float)
                .map_err(|_| format!("invalid JSON number `{raw}`"))
        } else {
            if raw.len() > 10_000 {
                return Err("JSON integer is too long".into());
            }
            match raw.parse::<i64>() {
                Ok(value) => Ok(Value::Int(value)),
                Err(_) => raw
                    .parse::<num_bigint::BigInt>()
                    .map(crate::value::bigint_value)
                    .map_err(|_| format!("invalid JSON integer `{raw}`")),
            }
        }
    }

    fn array(&mut self) -> Result<Value, String> {
        self.bump(); // [
        let mut items = Vec::new();
        self.ws();
        if self.peek() == Some(']') {
            self.bump();
            return Ok(Value::list(items));
        }
        loop {
            items.push(self.value()?);
            self.ws();
            match self.bump() {
                Some(',') => continue,
                Some(']') => break,
                Some(other) => {
                    return Err(format!(
                        "expected `,` or `]` in JSON array, found `{other}`"
                    ))
                }
                None => return Err("unterminated JSON array".into()),
            }
        }
        Ok(Value::list(items))
    }

    fn object(&mut self) -> Result<Value, String> {
        self.bump(); // {
        let mut map = BTreeMap::new();
        self.ws();
        if self.peek() == Some('}') {
            self.bump();
            return Ok(Value::map(map));
        }
        loop {
            self.ws();
            let key = self.string()?;
            self.ws();
            if self.bump() != Some(':') {
                return Err("expected `:` after a JSON object key".into());
            }
            let value = self.value()?;
            map.insert(key, value);
            self.ws();
            match self.bump() {
                Some(',') => continue,
                Some('}') => break,
                Some(other) => {
                    return Err(format!(
                        "expected `,` or `}}` in JSON object, found `{other}`"
                    ))
                }
                None => return Err("unterminated JSON object".into()),
            }
        }
        Ok(Value::map(map))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_nested_json() {
        let value = decode(r#"{"a":[1,2.5,true,null],"b":"x\n\u2603"}"#).unwrap();
        let Value::Map(map) = &value else {
            panic!("not a map")
        };
        assert_eq!(map.borrow().len(), 2);
        let text = map.borrow().get("b").unwrap().to_text();
        assert_eq!(text, "x\n☃");
    }
}

#[cfg(test)]
mod depth_tests {
    use super::*;

    #[test]
    fn rejects_deeply_nested_json_instead_of_crashing() {
        let text = format!("{}0{}", "[".repeat(300), "]".repeat(300));
        let error = decode(&text).unwrap_err();
        assert!(error.contains("nested too deeply"), "{error}");
    }
}
