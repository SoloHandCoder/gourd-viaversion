//! What a packet contains, read from its bytes and written again. Numbers of registries mean what they mean in the version of the
//! [`Layout`] at hand; `step.rs` turns them into those of the next version.
use crate::data::Names;
use crate::layout::{ItemForm, Key, Kind, Layout, T};
use crate::nbt;
use std::rc::Rc;

pub type Res<X> = Result<X, String>;

#[derive(Clone, Debug, PartialEq)]
pub enum V {
    /// Nothing: a unit, an option without value, a field that isn't there, or the empty item.
    N,
    /// Every number and bool; f32 and f64 as their bits.
    I(i64),
    S(String),
    /// Anything that is only passed on, NBT and text included.
    B(Vec<u8>),
    /// A list, or the fields of a struct.
    L(Vec<V>),
    /// An option with a value.
    O(Box<V>),
    /// Which case of a switch (or side of an either), and its content.
    C(i32, Box<V>),
    Item(Box<Item>),
}
#[derive(Clone, Debug)]
pub struct Item {
    pub item: i32,
    pub count: i32,
    pub added: Vec<(i32, V)>,
    pub removed: Vec<i32>,
    /// How the server sent it.
    pub origin: Option<Rc<Origin>>,
    /// It lost something on the way to the client.
    pub changed: bool,
}
#[derive(Debug)]
pub struct Origin(pub V);
impl PartialEq for Item {
    fn eq(&self, o: &Self) -> bool {
        self.item == o.item && self.count == o.count && self.same_components(o)
    }
}
impl Item {
    /// The order doesn't matter.
    pub fn same_components(&self, o: &Item) -> bool {
        self.added.len() == o.added.len()
            && self.removed.len() == o.removed.len()
            && self.added.iter().all(|(k, v)| o.component(*k).is_some_and(|w| same_value(v, w)))
            && self.removed.iter().all(|k| o.removed.contains(k))
    }
    pub fn component(&self, id: i32) -> Option<&V> {
        self.added.iter().find(|c| c.0 == id).map(|c| &c.1)
    }
}
/// Like `==`, but the client may write NBT in another order.
pub fn same_value(a: &V, b: &V) -> bool {
    match (a, b) {
        (V::B(x), V::B(y)) => x == y || matches!((nbt::Nbt::parse(x), nbt::Nbt::parse(y)), (Ok(x), Ok(y)) if x == y),
        (V::L(x), V::L(y)) => x.len() == y.len() && x.iter().zip(y).all(|(x, y)| same_value(x, y)),
        (V::O(x), V::O(y)) => same_value(x, y),
        (V::C(i, x), V::C(j, y)) => i == j && same_value(x, y),
        _ => a == b,
    }
}
impl V {
    pub fn f32(v: f32) -> V {
        V::I(v.to_bits() as i64)
    }
    pub fn f64(v: f64) -> V {
        V::I(v.to_bits() as i64)
    }
    pub fn some(v: V) -> V {
        V::O(Box::new(v))
    }
    pub fn text(s: &str) -> V {
        V::B(nbt::Nbt::from(s).bytes())
    }
    pub fn int(&self) -> i64 {
        match self {
            V::I(v) => *v,
            _ => 0,
        }
    }
    pub fn as_f32(&self) -> f32 {
        f32::from_bits(self.int() as u32)
    }
    pub fn as_f64(&self) -> f64 {
        f64::from_bits(self.int() as u64)
    }
    pub fn str(&self) -> &str {
        match self {
            V::S(s) => s,
            _ => "",
        }
    }
    pub fn list(&self) -> &[V] {
        match self {
            V::L(l) => l,
            _ => &[],
        }
    }
}

