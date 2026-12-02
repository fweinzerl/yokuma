//! The JSON a cut description and a recording use: objects, arrays, strings, integers, booleans, null.

pub enum Json {
    Null,
    Bool(bool),
    Num(i64),
    Str(String),
    Arr(Vec<Json>),
    Obj(Vec<(String, Json)>),
}

impl Json {
    pub fn parse(text: &str) -> Result<Json, String> {
        let mut i = 0;
        let value = value(text.as_bytes(), &mut i)?;
        skip(text.as_bytes(), &mut i);
        if i != text.len() {
            return Err(format!("trailing text at byte {i}"));
        }
        Ok(value)
    }

    pub fn get(&self, key: &str) -> Option<&Json> {
        match self {
            Json::Obj(items) => items.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    /// The field `key`; a missing one ends the bench.
    pub fn at(&self, key: &str) -> &Json {
        self.get(key).unwrap_or_else(|| crate::fail(&format!("no \"{key}\" in {}", self.brief())))
    }

    pub fn str(&self) -> &str {
        match self {
            Json::Str(s) => s,
            _ => crate::fail(&format!("not a string: {}", self.brief())),
        }
    }

    pub fn num(&self) -> i64 {
        match self {
            Json::Num(n) => *n,
            _ => crate::fail(&format!("not a number: {}", self.brief())),
        }
    }

    pub fn bool(&self) -> bool {
        match self {
            Json::Bool(b) => *b,
            _ => crate::fail(&format!("not a boolean: {}", self.brief())),
        }
    }

    pub fn arr(&self) -> &[Json] {
        match self {
            Json::Arr(items) => items,
            _ => crate::fail(&format!("not an array: {}", self.brief())),
        }
    }

    pub fn obj(&self) -> &[(String, Json)] {
        match self {
            Json::Obj(items) => items,
            _ => crate::fail(&format!("not an object: {}", self.brief())),
        }
    }

    /// A hexadecimal string as a 32-bit word.
    pub fn hex(&self) -> u32 {
        u32::from_str_radix(self.str(), 16).unwrap_or_else(|_| crate::fail(&format!("not hex: {}", self.str())))
    }

    /// A hexadecimal string as bytes; None for null.
    pub fn bytes(&self) -> Option<Vec<u8>> {
        if let Json::Null = self {
            return None;
        }
        let s = self.str().as_bytes();
        let digit = |c: u8| (c as char).to_digit(16).unwrap_or_else(|| crate::fail("not hex bytes")) as u8;
        Some(s.chunks(2).map(|p| digit(p[0]) << 4 | digit(p[1])).collect())
    }

    fn brief(&self) -> String {
        match self {
            Json::Null => "null".into(),
            Json::Bool(b) => b.to_string(),
            Json::Num(n) => n.to_string(),
            Json::Str(s) => format!("\"{}\"", &s[..s.len().min(40)]),
            Json::Arr(_) => "an array".into(),
            Json::Obj(_) => "an object".into(),
        }
    }
}

fn skip(t: &[u8], i: &mut usize) {
    while *i < t.len() && t[*i].is_ascii_whitespace() {
        *i += 1;
    }
}

fn expect(t: &[u8], i: &mut usize, c: u8) -> Result<(), String> {
    skip(t, i);
    if t.get(*i) != Some(&c) {
        return Err(format!("expected '{}' at byte {}", c as char, *i));
    }
    *i += 1;
    Ok(())
}

fn value(t: &[u8], i: &mut usize) -> Result<Json, String> {
    skip(t, i);
    match t.get(*i) {
        None => Err("text ends early".into()),
        Some(b'"') => {
            let start = *i + 1;
            let end = start + t[start..].iter().position(|&c| c == b'"').ok_or("unterminated string")?;
            *i = end + 1;
            Ok(Json::Str(String::from_utf8_lossy(&t[start..end]).into_owned()))
        }
        Some(b'[') => {
            *i += 1;
            let mut items = Vec::new();
            skip(t, i);
            if t.get(*i) == Some(&b']') {
                *i += 1;
                return Ok(Json::Arr(items));
            }
            loop {
                items.push(value(t, i)?);
                skip(t, i);
                if t.get(*i) == Some(&b']') {
                    *i += 1;
                    return Ok(Json::Arr(items));
                }
                expect(t, i, b',')?;
            }
        }
        Some(b'{') => {
            *i += 1;
            let mut items = Vec::new();
            skip(t, i);
            if t.get(*i) == Some(&b'}') {
                *i += 1;
                return Ok(Json::Obj(items));
            }
            loop {
                let key = match value(t, i)? {
                    Json::Str(s) => s,
                    _ => return Err(format!("object key is no string at byte {}", *i)),
                };
                expect(t, i, b':')?;
                items.push((key, value(t, i)?));
                skip(t, i);
                if t.get(*i) == Some(&b'}') {
                    *i += 1;
                    return Ok(Json::Obj(items));
                }
                expect(t, i, b',')?;
            }
        }
        Some(_) => {
            for (word, v) in [("null", Json::Null), ("true", Json::Bool(true)), ("false", Json::Bool(false))] {
                if t[*i..].starts_with(word.as_bytes()) {
                    *i += word.len();
                    return Ok(v);
                }
            }
            let start = *i;
            while *i < t.len() && (t[*i] == b'-' || t[*i].is_ascii_digit()) {
                *i += 1;
            }
            std::str::from_utf8(&t[start..*i])
                .ok()
                .and_then(|s| s.parse().ok())
                .map(Json::Num)
                .ok_or_else(|| format!("bad value at byte {start}"))
        }
    }
}
