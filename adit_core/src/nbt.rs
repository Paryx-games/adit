//! Reading Minecraft's NBT, both the binary files and the text form commands print.
//! Both become JSON values. Whole numbers too large for the interface become strings.

use crate::util::{Ctx, R};
use serde_json::{Map, Number, Value};
use std::io::Read;

const MAX_DEPTH: u32 = 128;
const MAX_FILE: u64 = 32 * 1024 * 1024;

fn long(n: i64) -> Value {
    if n.unsigned_abs() > (1 << 53) {
        Value::String(n.to_string())
    } else {
        Value::from(n)
    }
}

fn float(n: f64) -> Value {
    Number::from_f64(n).map_or(Value::Null, Value::Number)
}

/// Reads a gzip compressed (or plain) NBT file.
pub fn read_file(path: &std::path::Path) -> R<Value> {
    let raw = std::fs::read(path).ctx("Could not read the data file")?;
    if raw.starts_with(&[0x1f, 0x8b]) {
        let mut out = Vec::new();
        flate2::read::GzDecoder::new(&raw[..])
            .take(MAX_FILE)
            .read_to_end(&mut out)
            .ctx("The data file is damaged")?;
        binary(&out)
    } else {
        binary(&raw)
    }
}

pub fn binary(data: &[u8]) -> R<Value> {
    let mut r = Bin { data, at: 0 };
    let kind = r.byte()?;
    if kind != 10 {
        return Err("This is not an NBT file".into());
    }
    r.string()?;
    r.value(kind, 0)
}

struct Bin<'a> {
    data: &'a [u8],
    at: usize,
}

impl Bin<'_> {
    fn take(&mut self, n: usize) -> R<&[u8]> {
        let end = self.at.checked_add(n).filter(|e| *e <= self.data.len());
        let end = end.ok_or("The data file ends too early")?;
        let out = &self.data[self.at..end];
        self.at = end;
        Ok(out)
    }

    fn array<const N: usize>(&mut self) -> R<[u8; N]> {
        let mut out = [0; N];
        out.copy_from_slice(self.take(N)?);
        Ok(out)
    }

    fn byte(&mut self) -> R<u8> {
        Ok(self.array::<1>()?[0])
    }

    fn length(&mut self) -> R<usize> {
        let n = i32::from_be_bytes(self.array()?).max(0) as usize;
        // every element takes at least a byte, so a larger count is nonsense
        if n > self.data.len() - self.at {
            return Err("The data file is damaged".into());
        }
        Ok(n)
    }

    fn string(&mut self) -> R<String> {
        let n = u16::from_be_bytes(self.array()?) as usize;
        Ok(String::from_utf8_lossy(self.take(n)?).into_owned())
    }

    fn value(&mut self, kind: u8, depth: u32) -> R<Value> {
        if depth > MAX_DEPTH {
            return Err("The data file is nested too deeply".into());
        }
        Ok(match kind {
            1 => Value::from(self.byte()? as i8),
            2 => Value::from(i16::from_be_bytes(self.array()?)),
            3 => Value::from(i32::from_be_bytes(self.array()?)),
            4 => long(i64::from_be_bytes(self.array()?)),
            5 => float(f32::from_be_bytes(self.array()?).into()),
            6 => float(f64::from_be_bytes(self.array()?)),
            7 => {
                let n = self.length()?;
                Value::Array(
                    self.take(n)?
                        .iter()
                        .map(|b| Value::from(*b as i8))
                        .collect(),
                )
            }
            8 => Value::String(self.string()?),
            9 => {
                let of = self.byte()?;
                let n = self.length()?;
                let mut out = Vec::new();
                for _ in 0..n {
                    out.push(self.value(of, depth + 1)?);
                }
                Value::Array(out)
            }
            10 => {
                let mut out = Map::new();
                loop {
                    let t = self.byte()?;
                    if t == 0 {
                        break;
                    }
                    let name = self.string()?;
                    out.insert(name, self.value(t, depth + 1)?);
                }
                Value::Object(out)
            }
            11 => {
                let n = self.length()?;
                let mut out = Vec::new();
                for _ in 0..n {
                    out.push(Value::from(i32::from_be_bytes(self.array()?)));
                }
                Value::Array(out)
            }
            12 => {
                let n = self.length()?;
                let mut out = Vec::new();
                for _ in 0..n {
                    out.push(long(i64::from_be_bytes(self.array()?)));
                }
                Value::Array(out)
            }
            _ => return Err("The data file has an unknown tag".into()),
        })
    }
}

/// Parses the text form, such as the reply to `data get entity`.
pub fn text(input: &str) -> R<Value> {
    let mut p = Text {
        chars: input.chars().collect(),
        at: 0,
    };
    p.value(0)
}

struct Text {
    chars: Vec<char>,
    at: usize,
}

impl Text {
    fn space(&mut self) {
        while self.chars.get(self.at).is_some_and(|c| c.is_whitespace()) {
            self.at += 1;
        }
    }