pub struct Reader<'a> {
    pub data: &'a [u8],
    pub at: usize,
    /// The first number of the packet, for [`Kind::Above`].
    first: Option<i64>,
}
impl<'a> Reader<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Self { data, at: 0, first: None }
    }
    pub fn left(&self) -> usize {
        self.data.len() - self.at
    }
    pub fn take(&mut self, n: usize) -> Res<&'a [u8]> {
        if n > self.left() {
            return Err(format!("the packet is too short: {n} more bytes needed, {} left", self.left()));
        }
        self.at += n;
        Ok(&self.data[self.at - n..self.at])
    }
    pub fn rest(&mut self) -> &'a [u8] {
        self.take(self.left()).unwrap()
    }
    pub fn u8(&mut self) -> Res<u8> {
        Ok(self.take(1)?[0])
    }
    pub fn u16(&mut self) -> Res<u16> {
        Ok(u16::from_be_bytes(self.take(2)?.try_into().unwrap()))
    }
    pub fn i32(&mut self) -> Res<i32> {
        Ok(i32::from_be_bytes(self.take(4)?.try_into().unwrap()))
    }
    pub fn i64(&mut self) -> Res<i64> {
        Ok(i64::from_be_bytes(self.take(8)?.try_into().unwrap()))
    }
    pub fn varint(&mut self) -> Res<i32> {
        let mut v = 0u32;
        for i in 0..5 {
            let b = self.u8()?;
            v |= ((b & 127) as u32) << (7 * i);
            if b < 128 {
                return Ok(v as i32);
            }
        }
        Err("a number is too long".into())
    }
    pub fn varlong(&mut self) -> Res<i64> {
        let mut v = 0u64;
        for i in 0..10 {
            let b = self.u8()?;
            v |= ((b & 127) as u64) << (7 * i);
            if b < 128 {
                return Ok(v as i64);
            }
        }
        Err("a number is too long".into())
    }
    /// A length as varint, of things that take at least `size` bytes each.
    pub fn count(&mut self, size: usize) -> Res<usize> {
        let n = self.varint()?;
        self.check(n, size)
    }
    /// The same as four bytes.
    pub fn length(&mut self, size: usize) -> Res<usize> {
        let n = self.i32()?;
        self.check(n, size)
    }
    fn check(&self, n: i32, size: usize) -> Res<usize> {
        match usize::try_from(n) {
            Ok(n) if n.saturating_mul(size) <= self.left() => Ok(n),
            _ => Err(format!("a length of {n} is impossible with {} bytes left", self.left())),
        }
    }
    pub fn string(&mut self) -> Res<&'a str> {
        let n = self.count(1)?;
        std::str::from_utf8(self.take(n)?).map_err(|_| "text that isn't UTF-8".into())
    }
}

pub fn put_varint(out: &mut Vec<u8>, v: i32) {
    let mut v = v as u32;
    while v > 127 {
        out.push(v as u8 | 128);
        v >>= 7;
    }
    out.push(v as u8);
}
pub fn put_varlong(out: &mut Vec<u8>, v: i64) {
    let mut v = v as u64;
    while v > 127 {
        out.push(v as u8 | 128);
        v >>= 7;
    }
    out.push(v as u8);
}
pub fn put_string(out: &mut Vec<u8>, s: &str) {
    put_varint(out, s.len() as i32);
    out.extend(s.as_bytes());
}

/// Reads and writes in the format of one version.
#[derive(Clone, Copy)]
pub struct Format<'a> {
    pub layout: &'a Layout,
    pub names: &'a Names,
}

const DEEPEST: u32 = 60;

