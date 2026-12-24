//! Reads the descriptions of packets in `protocols/`. docs/ADDING_A_VERSION.md explains how they are written.
use crate::data::Names;
use crate::value::Res;
use std::collections::HashMap;

/// A type, as its place in [`Layout::types`].
pub type T = usize;
/// A registry, as its place in the list that all versions share.
pub type Reg = usize;

#[derive(Debug)]
pub enum Kind {
    Unit,
    Bool,
    U8,
    I8,
    U16,
    I16,
    I32,
    I64,
    F32,
    F64,
    VarInt,
    VarLong,
    Str,
    Id,
    /// With its length in front.
    Bytes,
    /// Everything that is left of the packet.
    Rest,
    /// So many bytes.
    Raw(usize),
    Uuid,
    Pos,
    /// As bytes, or before 26.3 as longs.
    Bitset(bool),
    /// A direction with few bits.
    SmallVec,
    Nbt,
    /// Text as NBT; the older form (before 1.21.5) names some things in another way.
    Text(TextForm),
    Opt(T),
    List(T),
    Fixed(usize, T),
    Struct(Vec<Field>),
    Enum(Vec<String>),
    Reg(Reg),
    /// Registered, or written out.
    Holder(Reg, T),
    /// Several of a registry, or a tag.
    Set(Reg),
    Switch(Key, Vec<Option<T>>),
    Either(T, T),
    State,
    Item(ItemForm),
    Meta,
    Equipment,
    Chunk,
    SectionBlock,
    /// As many as half of the value of another field.
    Half(usize, T),
    /// As many as two fields multiplied: the width and height of a recipe.
    Grid([usize; 2], T),
    /// Nothing, but it has the value of the first number of the packet.
    Above,
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TextForm {
    New,
    /// Before 1.21.5.
    Old,
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ItemForm {
    /// The count comes first, 0 is empty.
    Stack,
    /// Never empty.
    Template,
    /// Like a stack, but each component has its length in front.
    Sized,
    /// The same, before components.
    #[allow(dead_code)]
    Plain,
}
#[derive(Debug)]
pub enum Key {
    Enum(Vec<String>),
    Reg(Reg),
}
#[derive(Debug)]
pub struct Field {
    pub name: String,
    pub ty: T,
    pub when: Option<When>,
    pub default: Option<String>,
}
/// A field that is only there if another one has a certain value.
#[derive(Debug, PartialEq, Clone)]
pub struct When {
    pub field: usize,
    pub mask: Option<i64>,
    pub test: Test,
}
#[derive(Debug, PartialEq, Clone)]
pub enum Test {
    Set,
    Is(Vec<i64>),
    Less(i64),
    More(i64),
}
impl When {
    pub fn holds(&self, v: i64) -> bool {
        let v = self.mask.map_or(v, |m| v & m);
        match &self.test {
            Test::Set => v != 0,
            Test::Is(l) => l.contains(&v),
            Test::Less(n) => v < *n,
            Test::More(n) => v > *n,
        }
    }
}

pub struct Type {
    /// Its name, or where it was written, such as `component.lore`.
    pub name: String,
    pub kind: Kind,
}
/// All packets of one version.
pub struct Layout {
    pub types: Vec<Type>,
    pub named: HashMap<String, T>,
    /// By direction (`play_s2c`) and number.
    pub packets: HashMap<&'static str, Vec<Option<T>>>,
}
impl Layout {
    pub fn kind(&self, t: T) -> &Kind {
        &self.types[t].kind
    }
}

#[derive(Default)]
pub struct Registries(Vec<String>);
impl Registries {
    pub fn number(&mut self, name: &str) -> Reg {
        self.0.iter().position(|x| x == name).unwrap_or_else(|| {
            self.0.push(name.into());
            self.0.len() - 1
        })
    }
    pub fn get(&self, name: &str) -> Option<Reg> {
        self.0.iter().position(|x| x == name)
    }
    pub fn name(&self, r: Reg) -> &str {
        &self.0[r]
    }
    pub fn len(&self) -> usize {
        self.0.len()
    }
}

#[derive(Clone, Debug)]
enum Expr {
    Name(String, Vec<Expr>),
    Struct(Vec<Raw>),
    Enum(Vec<String>),
    Switch(Box<Expr>, Vec<(String, Expr)>),
}
#[derive(Clone, Debug)]
struct Raw {
    name: String,
    when: Option<(String, Option<i64>, Test)>,
    ty: Expr,
    default: Option<String>,
}
/// `registry from -> to`: what an older version shows instead, or how it called the same.
#[derive(Clone, Debug)]
pub struct Replace {
    pub registry: String,
    pub from: String,
    pub to: String,
}

/// What a file says, together with the files of all newer versions.
#[derive(Clone, Default)]
pub struct Source {
    types: HashMap<String, (Vec<String>, Expr)>,
    packets: HashMap<(String, String), Expr>,
    pub replace: Vec<Replace>,
}

struct Tokens<'a> {
    all: Vec<(&'a str, usize)>,
    at: usize,
    file: &'a str,
}
impl<'a> Tokens<'a> {
    fn new(file: &'a str, text: &'a str) -> Self {
        let mut all = Vec::new();
        for (n, line) in text.lines().enumerate() {
            let line = line.split('#').next().unwrap();
            if line.starts_with("replace ") {
                continue;
            }
            let mut rest = line;
            while let Some(c) = rest.chars().next() {
                let word = |c: char| c.is_ascii_alphanumeric() || "_/.-".contains(c);
                let len = if word(c) { rest.find(|c| !word(c)).unwrap_or(rest.len()) } else { c.len_utf8() };
                if !c.is_whitespace() {
                    all.push((&rest[..len], n + 1));
                }
                rest = &rest[len..];
            }
        }
        Self { all, at: 0, file }
    }
    fn peek(&self) -> &'a str {
        self.all.get(self.at).map_or("", |t| t.0)
    }
    fn next(&mut self) -> &'a str {
        self.at += 1;
        self.all.get(self.at - 1).map_or("", |t| t.0)
    }
    fn fail<X>(&self, what: &str) -> Res<X> {
        let (t, line) = self.all.get(self.at.saturating_sub(1)).copied().unwrap_or(("the end", 0));
        Err(format!("protocols/{}.txt, line {line}, at {t}: {what}", self.file))
    }
    fn expect(&mut self, t: &str) -> Res<()> {
        if self.next() == t { Ok(()) } else { self.fail(&format!("expected {t}")) }
    }
    fn eat(&mut self, t: &str) -> bool {
        let yes = self.peek() == t;
        self.at += yes as usize;
        yes
    }
    fn number(&mut self) -> Res<i64> {
        self.next().parse().or_else(|_| self.fail("expected a number"))
    }
    fn expr(&mut self) -> Res<Expr> {
        match self.next() {
            "{" => {
                let mut fields = Vec::new();
                while !self.eat("}") {
                    let name = self.next().to_string();
                    let when = if self.eat("?") { Some(self.when()?) } else { None };
                    self.expect(":")?;
                    let ty = self.expr()?;
                    let default = if self.eat("=") { Some(self.next().to_string()) } else { None };
                    fields.push(Raw { name, when, ty, default });
                    if !self.eat(",") {
                        self.expect("}")?;
                        break;
                    }
                }
                Ok(Expr::Struct(fields))
            }
            "enum" => {
                self.expect("(")?;
                let mut names = Vec::new();
                while !self.eat(")") {
                    match self.next() {
                        "" => return self.fail("the enum doesn't end"),
                        n => names.push(n.into()),
                    }
                }
                Ok(Expr::Enum(names))
            }
            "switch" => {
                let key = self.expr()?;
                self.expect("{")?;
                let mut cases = Vec::new();
                while !self.eat("}") {
                    let name = self.next().to_string();
                    self.expect(":")?;
                    cases.push((name, self.expr()?));
                    if !self.eat(",") {
                        self.expect("}")?;
                        break;
                    }
                }
                Ok(Expr::Switch(key.into(), cases))
            }
            n if n.starts_with(|c: char| c.is_ascii_alphanumeric()) => {
                let mut args = Vec::new();
                if self.eat("<") {
                    while !self.eat(">") {
                        args.push(self.expr()?);
                        if !self.eat(",") {
                            self.expect(">")?;
                            break;
                        }
                    }
                }
                Ok(Expr::Name(n.into(), args))
            }
            _ => self.fail("expected a type"),
        }
    }
    fn when(&mut self) -> Res<(String, Option<i64>, Test)> {
        let field = self.next().to_string();
        let mask = if self.eat("&") { Some(self.number()?) } else { None };
        let test = if self.eat("=") {
            let mut l = vec![self.number()?];
            while self.eat(",") {
                l.push(self.number()?);
            }
            Test::Is(l)
        } else if self.eat("<") {
            Test::Less(self.number()?)
        } else if self.eat(">") {
            Test::More(self.number()?)
        } else {
            Test::Set
        };
        Ok((field, mask, test))
    }
}