    fn peek(&mut self) -> Option<char> {
        self.space();
        self.chars.get(self.at).copied()
    }

    fn eat(&mut self, c: char) -> bool {
        let hit = self.peek() == Some(c);
        if hit {
            self.at += 1;
        }
        hit
    }

    fn quoted(&mut self, quote: char) -> R<String> {
        let mut out = String::new();
        while let Some(c) = self.chars.get(self.at).copied() {
            self.at += 1;
            if c == quote {
                return Ok(out);
            }
            if c == '\\' {
                if let Some(n) = self.chars.get(self.at).copied() {
                    self.at += 1;
                    out.push(match n {
                        'n' => '\n',
                        't' => '\t',
                        other => other,
                    });
                }
            } else {
                out.push(c);
            }
        }
        Err("Unterminated text in the reply".into())
    }

    fn word(&mut self) -> String {
        self.space();
        let start = self.at;
        while self
            .chars
            .get(self.at)
            .is_some_and(|c| c.is_alphanumeric() || "_-.+".contains(*c))
        {
            self.at += 1;
        }
        self.chars[start..self.at].iter().collect()
    }

    fn value(&mut self, depth: u32) -> R<Value> {
        if depth > MAX_DEPTH {
            return Err("The reply is nested too deeply".into());
        }
        match self.peek() {
            Some('{') => {
                self.at += 1;
                let mut out = Map::new();
                while !self.eat('}') {
                    let key = match self.peek() {
                        Some(q @ ('"' | '\'')) => {
                            self.at += 1;
                            self.quoted(q)?
                        }
                        _ => self.word(),
                    };
                    if key.is_empty() || !self.eat(':') {
                        return Err("The reply could not be read".into());
                    }
                    out.insert(key, self.value(depth + 1)?);
                    self.eat(',');
                }
                Ok(Value::Object(out))
            }
            Some('[') => {
                self.at += 1;
                // typed arrays start with "B;", "I;" or "L;"
                self.space();
                if self.chars.get(self.at + 1) == Some(&';') {
                    self.at += 2;
                }
                let mut out = Vec::new();
                while !self.eat(']') {
                    out.push(self.value(depth + 1)?);
                    self.eat(',');
                }
                Ok(Value::Array(out))
            }
            Some(q @ ('"' | '\'')) => {
                self.at += 1;
                Ok(Value::String(self.quoted(q)?))
            }
            // very deep data is elided as <...>
            Some('<') => {
                while self.chars.get(self.at).is_some_and(|c| *c != '>') {
                    self.at += 1;
                }
                self.at += 1;
                Ok(Value::Null)
            }
            _ => {
                let w = self.word();
                if w.is_empty() {
                    return Err("The reply could not be read".into());
                }
                Ok(scalar(w))
            }
        }
    }
}

fn scalar(w: String) -> Value {
    match w.as_str() {
        "true" => return Value::Bool(true),
        "false" => return Value::Bool(false),
        _ => {}
    }
    let body = &w[..w.len() - w.chars().last().map_or(0, char::len_utf8)];
    let parsed = match w.chars().last() {
        Some('b' | 'B' | 's' | 'S' | 'l' | 'L') => body.parse::<i64>().ok().map(long),
        Some('f' | 'F' | 'd' | 'D') => body.parse::<f64>().ok().map(float),
        _ => w.parse::<i64>().ok().map(long).or_else(|| {
            if w.contains('.') {
                w.parse().ok().map(float)
            } else {
                None
            }
        }),
    };
    parsed.unwrap_or(Value::String(w))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reads_command_output() {
        let v = text(
            r#"{Health: 19.5f, foodLevel: 18, OnGround: 1b, Pos: [1.5d, -64.0d, 3.0d], UUID: [I; 1, -2, 3, 4], Inventory: [{Slot: -106b, id: "minecraft:shield", count: 1, components: {"minecraft:custom_name": '"A \'b\'"'}}], x: <...>}"#,
        )
        .unwrap();
        assert_eq!(v["Health"], json!(19.5));
        assert_eq!(v["Pos"][1], json!(-64.0));
        assert_eq!(v["UUID"], json!([1, -2, 3, 4]));
        assert_eq!(v["Inventory"][0]["Slot"], json!(-106));
        assert_eq!(v["Inventory"][0]["id"], json!("minecraft:shield"));
        assert!(text("{a: ").is_err());
    }

    #[test]
    fn reads_binary() {
        // {"": {hp: 20s, name: "a"}}
        let data = [
            10, 0, 0, 2, 0, 2, b'h', b'p', 0, 20, 8, 0, 4, b'n', b'a', b'm', b'e', 0, 1, b'a', 0,
        ];
        assert_eq!(binary(&data).unwrap(), json!({"hp": 20, "name": "a"}));
        assert!(binary(&data[..8]).is_err());
    }
}