impl Format<'_> {
    /// `origins`: remember of each item how it was.
    pub fn read(&self, t: T, r: &mut Reader, origins: bool) -> Res<V> {
        self.value(t, r, origins, 0)
    }
    fn value(&self, t: T, r: &mut Reader, origins: bool, depth: u32) -> Res<V> {
        if depth > DEEPEST {
            return Err("the packet is nested too deep".into());
        }
        let depth = depth + 1;
        let bytes = |b: &[u8]| V::B(b.to_vec());
        let some = |b, f: &mut dyn FnMut() -> Res<V>| if b { f().map(V::some) } else { Ok(V::N) };
        Ok(match self.layout.kind(t) {
            Kind::Unit => V::N,
            Kind::Bool | Kind::U8 => V::I(r.u8()? as i64),
            Kind::I8 => V::I(r.u8()? as i8 as i64),
            Kind::U16 => V::I(r.u16()? as i64),
            Kind::I16 => V::I(r.u16()? as i16 as i64),
            Kind::I32 => V::I(r.i32()? as i64),
            Kind::F32 => V::I(r.i32()? as u32 as i64),
            Kind::I64 | Kind::F64 | Kind::Pos => V::I(r.i64()?),
            Kind::VarInt | Kind::Enum(_) | Kind::Reg(_) | Kind::State => V::I(r.varint()? as i64),
            Kind::VarLong | Kind::SectionBlock => V::I(r.varlong()?),
            Kind::Str | Kind::Id => V::S(r.string()?.into()),
            Kind::Bytes => {
                let n = r.count(1)?;
                bytes(r.take(n)?)
            }
            Kind::Rest => bytes(r.rest()),
            Kind::Raw(n) => bytes(r.take(*n)?),
            Kind::Uuid => bytes(r.take(16)?),
            Kind::Bitset(longs) => {
                let start = r.at;
                let size = if *longs { 8 } else { 1 };
                let n = r.count(size)?;
                r.take(n * size)?;
                bytes(&r.data[start..r.at])
            }
            Kind::SmallVec => {
                let start = r.at;
                let first = r.u8()?;
                if first != 0 {
                    r.take(5)?;
                    if first & 4 != 0 {
                        r.varint()?;
                    }
                }
                bytes(&r.data[start..r.at])
            }
            Kind::Nbt | Kind::Text(_) => {
                let start = r.at;
                nbt::skip(r)?;
                bytes(&r.data[start..r.at])
            }
            Kind::Opt(x) => {
                let b = r.u8()? != 0;
                some(b, &mut || self.value(*x, r, origins, depth))?
            }
            Kind::List(x) => {
                let n = r.count(self.smallest(*x))?;
                V::L((0..n).map(|_| self.value(*x, r, origins, depth)).collect::<Res<_>>()?)
            }
            Kind::Fixed(n, x) => V::L((0..*n).map(|_| self.value(*x, r, origins, depth)).collect::<Res<_>>()?),
            Kind::Struct(fields) => {
                let mut l: Vec<V> = Vec::with_capacity(fields.len());
                for f in fields {
                    let there = f.when.as_ref().is_none_or(|w| w.holds(l[w.field].int()));
                    let v = match self.layout.kind(f.ty) {
                        _ if !there => V::N,
                        Kind::Half(field, x) => {
                            let n = l[*field].int() >> 1;
                            if n < 0 || n as usize > r.left() {
                                return Err("too many parts".into());
                            }
                            V::L((0..n).map(|_| self.value(*x, r, origins, depth)).collect::<Res<_>>()?)
                        }
                        Kind::Grid([a, b], x) => {
                            let n = l[*a].int().saturating_mul(l[*b].int());
                            if n < 0 || n as usize > r.left() {
                                return Err("too many places".into());
                            }
                            V::L((0..n).map(|_| self.value(*x, r, origins, depth)).collect::<Res<_>>()?)
                        }
                        _ => self.value(f.ty, r, origins, depth)?,
                    };
                    if let V::I(i) = v {
                        r.first.get_or_insert(i);
                    }
                    l.push(v);
                }
                V::L(l)
            }
            Kind::Above => V::I(r.first.unwrap_or(0)),
            Kind::Half(..) | Kind::Grid(..) => return Err("a part of a list stands alone".into()),
            Kind::Holder(_, x) => match r.varint()? {
                0 => V::some(self.value(*x, r, origins, depth)?),
                n => V::I(n as i64 - 1),
            },
            Kind::Set(_) => match r.varint()? {
                0 => V::S(r.string()?.into()),
                n if n < 0 || n as usize - 1 > r.left() => return Err("a set is too long".into()),
                n => V::L((1..n).map(|_| Ok(V::I(r.varint()? as i64))).collect::<Res<_>>()?),
            },
            Kind::Switch(_, cases) => {
                let i = r.varint()?;
                match cases.get(i as usize) {
                    Some(Some(x)) => V::C(i, self.value(*x, r, origins, depth)?.into()),
                    _ => return Err(format!("{}: unknown kind {i}", self.layout.types[t].name)),
                }
            }
            Kind::Either(a, b) => {
                let left = r.u8()? != 0;
                V::C(!left as i32, self.value(if left { *a } else { *b }, r, origins, depth)?.into())
            }
            Kind::Item(form) => self.item(*form, r, origins, depth)?,
            Kind::Meta => {
                let Kind::Switch(_, cases) = self.layout.kind(self.layout.named["entity_value"]) else { return Err("entity_value".into()) };
                let mut l = Vec::new();
                loop {
                    let index = r.u8()?;
                    if index == 255 {
                        break V::L(l);
                    }
                    let i = r.varint()?;
                    let Some(Some(x)) = cases.get(i as usize) else { return Err(format!("unknown metadata type {i}")) };
                    l.push(V::L(vec![V::I(index as i64), V::C(i, self.value(*x, r, origins, depth)?.into())]));
                }
            }
            Kind::Equipment => {
                let mut l = Vec::new();
                loop {
                    let slot = r.u8()?;
                    l.push(V::L(vec![V::I(slot as i64 & 127), self.item(ItemForm::Stack, r, origins, depth)?]));
                    if slot < 128 {
                        break V::L(l);
                    }
                }
            }
            Kind::Chunk => return Err("chunks are read in another way".into()),
        })
    }
    /// How many bytes it takes at least, so that lengths can be checked. 0 bytes per element would be free.
    fn smallest(&self, t: T) -> usize {
        match self.layout.kind(t) {
            Kind::I64 | Kind::F64 | Kind::Pos => 8,
            Kind::Uuid => 16,
            Kind::Raw(n) => *n,
            _ => 1,
        }
    }
    fn item(&self, form: ItemForm, r: &mut Reader, origins: bool, depth: u32) -> Res<V> {
        let (item, count) = match form {
            ItemForm::Template => (r.varint()?, r.varint()?),
            _ => match r.varint()? {
                n if n <= 0 => return Ok(V::N),
                n => (r.varint()?, n),
            },
        };
        let Kind::Switch(_, cases) = self.layout.kind(self.layout.named["component"]) else { return Err("component".into()) };
        let (add, remove) = (r.varint()?, r.varint()?);
        if add < 0 || remove < 0 || add as usize + remove as usize > cases.len() {
            return Err("an item has too many components".into());
        }
        let mut added = Vec::with_capacity(add as usize);
        for _ in 0..add {
            let id = r.varint()?;
            let Some(Some(x)) = cases.get(id as usize) else { return Err(format!("unknown item component {id}")) };
            let v = if form == ItemForm::Sized {
                let n = r.count(1)?;
                let mut part = Reader::new(r.take(n)?);
                let v = self.value(*x, &mut part, origins, depth)?;
                if part.left() > 0 {
                    return Err(format!("item component {id} is too long"));
                }
                v
            } else {
                self.value(*x, r, origins, depth)?
            };
            added.push((id, v));
        }
        let removed = (0..remove).map(|_| r.varint()).collect::<Res<_>>()?;
        let mut i = Item { item, count, added, removed, origin: None, changed: false };
        if origins {
            i.origin = Some(Rc::new(Origin(V::Item(Box::new(i.clone())))));
        }
        Ok(V::Item(Box::new(i)))
    }

    pub fn write(&self, t: T, v: &V, out: &mut Vec<u8>) -> Res<()> {
        let wrong = || Err(format!("{}: {v:?} doesn't fit", self.layout.types[t].name));
        match (self.layout.kind(t), v) {
            (Kind::Unit, _) => {}
            (Kind::Bool, V::I(v)) => out.push((*v != 0) as u8),
            (Kind::U8 | Kind::I8, V::I(v)) => out.push(*v as u8),
            (Kind::U16 | Kind::I16, V::I(v)) => out.extend((*v as u16).to_be_bytes()),
            (Kind::I32 | Kind::F32, V::I(v)) => out.extend((*v as i32).to_be_bytes()),
            (Kind::I64 | Kind::F64 | Kind::Pos, V::I(v)) => out.extend(v.to_be_bytes()),
            (Kind::VarInt | Kind::Enum(_) | Kind::Reg(_) | Kind::State, V::I(v)) => put_varint(out, *v as i32),
            (Kind::VarLong | Kind::SectionBlock, V::I(v)) => put_varlong(out, *v),
            (Kind::Str | Kind::Id, V::S(s)) => put_string(out, s),
            (Kind::Bytes, V::B(b)) => {
                put_varint(out, b.len() as i32);
                out.extend(b);
            }
            (Kind::Raw(n), V::B(b)) if b.len() != *n => return wrong(),
            (Kind::Rest | Kind::Raw(_) | Kind::Uuid | Kind::Bitset(_) | Kind::SmallVec | Kind::Nbt | Kind::Text(_), V::B(b)) => out.extend(b),
            (Kind::Above, _) => {}
            (Kind::Opt(_), V::N) => out.push(0),
            (Kind::Opt(x), V::O(v)) => {
                out.push(1);
                self.write(*x, v, out)?;
            }
            (Kind::List(x), V::L(l)) => {
                put_varint(out, l.len() as i32);
                l.iter().try_for_each(|v| self.write(*x, v, out))?;
            }
            (Kind::Fixed(n, x), V::L(l)) if l.len() == *n => l.iter().try_for_each(|v| self.write(*x, v, out))?,
            (Kind::Struct(fields), V::L(l)) if l.len() == fields.len() => {
                for (f, v) in fields.iter().zip(l) {
                    if f.when.as_ref().is_some_and(|w| !w.holds(l[w.field].int())) {
                        continue;
                    }
                    match (self.layout.kind(f.ty), v) {
                        (Kind::Half(_, x) | Kind::Grid(_, x), V::L(l)) => l.iter().try_for_each(|v| self.write(*x, v, out))?,
                        _ => self.write(f.ty, v, out).map_err(|e| format!("{}: {e}", f.name))?,
                    }
                }
            }
            (Kind::Holder(..), V::I(n)) => put_varint(out, *n as i32 + 1),
            (Kind::Holder(_, x), V::O(v)) => {
                out.push(0);
                self.write(*x, v, out)?;
            }
            (Kind::Set(_), V::S(s)) => {
                out.push(0);
                put_string(out, s);
            }
            (Kind::Set(_), V::L(l)) => {
                put_varint(out, l.len() as i32 + 1);
                l.iter().for_each(|v| put_varint(out, v.int() as i32));
            }
            (Kind::Switch(_, cases), V::C(i, v)) => {
                let Some(Some(x)) = cases.get(*i as usize) else { return wrong() };
                put_varint(out, *i);
                self.write(*x, v, out)?;
            }
            (Kind::Either(a, b), V::C(i, v)) => {
                out.push((*i == 0) as u8);
                self.write(if *i == 0 { *a } else { *b }, v, out)?;
            }
            (Kind::Item(ItemForm::Stack | ItemForm::Sized), V::N) => out.push(0),
            (Kind::Item(form), V::Item(i)) => self.write_item(*form, i, out)?,
            (Kind::Meta, V::L(l)) => {
                let t = self.layout.named["entity_value"];
                for e in l {
                    let V::L(e) = e else { return wrong() };
                    out.push(e[0].int() as u8);
                    self.write(t, &e[1], out)?;
                }
                out.push(255);
            }
            (Kind::Equipment, V::L(l)) if !l.is_empty() => {
                for (n, e) in l.iter().enumerate() {
                    let V::L(e) = e else { return wrong() };
                    out.push(e[0].int() as u8 | if n + 1 < l.len() { 128 } else { 0 });
                    match &e[1] {
                        V::Item(i) => self.write_item(ItemForm::Stack, i, out)?,
                        _ => out.push(0),
                    }
                }
            }
            _ => return wrong(),
        }
        Ok(())
    }
    fn write_item(&self, form: ItemForm, i: &Item, out: &mut Vec<u8>) -> Res<()> {
        let (a, b) = if form == ItemForm::Template { (i.item, i.count) } else { (i.count, i.item) };
        put_varint(out, a);
        put_varint(out, b);
        put_varint(out, i.added.len() as i32);
        put_varint(out, i.removed.len() as i32);
        let Kind::Switch(_, cases) = self.layout.kind(self.layout.named["component"]) else { return Err("component".into()) };
        for (id, v) in &i.added {
            let Some(Some(x)) = cases.get(*id as usize) else { return Err(format!("unknown item component {id}")) };
            put_varint(out, *id);
            if form == ItemForm::Sized {
                let mut part = Vec::new();
                self.write(*x, v, &mut part)?;
                put_varint(out, part.len() as i32);
                out.extend(part);
            } else {
                self.write(*x, v, out).map_err(|e| format!("component {id}: {e}"))?;
            }
        }
        i.removed.iter().for_each(|id| put_varint(out, *id));
        Ok(())
    }

    /// The value a field has if the other version doesn't know it.
    pub fn default(&self, t: T, text: Option<&str>) -> Res<V> {
        let fail = || format!("{}: no such default: {text:?}", self.layout.types[t].name);
        Ok(match self.layout.kind(t) {
            Kind::F32 => V::f32(text.map_or(Ok(0.), str::parse).map_err(|_| fail())?),
            Kind::F64 => V::f64(text.map_or(Ok(0.), str::parse).map_err(|_| fail())?),
            Kind::Bool => V::I((text == Some("true")) as i64),
            Kind::U8 | Kind::I8 | Kind::U16 | Kind::I16 | Kind::I32 | Kind::I64 | Kind::Pos | Kind::VarInt | Kind::VarLong | Kind::SectionBlock | Kind::Above => {
                V::I(text.map_or(Ok(0), str::parse).map_err(|_| fail())?)
            }
            Kind::Enum(n) => text.map_or(Some(0), |s| n.iter().position(|x| x == s)).map(|i| V::I(i as i64)).ok_or_else(fail)?,
            Kind::State => V::I(0),
            Kind::Str | Kind::Id => V::S(text.unwrap_or("").into()),
            Kind::Unit | Kind::Opt(_) | Kind::Item(ItemForm::Stack | ItemForm::Sized) | Kind::Half(..) | Kind::Grid(..) => V::N,
            Kind::Bytes | Kind::Rest => V::B(Vec::new()),
            Kind::Bitset(_) | Kind::SmallVec => V::B(vec![0]),
            Kind::Raw(n) => V::B(vec![0; *n]),
            Kind::Uuid => V::B(vec![0; 16]),
            Kind::Nbt => V::B(vec![10, 0]),
            Kind::Text(_) => V::text(text.unwrap_or("")),
            Kind::List(_) | Kind::Set(_) | Kind::Meta | Kind::Equipment => V::L(Vec::new()),
            Kind::Fixed(n, x) => V::L(vec![self.default(*x, text)?; *n]),
            Kind::Struct(fields) => {
                let mut l: Vec<V> = Vec::new();
                for f in fields {
                    let there = f.when.as_ref().is_none_or(|w| w.field < l.len() && w.holds(l[w.field].int()));
                    l.push(if there { self.default(f.ty, f.default.as_deref())? } else { V::N });
                }
                V::L(l)
            }
            Kind::Reg(_) => V::I(0),
            Kind::Holder(_, x) => match (text, self.layout.kind(*x)) {
                // such as a sound by its name
                (Some(s), Kind::Struct(f)) if !f.is_empty() => {
                    let mut l = vec![V::S(format!("minecraft:{s}"))];
                    for f in &f[1..] {
                        l.push(self.default(f.ty, None)?);
                    }
                    V::some(V::L(l))
                }
                _ => V::I(0),
            },
            Kind::Switch(key, cases) => {
                let i = match (key, text) {
                    (Key::Enum(n), Some(s)) => n.iter().position(|x| x == s).ok_or_else(fail)?,
                    _ => 0,
                };
                V::C(i as i32, self.default(cases[i].ok_or_else(fail)?, None)?.into())
            }
            Kind::Either(a, _) => V::C(0, self.default(*a, text)?.into()),
            Kind::Item(_) | Kind::Chunk => return Err(fail()),
        })
    }
}