impl Source {
    /// Adds what `text` says to the version after it.
    pub fn read(&mut self, file: &str, text: &str) -> Res<()> {
        self.replace.clear();
        for line in text.lines().filter_map(|l| l.split('#').next()?.trim().strip_prefix("replace ")) {
            let parts = line.split_once(' ').and_then(|(r, l)| Some((r, l.split_once(" -> ")?)));
            let Some((registry, (from, to))) = parts else {
                return Err(format!("protocols/{file}.txt: `replace {line}` should be `replace registry name -> name`"));
            };
            for from in from.split_whitespace() {
                self.replace.push(Replace { registry: registry.into(), from: from.into(), to: to.trim().into() });
            }
        }
        let mut t = Tokens::new(file, text);
        while !t.peek().is_empty() {
            match t.next() {
                "type" => {
                    let name = t.next().to_string();
                    let mut params = Vec::new();
                    if t.eat("<") {
                        params.push(t.next().to_string());
                        t.expect(">")?;
                    }
                    t.expect("=")?;
                    let e = t.expr()?;
                    self.types.insert(name, (params, e));
                }
                "packet" => {
                    let key = (t.next().to_string(), t.next().to_string());
                    let e = t.expr()?;
                    self.packets.insert(key, e);
                }
                "case" => {
                    let (ty, name) = (t.next(), t.next().to_string());
                    t.expect(":")?;
                    let e = t.expr()?;
                    let Some((_, Expr::Switch(_, cases))) = self.types.get_mut(ty) else {
                        return t.fail("case needs a type that is a switch");
                    };
                    cases.retain(|c| c.0 != name);
                    cases.push((name, e));
                }
                _ => return t.fail("expected type, packet, case or replace"),
            }
        }
        Ok(())
    }

