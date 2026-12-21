//! A small JSON reader for the research's vector files, which the host
//! tests of `car_hull`, `chassis_simplex` and `chassis_contact` read
//! (`tools/research-open/o1_chassis_spec.json`, `o1_join_spec.json`,
//! `o1_chassis_inventory.json`). Test-only: the runtime never parses JSON.
//! Numbers are kept as `f64`, which holds every value those files carry.

use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq)]
pub enum Json {
    Null,
    Bool(bool),
    Number(f64),
    String(String),
    Array(Vec<Json>),
    Object(BTreeMap<String, Json>),
}

impl Json {
    pub fn get(&self, key: &str) -> Option<&Json> {
        match self {
            Json::Object(map) => map.get(key),
            _ => None,
        }
    }

    /// `self[key]`, panicking with the key's name when absent: the research
    /// files are fixed, so a missing key is a test's mistake.
    pub fn at(&self, key: &str) -> &Json {
        self.get(key).unwrap_or_else(|| panic!("missing key {key}"))
    }

    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Json::Number(value) => Some(*value),
            Json::Bool(value) => Some(f64::from(u8::from(*value))),
            _ => None,
        }
    }

    pub fn f64(&self) -> f64 {
        self.as_f64()
            .unwrap_or_else(|| panic!("not a number: {self:?}"))
    }

    pub fn f32(&self) -> f32 {
        self.f64() as f32
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Json::Bool(value) => Some(*value),
            Json::Number(value) => Some(*value != 0.0),
            _ => None,
        }
    }

    pub fn bool(&self) -> bool {
        self.as_bool()
            .unwrap_or_else(|| panic!("not a bool: {self:?}"))
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Json::String(value) => Some(value),
            _ => None,
        }
    }

    pub fn str(&self) -> &str {
        self.as_str()
            .unwrap_or_else(|| panic!("not a string: {self:?}"))
    }

    pub fn as_array(&self) -> Option<&[Json]> {
        match self {
            Json::Array(items) => Some(items),
            _ => None,
        }
    }

    pub fn array(&self) -> &[Json] {
        self.as_array()
            .unwrap_or_else(|| panic!("not an array: {self:?}"))
    }

    /// An object's members, in key order.
    pub fn object(&self) -> &BTreeMap<String, Json> {
        match self {
            Json::Object(map) => map,
            _ => panic!("not an object: {self:?}"),
        }
    }

    pub fn is_null(&self) -> bool {
        matches!(self, Json::Null)
    }

    /// A numeric array as `f64`s.
    pub fn floats(&self) -> Vec<f64> {
        self.array().iter().map(Json::f64).collect()
    }

    /// A three-element numeric array.
    pub fn vec3(&self) -> [f32; 3] {
        let items = self.floats();
        assert_eq!(items.len(), 3, "not a vec3: {self:?}");
        [items[0] as f32, items[1] as f32, items[2] as f32]
    }

    /// A three-element numeric array, in `f64`.
    pub fn vec3_f64(&self) -> [f64; 3] {
        let items = self.floats();
        assert_eq!(items.len(), 3, "not a vec3: {self:?}");
        [items[0], items[1], items[2]]
    }

    /// A sixteen-element numeric array, the research's column-major affine
    /// matrix.
    pub fn mat16(&self) -> [f32; 16] {
        let items = self.floats();
        assert_eq!(items.len(), 16, "not a mat16: {self:?}");
        std::array::from_fn(|lane| items[lane] as f32)
    }

    pub fn usize(&self) -> usize {
        self.f64() as usize
    }

    pub fn i64(&self) -> i64 {
        self.f64() as i64
    }
}

/// Parses `text`, or says where it failed.
pub fn parse(text: &str) -> Result<Json, String> {
    let bytes = text.as_bytes();
    let mut at = 0usize;
    let value = parse_value(bytes, &mut at)?;
    skip_space(bytes, &mut at);
    if at != bytes.len() {
        return Err(format!("trailing data at {at}"));
    }
    Ok(value)
}

fn skip_space(bytes: &[u8], at: &mut usize) {
    while *at < bytes.len() && matches!(bytes[*at], b' ' | b'\n' | b'\r' | b'\t') {
        *at += 1;
    }
}