/// A set of bits in the other form: bytes with the lowest first, or longs.
pub fn other_bitset(data: &[u8], to_longs: bool) -> Res<Vec<u8>> {
    let mut r = Reader::new(data);
    let mut out = Vec::with_capacity(data.len() + 8);
    if to_longs {
        let n = r.count(1)?;
        let bytes = r.take(n)?;
        put_varint(&mut out, n.div_ceil(8) as i32);
        for part in bytes.chunks(8) {
            out.extend((0..8).rev().map(|i| part.get(i).copied().unwrap_or(0)));
        }
    } else {
        let n = r.count(8)?;
        let mut bytes = Vec::new();
        for _ in 0..n {
            bytes.extend(r.i64()?.to_le_bytes());
        }
        let used = bytes.iter().rposition(|b| *b != 0).map_or(0, |i| i + 1);
        put_varint(&mut out, used as i32);
        out.extend(&bytes[..used]);
    }
    Ok(out)
}
/// The three numbers of [`Kind::SmallVec`].
pub fn small_vec(data: &[u8]) -> Res<[f64; 3]> {
    let mut r = Reader::new(data);
    let low = r.u8()?;
    if low == 0 {
        return Ok([0.; 3]);
    }
    let all = low as u64 | (r.u8()? as u64) << 8 | (r.i32()? as u32 as u64) << 16;
    let mut scale = (low & 3) as u64;
    if low & 4 != 0 {
        scale |= (r.varint()? as u32 as u64) << 2;
    }
    let part = |shift: u32| (((all >> shift) & 32767) as f64).min(32766.) * 2. / 32766. - 1.;
    Ok([3, 18, 33].map(|s| part(s) * scale as f64))
}
pub fn put_small_vec(v: [f64; 3]) -> Vec<u8> {
    let v = v.map(|x| if x.is_nan() { 0. } else { x.clamp(-1.7179869183E10, 1.7179869183E10) });
    let most = v.iter().fold(0f64, |a, x| a.max(x.abs()));
    if most < 3.051944088384301E-5 {
        return vec![0];
    }
    let scale = most.ceil() as u64;
    let more = scale & 3 != scale;
    let part = |x: f64| ((x / scale as f64 * 0.5 + 0.5) * 32766.).round() as u64;
    let all = if more { scale & 3 | 4 } else { scale } | part(v[0]) << 3 | part(v[1]) << 18 | part(v[2]) << 33;
    let mut out = vec![all as u8, (all >> 8) as u8];
    out.extend(((all >> 16) as u32).to_be_bytes());
    if more {
        put_varint(&mut out, (scale >> 2) as i32);
    }
    out
}