    pub fn layout(&self, names: &Names, regs: &mut Registries) -> Res<Layout> {
        let mut b = Builder { src: self, names, regs, types: Vec::new(), named: HashMap::new() };
        let mut packets = HashMap::new();
        for (key, list) in &names.lists {
            let Some(state) = key.strip_prefix("packets/") else { continue };
            let common = format!("common_{}", &state[state.len() - 3..]);
            let mut all = Vec::new();
            for name in list.iter() {
                let e = [state, &common].iter().find_map(|s| self.packets.get(&(s.to_string(), name.to_string())));
                all.push(e.map(|e| b.expr(&format!("{state}.{name}"), e, &[])).transpose()?);
            }
            packets.insert(state, all);
        }
        for t in ["component", "entity_value", "item_id", "slot"] {
            b.expr(t, &Expr::Name(t.into(), Vec::new()), &[])?;
        }
        let Builder { types, named, .. } = b;
        Ok(Layout { types: types.into_iter().map(|t| t.expect("every type is filled in")).collect(), named, packets })
    }
}

struct Builder<'a> {
    src: &'a Source,
    names: &'a Names,
    regs: &'a mut Registries,
    types: Vec<Option<Type>>,
    named: HashMap<String, T>,
}
type Args<'a> = [(String, T)];
impl Builder<'_> {
    fn add(&mut self, name: &str, kind: Kind) -> T {
        self.types.push(Some(Type { name: name.into(), kind }));
        self.types.len() - 1
    }
    fn expr(&mut self, at: &str, e: &Expr, args: &Args) -> Res<T> {
        if let Expr::Name(n, a) = e {
            if let Some((_, t)) = args.iter().find(|(p, _)| p == n) {
                return Ok(*t);
            }
            if let Some(t) = self.named.get(n) {
                return Ok(*t);
            }
            if let Some((params, def)) = self.src.types.get(n) {
                if params.len() != a.len() {
                    return Err(format!("{at}: {n} needs {} types in <>", params.len()));
                }
                let given = params.iter().zip(a).map(|(p, x)| Ok((p.clone(), self.expr(at, x, args)?))).collect::<Res<Vec<_>>>()?;
                // it may contain itself, so it gets its place first
                let slot = self.types.len();
                self.types.push(None);
                if a.is_empty() {
                    self.named.insert(n.clone(), slot);
                }
                let kind = self.kind(n, def, &given)?;
                self.types[slot] = Some(Type { name: n.clone(), kind });
                return Ok(slot);
            }
        }
        let slot = self.types.len();
        self.types.push(None);
        let kind = self.kind(at, e, args)?;
        self.types[slot] = Some(Type { name: at.into(), kind });
        Ok(slot)
    }
    fn reg(&mut self, e: Option<&Expr>, at: &str) -> Res<Reg> {
        match e {
            Some(Expr::Name(n, _)) => Ok(self.regs.number(n)),
            _ => Err(format!("{at}: a registry is missing")),
        }
    }
    fn kind(&mut self, at: &str, e: &Expr, args: &Args) -> Res<Kind> {
        Ok(match e {
            Expr::Enum(n) => Kind::Enum(n.clone()),
            Expr::Struct(raw) => {
                let mut fields = Vec::new();
                for r in raw {
                    let when = match &r.when {
                        None => None,
                        Some((f, mask, test)) => {
                            let field = raw.iter().position(|x| x.name == *f).ok_or(format!("{at}.{}: there is no field {f}", r.name))?;
                            Some(When { field, mask: *mask, test: test.clone() })
                        }
                    };
                    let ty = match &r.ty {
                        Expr::Name(n, a) if n == "half" => {
                            let Some(Expr::Name(f, _)) = a.first() else { return Err(format!("{at}: half<field, type>")) };
                            let field = raw.iter().position(|x| x.name == *f).ok_or(format!("{at}: there is no field {f}"))?;
                            let t = self.expr(&format!("{at}.{}", r.name), &a[1], args)?;
                            self.add(at, Kind::Half(field, t))
                        }
                        Expr::Name(n, a) if n == "grid" => {
                            let field = |i: usize| match a.get(i) {
                                Some(Expr::Name(f, _)) => raw.iter().position(|x| x.name == *f).ok_or(format!("{at}: there is no field {f}")),
                                _ => Err(format!("{at}: grid<width, height, type>")),
                            };
                            let sides = [field(0)?, field(1)?];
                            let t = self.expr(&format!("{at}.{}", r.name), a.get(2).ok_or(format!("{at}: grid needs a type"))?, args)?;
                            self.add(at, Kind::Grid(sides, t))
                        }
                        ty => self.expr(&format!("{at}.{}", r.name), ty, args)?,
                    };
                    fields.push(Field { name: r.name.clone(), ty, when, default: r.default.clone() });
                }
                Kind::Struct(fields)
            }
            Expr::Switch(key, cases) => {
                let (key, names) = match &**key {
                    Expr::Enum(n) => (Key::Enum(n.clone()), n.clone()),
                    Expr::Name(n, a) if n == "reg" => {
                        let r = self.reg(a.first(), at)?;
                        let list = self.names.list(&format!("registry/{}", self.regs.name(r)));
                        (Key::Reg(r), list.iter().map(|s| s.to_string()).collect())
                    }
                    _ => return Err(format!("{at}: switch needs an enum or a registry")),
                };
                let mut out = Vec::new();
                for n in &names {
                    let e = cases.iter().find(|c| c.0 == *n).or_else(|| cases.iter().find(|c| c.0 == "_"));
                    out.push(e.map(|(_, e)| self.expr(&format!("{at}.{n}"), e, args)).transpose()?);
                }
                Kind::Switch(key, out)
            }
            Expr::Name(n, a) => {
                let number = |i: usize| match a.get(i) {
                    Some(Expr::Name(n, _)) => n.parse::<usize>().map_err(|_| format!("{at}: {n} is not a number")),
                    _ => Err(format!("{at}: a number is missing")),
                };
                let mut arg = |i: usize| self.expr(at, a.get(i).ok_or(format!("{at}: {n} needs a type"))?, args);
                match n.as_str() {
                    "unit" => Kind::Unit,
                    "above" => Kind::Above,
                    "bool" => Kind::Bool,
                    "u8" => Kind::U8,
                    "i8" => Kind::I8,
                    "u16" => Kind::U16,
                    "i16" => Kind::I16,
                    "i32" => Kind::I32,
                    "i64" => Kind::I64,
                    "f32" => Kind::F32,
                    "f64" => Kind::F64,
                    "varint" => Kind::VarInt,
                    "varlong" => Kind::VarLong,
                    "string" => Kind::Str,
                    "id" => Kind::Id,
                    "bytes" => Kind::Bytes,
                    "rest" => Kind::Rest,
                    "raw" => Kind::Raw(number(0)?),
                    "uuid" => Kind::Uuid,
                    "pos" => Kind::Pos,
                    "bitset" => Kind::Bitset(false),
                    "bitset_old" => Kind::Bitset(true),
                    "lpvec3" => Kind::SmallVec,
                    "nbt" => Kind::Nbt,
                    "text" => Kind::Text(TextForm::New),
                    "text_old" => Kind::Text(TextForm::Old),
                    "opt" => Kind::Opt(arg(0)?),
                    "list" => Kind::List(arg(0)?),
                    "fixed" => Kind::Fixed(number(0)?, arg(1)?),
                    "either" => Kind::Either(arg(0)?, arg(1)?),
                    "reg" => Kind::Reg(self.reg(a.first(), at)?),
                    "set" => Kind::Set(self.reg(a.first(), at)?),
                    "holder" => {
                        let t = arg(1)?;
                        Kind::Holder(self.reg(a.first(), at)?, t)
                    }
                    "state" => Kind::State,
                    "item" => Kind::Item(ItemForm::Stack),
                    "template" => Kind::Item(ItemForm::Template),
                    "sized_item" => Kind::Item(ItemForm::Sized),
                    "metadata" => Kind::Meta,
                    "equipment" => Kind::Equipment,
                    "chunk" => Kind::Chunk,
                    "section_block" => Kind::SectionBlock,
                    _ => return Err(format!("{at}: there is no type {n}")),
                }
            }
        })
    }
}