fn parse_value(bytes: &[u8], at: &mut usize) -> Result<Json, String> {
    skip_space(bytes, at);
    let Some(&first) = bytes.get(*at) else {
        return Err("unexpected end".to_string());
    };
    match first {
        b'{' => {
            *at += 1;
            let mut map = BTreeMap::new();
            skip_space(bytes, at);
            if bytes.get(*at) == Some(&b'}') {
                *at += 1;
                return Ok(Json::Object(map));
            }
            loop {
                skip_space(bytes, at);
                let key = parse_string(bytes, at)?;
                skip_space(bytes, at);
                if bytes.get(*at) != Some(&b':') {
                    return Err(format!("expected ':' at {at}"));
                }
                *at += 1;
                let value = parse_value(bytes, at)?;
                map.insert(key, value);
                skip_space(bytes, at);
                match bytes.get(*at) {
                    Some(b',') => *at += 1,
                    Some(b'}') => {
                        *at += 1;
                        return Ok(Json::Object(map));
                    }
                    _ => return Err(format!("expected ',' or '}}' at {at}")),
                }
            }
        }
        b'[' => {
            *at += 1;
            let mut items = Vec::new();
            skip_space(bytes, at);
            if bytes.get(*at) == Some(&b']') {
                *at += 1;
                return Ok(Json::Array(items));
            }
            loop {
                items.push(parse_value(bytes, at)?);
                skip_space(bytes, at);
                match bytes.get(*at) {
                    Some(b',') => *at += 1,
                    Some(b']') => {
                        *at += 1;
                        return Ok(Json::Array(items));
                    }
                    _ => return Err(format!("expected ',' or ']' at {at}")),
                }
            }
        }
        b'"' => Ok(Json::String(parse_string(bytes, at)?)),
        b't' if bytes[*at..].starts_with(b"true") => {
            *at += 4;
            Ok(Json::Bool(true))
        }
        b'f' if bytes[*at..].starts_with(b"false") => {
            *at += 5;
            Ok(Json::Bool(false))
        }
        b'n' if bytes[*at..].starts_with(b"null") => {
            *at += 4;
            Ok(Json::Null)
        }
        b'N' if bytes[*at..].starts_with(b"NaN") => {
            *at += 3;
            Ok(Json::Number(f64::NAN))
        }
        b'I' if bytes[*at..].starts_with(b"Infinity") => {
            *at += 8;
            Ok(Json::Number(f64::INFINITY))
        }
        _ => {
            let start = *at;
            if bytes[*at..].starts_with(b"-Infinity") {
                *at += 9;
                return Ok(Json::Number(f64::NEG_INFINITY));
            }
            while *at < bytes.len()
                && matches!(bytes[*at], b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9')
            {
                *at += 1;
            }
            let text = std::str::from_utf8(&bytes[start..*at]).map_err(|e| e.to_string())?;
            text.parse::<f64>()
                .map(Json::Number)
                .map_err(|e| format!("bad number {text:?} at {start}: {e}"))
        }
    }
}

fn parse_string(bytes: &[u8], at: &mut usize) -> Result<String, String> {
    if bytes.get(*at) != Some(&b'"') {
        return Err(format!("expected string at {at}"));
    }
    *at += 1;
    let mut out = Vec::<u8>::new();
    while *at < bytes.len() {
        let byte = bytes[*at];
        *at += 1;
        match byte {
            b'"' => return String::from_utf8(out).map_err(|e| e.to_string()),
            b'\\' => {
                let Some(&escaped) = bytes.get(*at) else {
                    return Err("unfinished escape".to_string());
                };
                *at += 1;
                match escaped {
                    b'"' => out.push(b'"'),
                    b'\\' => out.push(b'\\'),
                    b'/' => out.push(b'/'),
                    b'b' => out.push(8),
                    b'f' => out.push(12),
                    b'n' => out.push(b'\n'),
                    b'r' => out.push(b'\r'),
                    b't' => out.push(b'\t'),
                    b'u' => {
                        let hex = bytes
                            .get(*at..*at + 4)
                            .and_then(|hex| std::str::from_utf8(hex).ok())
                            .ok_or("bad unicode escape")?;
                        let code = u32::from_str_radix(hex, 16).map_err(|e| e.to_string())?;
                        *at += 4;
                        let mut buffer = [0u8; 4];
                        let text = char::from_u32(code)
                            .unwrap_or('\u{FFFD}')
                            .encode_utf8(&mut buffer);
                        out.extend_from_slice(text.as_bytes());
                    }
                    other => return Err(format!("bad escape {other}")),
                }
            }
            other => out.push(other),
        }
    }
    Err("unterminated string".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_nested_values() {
        let value =
            parse(r#"{"a": [1, 2.5, -3e2, true, null, "x\"y"], "b": {"c": false}, "d": NaN}"#)
                .unwrap();
        assert_eq!(value.at("a").array().len(), 6);
        assert_eq!(value.at("a").array()[2].f64(), -300.0);
        assert_eq!(value.at("a").array()[5].str(), "x\"y");
        assert!(!value.at("b").at("c").bool());
        assert!(value.at("d").f64().is_nan());
    }
}
