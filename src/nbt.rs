//! NBT as it is sent: a type byte, then the content, without a name at the top.
use crate::value::{Reader, Res};

#[derive(Clone, Debug)]
pub enum Nbt {
    End,
    Byte(i8),
    Short(i16),
    Int(i32),
    Long(i64),
    Float(f32),
    Double(f64),
    Bytes(Vec<u8>),
    Text(String),
    List(Vec<Nbt>),
    Map(Vec<(String, Nbt)>),
    Ints(Vec<i32>),
    Longs(Vec<i64>),
}
use Nbt::*;

const DEEPEST: u32 = 200;

/// Compounds have no order.
impl PartialEq for Nbt {
    fn eq(&self, o: &Self) -> bool {
        match (self, o) {
            (End, End) => true,
            (Byte(a), Byte(b)) => a == b,
            (Short(a), Short(b)) => a == b,
            (Int(a), Int(b)) => a == b,
            (Long(a), Long(b)) => a == b,
            (Float(a), Float(b)) => a.to_bits() == b.to_bits(),
            (Double(a), Double(b)) => a.to_bits() == b.to_bits(),
            (Bytes(a), Bytes(b)) => a == b,
            (Text(a), Text(b)) => a == b,
            (List(a), List(b)) => a == b,
            (Ints(a), Ints(b)) => a == b,
            (Longs(a), Longs(b)) => a == b,
            (Map(a), Map(b)) => a.len() == b.len() && a.iter().all(|(k, v)| o.get(k) == Some(v)),
            _ => false,
        }
    }
}
impl From<&str> for Nbt {
    fn from(s: &str) -> Self {
        Text(s.into())
    }
}
impl From<String> for Nbt {
    fn from(s: String) -> Self {
        Text(s)
    }
}

impl Nbt {
    pub fn parse(data: &[u8]) -> Res<Self> {
        let mut r = Reader::new(data);
        let kind = r.u8()?;
        read(&mut r, kind, 0)
    }
    pub fn bytes(&self) -> Vec<u8> {
        let mut out = vec![self.kind()];
        self.write(&mut out);
        out
    }
    pub fn get(&self, key: &str) -> Option<&Nbt> {
        match self {
            Map(m) => m.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }
    pub fn get_mut(&mut self, key: &str) -> Option<&mut Nbt> {
        match self {
            Map(m) => m.iter_mut().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }
    pub fn take(&mut self, key: &str) -> Option<Nbt> {
        match self {
            Map(m) => m.iter().position(|(k, _)| k == key).map(|i| m.remove(i).1),
            _ => None,
        }
    }
    pub fn put(&mut self, key: &str, v: impl Into<Nbt>) {
        if let Map(m) = self {
            m.retain(|(k, _)| k != key);
            m.push((key.into(), v.into()));
        }
    }
    pub fn rename(&mut self, old: &str, new: &str) {
        if let Some(v) = self.take(old) {
            self.put(new, v);
        }
    }
    /// A text as JSON. There numbers can't stand for yes and no.
    pub fn json(&self) -> String {
        match self {
            Text(s) => json_string(s),
            Map(m) => {
                let part = |(k, v): &(String, Nbt)| {
                    let v = match (k.as_str(), v) {
                        ("bold" | "italic" | "underlined" | "strikethrough" | "obfuscated" | "interpret", Byte(b)) => (*b != 0).to_string(),
                        _ => v.json(),
                    };
                    format!("{}:{v}", json_string(k))
                };
                format!("{{{}}}", m.iter().map(part).collect::<Vec<_>>().join(","))
            }
            // different things in one list are wrapped
            List(l) => format!("[{}]", l.iter().map(|v| v.get("").unwrap_or(v).json()).collect::<Vec<_>>().join(",")),
            Ints(l) => format!("{l:?}"),
            Longs(l) => format!("{l:?}"),
            Bytes(l) => format!("{l:?}"),
            Byte(n) => n.to_string(),
            Short(n) => n.to_string(),
            Int(n) => n.to_string(),
            Long(n) => n.to_string(),
            Float(n) => n.to_string(),
            Double(n) => n.to_string(),
            End => "\"\"".into(),
        }
    }
    pub fn text(&self) -> Option<&str> {
        match self {
            Text(s) => Some(s),
            _ => None,
        }
    }
    pub fn int(&self) -> Option<i64> {
        Some(match self {
            Byte(v) => *v as i64,
            Short(v) => *v as i64,
            Int(v) => *v as i64,
            Long(v) => *v,
            Float(v) => *v as i64,
            Double(v) => *v as i64,
            _ => return None,
        })
    }
    fn kind(&self) -> u8 {
        match self {
            End => 0,
            Byte(_) => 1,
            Short(_) => 2,
            Int(_) => 3,
            Long(_) => 4,
            Float(_) => 5,
            Double(_) => 6,
            Bytes(_) => 7,
            Text(_) => 8,
            List(_) => 9,
            Map(_) => 10,
            Ints(_) => 11,
            Longs(_) => 12,
        }
    }
    fn write(&self, out: &mut Vec<u8>) {
        let string = |out: &mut Vec<u8>, s: &str| {
            let b = to_java(s);
            let b = &b[..b.len().min(65535)];
            out.extend((b.len() as u16).to_be_bytes());
            out.extend(b);
        };
        match self {
            End => {}
            Byte(v) => out.push(*v as u8),
            Short(v) => out.extend(v.to_be_bytes()),
            Int(v) => out.extend(v.to_be_bytes()),
            Long(v) => out.extend(v.to_be_bytes()),
            Float(v) => out.extend(v.to_be_bytes()),
            Double(v) => out.extend(v.to_be_bytes()),
            Bytes(v) => {
                out.extend((v.len() as i32).to_be_bytes());
                out.extend(v);
            }
            Text(s) => string(out, s),
            List(l) => {
                // a list has one type; if there are several, each one that isn't a compound is wrapped in one
                let first = l.first().map_or(0, Nbt::kind);
                let mixed = l.iter().any(|v| v.kind() != first);
                out.push(if mixed { 10 } else { first });
                out.extend((l.len() as i32).to_be_bytes());
                for v in l {
                    if mixed && !matches!(v, Map(_)) {
                        out.push(v.kind());
                        out.extend([0, 0]);
                        v.write(out);
                        out.push(0);
                    } else {
                        v.write(out);
                    }
                }
            }
            Map(m) => {
                for (k, v) in m {
                    out.push(v.kind());
                    string(out, k);
                    v.write(out);
                }
                out.push(0);
            }
            Ints(v) => {
                out.extend((v.len() as i32).to_be_bytes());
                v.iter().for_each(|x| out.extend(x.to_be_bytes()));
            }
            Longs(v) => {
                out.extend((v.len() as i32).to_be_bytes());
                v.iter().for_each(|x| out.extend(x.to_be_bytes()));
            }
        }
    }
}

/// Java writes text in its own kind of UTF-8: characters beyond U+FFFF as two of three bytes, and 0 as two bytes.
fn to_java(s: &str) -> Vec<u8> {
    if s.bytes().all(|b| b != 0 && b < 0xf0) {
        return s.as_bytes().to_vec();
    }
    let mut out = Vec::new();
    for u in s.encode_utf16() {
        match u {
            1..=0x7f => out.push(u as u8),
            0 | 0x80..=0x7ff => out.extend([0xc0 | (u >> 6) as u8, 0x80 | (u & 63) as u8]),
            _ => out.extend([0xe0 | (u >> 12) as u8, 0x80 | (u >> 6 & 63) as u8, 0x80 | (u & 63) as u8]),
        }
    }
    out
}
fn from_java(b: &[u8]) -> String {
    if let Ok(s) = std::str::from_utf8(b) {
        return s.into();
    }
    let (mut out, mut i) = (Vec::new(), 0);
    let at = |i: usize| (b.get(i).copied().unwrap_or(0) & 63) as u16;
    while i < b.len() {
        let c = b[i] as u16;
        let (u, n) = match c {
            0..=0x7f => (c, 1),
            0xc0..=0xdf => ((c & 31) << 6 | at(i + 1), 2),
            _ => ((c & 15) << 12 | at(i + 1) << 6 | at(i + 2), 3),
        };
        out.push(u);
        i += n;
    }
    String::from_utf16_lossy(&out)
}

fn read(r: &mut Reader, kind: u8, depth: u32) -> Res<Nbt> {
    if depth > DEEPEST {
        return Err("NBT is nested too deep".into());
    }
    let string = |r: &mut Reader| -> Res<String> {
        let n = r.u16()? as usize;
        Ok(from_java(r.take(n)?))
    };
    Ok(match kind {
        0 => End,
        1 => Byte(r.u8()? as i8),
        2 => Short(r.u16()? as i16),
        3 => Int(r.i32()?),
        4 => Long(r.i64()?),
        5 => Float(f32::from_bits(r.i32()? as u32)),
        6 => Double(f64::from_bits(r.i64()? as u64)),
        7 => {
            let n = r.length(1)?;
            Bytes(r.take(n)?.to_vec())
        }
        8 => Text(string(r)?),
        9 => {
            let kind = r.u8()?;
            // End takes no room, so the length would be free
            let n = if kind == 0 { r.i32().map(|_| 0)? } else { r.length(1)? };
            let l = (0..n).map(|_| read(r, kind, depth + 1)).collect::<Res<Vec<_>>>()?;
            // see `write`
            let plain = |v: Nbt| match v {
                Map(mut m) if m.len() == 1 && m[0].0.is_empty() => m.remove(0).1,
                v => v,
            };
            List(l.into_iter().map(plain).collect())
        }
        10 => {
            let mut m = Vec::new();
            loop {
                let kind = r.u8()?;
                if kind == 0 {
                    break Map(m);
                }
                let k = string(r)?;
                m.push((k, read(r, kind, depth + 1)?));
            }
        }
        11 => {
            let n = r.length(4)?;
            Ints((0..n).map(|_| r.i32()).collect::<Res<_>>()?)
        }
        12 => {
            let n = r.length(8)?;
            Longs((0..n).map(|_| r.i64()).collect::<Res<_>>()?)
        }
        k => return Err(format!("NBT has no type {k}")),
    })
}

/// Steps over one value, without building anything.
fn json_string(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' | '\\' => out.extend(['\\', c]),
            c if c < ' ' => out += &format!("\\u{:04x}", c as u32),
            c => out.push(c),
        }
    }
    out + "\""
}
pub fn skip(r: &mut Reader) -> Res<()> {
    let kind = r.u8()?;
    skip_content(r, kind, 0)
}
fn skip_content(r: &mut Reader, kind: u8, depth: u32) -> Res<()> {
    if depth > DEEPEST {
        return Err("NBT is nested too deep".into());
    }
    let fixed = |k| [0, 1, 2, 4, 8, 4, 8].get(k as usize).copied();
    match kind {
        0 => {}
        1..=6 => drop(r.take(fixed(kind).unwrap())?),
        7 | 11 | 12 => {
            let size = [1, 4, 8][(kind as usize).saturating_sub(10)];
            let n = r.length(size)?;
            r.take(n * size)?;
        }
        8 => {
            let n = r.u16()? as usize;
            r.take(n)?;
        }
        9 => {
            let kind = r.u8()?;
            let n = if kind == 0 { r.i32().map(|_| 0)? } else { r.length(1)? };
            for _ in 0..n {
                skip_content(r, kind, depth + 1)?;
            }
        }
        10 => loop {
            let kind = r.u8()?;
            if kind == 0 {
                break;
            }
            let n = r.u16()? as usize;
            r.take(n)?;
            skip_content(r, kind, depth + 1)?;
        },
        k => return Err(format!("NBT has no type {k}")),
    }
    Ok(())
}
