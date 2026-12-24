//! One step: what is said in one version, said in the version next to it.
//!
//! Most of it follows from the descriptions in `protocols/` and the tables in `data/`: fields are matched by name, numbers of
//! blocks, items and so on by the name behind them. What can't be done that way is in `steps/`.
use crate::data::Names;
use crate::layout::{Key, Kind, Layout, Reg, Registries, Replace, T, TextForm};
use crate::nbt::Nbt;
use crate::value::{Format, Item, Res, V};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

pub struct Version {
    pub names: Names,
    pub layout: Layout,
    /// What it shows for things that only the next newer version has.
    pub replace: Vec<Replace>,
    /// For each entity type, its metadata: whose field it is, and the type.
    pub metadata: Vec<Rc<Vec<(String, i32)>>>,
    stacks: HashMap<&'static str, i64>,
}
impl Version {
    pub fn new(names: Names, layout: Layout, replace: Vec<Replace>) -> Self {
        let class = |name: &str| names.lists.get(format!("class/{name}").as_str());
        let of: HashMap<_, _> = names.list("entities").iter().filter_map(|e| e.split_once('=')).collect();
        let metadata = names.list("registry/entity_type").iter().map(|e| {
            let mut chain = Vec::new();
            let mut at = of.get(e).copied().unwrap_or("Entity");
            while let Some(c) = class(at) {
                chain.push((at, c));
                at = c[0];
            }
            let fields = chain.iter().rev().flat_map(|(name, c)| {
                let names = &names;
                c[1..].iter().filter_map(|f| f.split_once('=')).map(move |(field, ty)| {
                    let ty = names.number("registry/serializer", ty).unwrap_or(-1);
                    (format!("{name}.{field}").to_lowercase(), ty)
                })
            });
            Rc::new(fields.collect())
        });
        let metadata = metadata.collect();
        let stacks = names.lists.iter().filter_map(|(k, l)| Some((k.strip_prefix("stack/")?.parse::<i64>().ok()?, l)));
        let stacks = stacks.flat_map(|(n, l)| l.iter().map(move |i| (*i, n))).collect();
        Self { names, layout, replace, metadata, stacks }
    }
    pub fn format(&self) -> Format<'_> {
        Format { layout: &self.layout, names: &self.names }
    }
    pub fn stack_size(&self, item: &str) -> i64 {
        self.stacks.get(item).copied().unwrap_or(64)
    }
}

/// From the numbers of one version to those of the next. -1: there is nothing for it.
#[derive(Default)]
pub struct Map {
    pub to: Vec<i32>,
    /// It is only similar, not the same.
    pub replaced: Vec<bool>,
    pub identity: bool,
}
/// Finds what to show instead of `name`. A `*` stands for any text, the same on both sides.
fn replacement(list: &[Replace], registry: &str, name: &str) -> Option<String> {
    let of = |registry: &str| {
        list.iter().filter(|r| r.registry == registry).find_map(|r| {
            let Some((a, b)) = r.from.split_once('*') else { return (r.from == name).then(|| r.to.clone()) };
            let middle = name.strip_prefix(a)?.strip_suffix(b)?;
            Some(r.to.replace('*', middle))
        })
    };
    of(registry).or_else(|| if registry == "item" { of("block").map(|b| b.split('[').next().unwrap().into()) } else { None })
}
impl Map {
    /// `to_older`: `from` is the newer version, and `replace` belongs to the older one.
    pub fn new(registry: &str, from: &[&str], to: &[&str], replace: &[Replace], to_older: bool) -> Self {
        let at: HashMap<_, _> = to.iter().enumerate().map(|(i, n)| (*n, i as i32)).collect();
        let newer: HashSet<_> = if to_older { from } else { to }.iter().copied().collect();
        let mut map = Map::default();
        for name in from {
            let mut found = at.get(name).copied();
            let mut similar = false;
            if found.is_none() && to_older {
                if let Some(r) = replacement(replace, registry, name) {
                    let r = r.split('[').next().unwrap().to_string();
                    found = at.get(r.as_str()).copied();
                    // if the newer version doesn't have that name, the thing was only renamed
                    similar = newer.contains(r.as_str());
                }
            } else if found.is_none() {
                let renamed = replace.iter().find(|r| r.registry == registry && r.to == *name);
                found = renamed.and_then(|r| at.get(r.from.as_str()).copied());
            }
            map.to.push(found.unwrap_or(-1));
            map.replaced.push(similar);
        }
        map.identity = map.to.iter().enumerate().all(|(i, t)| i as i32 == *t);
        map
    }
    pub fn get(&self, i: i64) -> Option<(i32, bool)> {
        let t = *self.to.get(usize::try_from(i).ok()?)?;
        (t >= 0).then(|| (t, self.replaced[i as usize]))
    }
}

/// The numbers of all block states of `a` in `b`.
fn states(a: &Names, b: &Names, replace: &[Replace], to_older: bool) -> Vec<u32> {
    let mut out = Vec::with_capacity(a.states);
    for block in &a.blocks {
        let mut extra = Vec::new();
        let renamed = if to_older && b.block(block.name).is_none() { replacement(replace, "block", block.name) } else { None };
        let target = b.block(block.name).or_else(|| {
            if !to_older {
                return b.block(&replace.iter().find(|r| r.registry == "block" && r.to == block.name)?.from);
            }
            let renamed = renamed.as_deref()?;
            let (name, props) = renamed.split_once('[').unwrap_or((renamed, ""));
            extra = props.trim_end_matches(']').split(',').filter_map(|p| p.split_once('=')).collect();
            b.block(name)
        });
        let Some(t) = target else {
            out.extend(std::iter::repeat_n(0, block.count));
            continue;
        };
        if extra.is_empty() && (Rc::ptr_eq(&t.shape, &block.shape) || t.shape == block.shape) {
            out.extend((0..block.count).map(|i| (t.first + i) as u32));
            continue;
        }
        for i in 0..block.count {
            let mut wanted = extra.clone();
            wanted.extend(block.shape.values(i));
            out.push((t.first + t.shape.find(&wanted, t.default)) as u32);
        }
    }
    out
}

pub type TypeHook = fn(&mut Ctx, V, T, T) -> Res<Option<V>>;
/// What a hook makes of a packet.
pub enum Out {
    /// Go on as usual.
    Go(V),
    /// These instead, already in the next version.
    These(Vec<(&'static str, V)>),
}
pub type PacketHook = fn(&mut Ctx, V, T) -> Res<Out>;

/// The way in one direction between two neighbours.
pub struct Way {
    maps: Vec<Option<Rc<Map>>>,
    /// Registries whose numbers the server tells, but where nothing is lost.
    even: Vec<bool>,
    pub states: Option<Rc<Vec<u32>>>,
    types: HashMap<T, TypeHook>,
    pub packets: HashMap<&'static str, PacketHook>,
    fields: HashMap<String, FieldHook>,
    item: Option<ItemHook>,
    same: RefCell<HashMap<(T, T), bool>>,
    metadata: RefCell<HashMap<(i32, i32), Rc<Vec<i32>>>>,
    /// Names of texts that the other version doesn't have.
    pub missing_texts: HashSet<&'static str>,
}
/// What becomes of a field of an entity's metadata: fields of the next version.
pub type FieldHook = fn(&mut Ctx, V) -> Res<Vec<(&'static str, V)>>;
/// Changes an item after everything else; it gets the item as it was, too.
pub type ItemHook = fn(&mut Ctx, &Item, &mut Item) -> Res<()>;

pub struct Hooks {
    pub types: &'static [(&'static str, TypeHook)],
    pub packets: &'static [(&'static str, PacketHook)],
    pub fields: &'static [(&'static str, FieldHook)],
    pub item: Option<ItemHook>,
}
impl Hooks {
    pub const NONE: Hooks = Hooks { types: &[], packets: &[], fields: &[], item: None };
}
impl Way {
    pub fn new(a: &Version, b: &Version, replace: &[Replace], to_older: bool, regs: &Registries, hooks: Hooks) -> Self {
        let mut maps = Vec::new();
        let mut even = Vec::new();
        for r in 0..regs.len() {
            let name = regs.name(r);
            let list = |v: &Version, kind: &str| v.names.lists.get(format!("{kind}/{name}").as_str()).cloned();
            maps.push(match (list(a, "registry"), list(b, "registry")) {
                (Some(x), Some(y)) => Some(Rc::new(Map::new(name, &x, &y, replace, to_older))),
                _ => None,
            });
            even.push(match (list(a, "synced"), list(b, "synced")) {
                (Some(x), Some(y)) => {
                    let (new, old) = if to_older { (x, y) } else { (y, x) };
                    new.iter().all(|n| old.contains(n))
                }
                _ => false,
            });
        }
        let states = states(&a.names, &b.names, replace, to_older);
        let same = states.len() == b.names.states && states.iter().enumerate().all(|(i, s)| i as u32 == *s);
        let types = a.layout.types.iter().enumerate();
        let hook = |name: &str| match hooks.types.iter().find(|h| h.0 == name) {
            None if name == "argument" && to_older => Some(crate::steps::argument as TypeHook),
            h => h.map(|h| h.1),
        };
        let types = types.filter_map(|(i, t)| Some((i, hook(&t.name)?))).collect();
        let missing_texts = if to_older {
            let there: HashSet<_> = b.names.list("keys").iter().copied().collect();
            a.names.list("keys").iter().copied().filter(|k| !there.contains(k)).collect()
        } else {
            HashSet::new()
        };
        Self {
            maps,
            even,
            states: (!same).then(|| Rc::new(states)),
            types,
            packets: hooks.packets.iter().copied().collect(),
            fields: hooks.fields.iter().map(|(n, f)| (n.to_lowercase(), *f)).collect(),
            item: hooks.item,
            same: RefCell::default(),
            metadata: RefCell::default(),
            missing_texts,
        }
    }
    /// For registries whose numbers the game fixes.
    pub fn map(&self, r: Reg) -> Option<&Map> {
        self.maps.get(r)?.as_deref()
    }
    /// Whether every value of `ta` has the same bytes in the other version.
    pub fn same(&self, a: &Version, b: &Version, ta: T, tb: T) -> bool {
        if let Some(s) = self.same.borrow().get(&(ta, tb)) {
            return *s;
        }
        let s = self.compare(&a.layout, &b.layout, ta, tb, &mut HashSet::new());
        self.same.borrow_mut().insert((ta, tb), s);
        s
    }
    fn compare(&self, a: &Layout, b: &Layout, ta: T, tb: T, seen: &mut HashSet<(T, T)>) -> bool {
        if !seen.insert((ta, tb)) {
            return true;
        }
        if self.types.contains_key(&ta) {
            return false;
        }
        let reg = |r: &Reg| self.even[*r] || self.maps[*r].as_ref().is_some_and(|m| m.identity);
        let mut go = |x: T, y: T| self.compare(a, b, x, y, seen);
        match (a.kind(ta), b.kind(tb)) {
            (Kind::Opt(x), Kind::Opt(y)) | (Kind::List(x), Kind::List(y)) => go(*x, *y),
            (Kind::Fixed(n, x), Kind::Fixed(m, y)) | (Kind::Half(n, x), Kind::Half(m, y)) => n == m && go(*x, *y),
            (Kind::Struct(x), Kind::Struct(y)) => {
                x.len() == y.len() && x.iter().zip(y).all(|(x, y)| x.name == y.name && x.when == y.when && go(x.ty, y.ty))
            }
            (Kind::Enum(x), Kind::Enum(y)) => x == y,
            (Kind::Reg(x), Kind::Reg(y)) | (Kind::Set(x), Kind::Set(y)) => x == y && reg(x),
            (Kind::Holder(x, s), Kind::Holder(y, t)) => x == y && reg(x) && go(*s, *t),
            (Kind::Either(x, s), Kind::Either(y, t)) => go(*x, *y) && go(*s, *t),
            (Kind::Switch(k, x), Kind::Switch(l, y)) => {
                let keys = match (k, l) {
                    (Key::Enum(x), Key::Enum(y)) => x == y,
                    (Key::Reg(x), Key::Reg(y)) => x == y && reg(x),
                    _ => false,
                };
                keys && x.len() == y.len()
                    && x.iter().zip(y).all(|(x, y)| match (x, y) {
                        (Some(x), Some(y)) => go(*x, *y),
                        (x, y) => x.is_none() && y.is_none(),
                    })
            }
            (Kind::Item(x), Kind::Item(y)) => {
                let items = self.maps.iter().flatten().count() > 0;
                x == y && items && self.items_same(a, b, seen)
            }
            (Kind::State, Kind::State) | (Kind::SectionBlock, Kind::SectionBlock) => self.states.is_none(),
            (Kind::Text(x), Kind::Text(y)) => x == y && self.missing_texts.is_empty() && self.items_same(a, b, seen),
            (Kind::Meta | Kind::Equipment | Kind::Chunk, _) => false,
            (Kind::Raw(x), Kind::Raw(y)) => x == y,
            (Kind::Bitset(x), Kind::Bitset(y)) => x == y,
            (x, y) => std::mem::discriminant(x) == std::mem::discriminant(y),
        }
    }
    fn items_same(&self, a: &Layout, b: &Layout, seen: &mut HashSet<(T, T)>) -> bool {
        let (Some(x), Some(y)) = (a.named.get("component"), b.named.get("component")) else { return false };
        let (Some(i), Some(j)) = (a.named.get("item_id"), b.named.get("item_id")) else { return false };
        self.compare(a, b, *i, *j, seen) && self.compare(a, b, *x, *y, seen)
    }
}

/// The registries whose numbers the server tells while a client joins, for each version on the way.
#[derive(Default)]
pub struct Dynamic {
    /// By place on the way (0 is the server) and registry.
    pub lists: Vec<HashMap<String, Vec<String>>>,
    /// By step on the way and registry: to the client, to the server.
    pub maps: Vec<HashMap<Reg, [Rc<Map>; 2]>>,
}

/// One value on its way through one step.
pub struct Ctx<'a> {
    pub from: &'a Version,
    pub to: &'a Version,
    pub way: &'a Way,
    pub dynamic: Option<&'a HashMap<Reg, [Rc<Map>; 2]>>,
    pub regs: &'a Registries,
    pub to_client: bool,
    pub to_older: bool,
    /// The type of the entity that the packet is about, in `from`, and its number.
    pub entity: Option<i32>,
    pub id: i32,
    /// Something got lost, and it is in an item.
    pub changed: bool,
    pub in_item: bool,
    pub state: &'a mut crate::steps::State,
}
impl<'a> Ctx<'a> {
    pub fn map(&self, r: Reg) -> Option<&Map> {
        self.dynamic.and_then(|d| d.get(&r)).map(|m| &*m[!self.to_client as usize]).or(self.way.maps.get(r)?.as_deref())
    }
    pub fn register(&mut self, r: Reg, id: i64) -> Option<i64> {
        let Some(m) = self.map(r) else {
            return self.way.even[r].then_some(id);
        };
        let found = m.get(id);
        if found.is_none_or(|f| f.1) {
            self.changed = true;
        }
        found.map(|f| f.0 as i64)
    }
    pub fn by_name(&mut self, registry: &str, id: i64) -> Option<i64> {
        let r = self.regs.get(registry)?;
        self.register(r, id)
    }
    /// The number of a name in the next version, if the game fixes it.
    pub fn number(&self, registry: &str, name: &str) -> Option<i32> {
        self.to.names.number(&format!("registry/{registry}"), name)
    }
    pub fn name(&self, registry: &str, id: i32) -> &'static str {
        self.from.names.list(&format!("registry/{registry}")).get(id as usize).copied().unwrap_or("")
    }
    pub fn block_state(&self, id: i64) -> i64 {
        match &self.way.states {
            Some(s) => s.get(id as usize).copied().unwrap_or(0) as i64,
            None => id,
        }
    }
    /// The field of a struct of `from`.
    pub fn field<'v>(&self, t: T, v: &'v V, name: &str) -> &'v V {
        let Kind::Struct(f) = self.from.layout.kind(t) else { return &V::N };
        f.iter().position(|f| f.name == name).and_then(|i| v.list().get(i)).unwrap_or(&V::N)
    }
    pub fn field_mut<'v>(&self, t: T, v: &'v mut V, name: &str) -> Option<&'v mut V> {
        let Kind::Struct(f) = self.from.layout.kind(t) else { return None };
        let i = f.iter().position(|f| f.name == name)?;
        match v {
            V::L(l) => l.get_mut(i),
            _ => None,
        }
    }
    /// A struct of `to` with these fields; the others get their defaults.
    pub fn make(&self, t: T, fields: Vec<(&str, V)>) -> Res<V> {
        let Kind::Struct(all) = self.to.layout.kind(t) else { return Err("make needs a struct".into()) };
        let mut l: Vec<V> = Vec::new();
        let mut fields: HashMap<_, _> = fields.into_iter().collect();
        for f in all {
            let there = f.when.as_ref().is_none_or(|w| w.holds(l[w.field].int()));
            l.push(match fields.remove(f.name.as_str()) {
                Some(v) if there => v,
                _ if there => self.to.format().default(f.ty, f.default.as_deref())?,
                _ => V::N,
            });
        }
        match fields.keys().next() {
            Some(f) => Err(format!("{} has no field {f}", self.to.layout.types[t].name)),
            None => Ok(V::L(l)),
        }
    }
    /// The same for a packet such as `play_s2c.animate`.
    pub fn packet(&self, name: &str, fields: Vec<(&str, V)>) -> Res<V> {
        self.make(self.packet_type(name)?, fields)
    }
    pub fn packet_type(&self, name: &str) -> Res<T> {
        let (side, n) = name.split_once('.').unwrap_or(("", name));
        let id = self.to.names.number(&format!("packets/{side}"), n);
        id.and_then(|i| self.to.layout.packets[side][i as usize]).ok_or(format!("{} has no packet {name}", self.to.names.version))
    }

    /// Turns a packet into the one of that name in the next version, for hooks that change something afterwards.
    pub fn turn(&mut self, name: &str, ta: T, v: V) -> Res<Option<V>> {
        let tb = self.packet_type(name)?;
        self.plain(ta, tb, v)
    }
    /// Sets a field of a packet or struct of `to`.
    pub fn set(&self, t: T, v: &mut V, name: &str, new: V) {
        if let (Kind::Struct(f), V::L(l)) = (self.to.layout.kind(t), v) {
            if let Some(i) = f.iter().position(|f| f.name == name) {
                l[i] = new;
            }
        }
    }
    /// The number of a case in a switch of `to`.
    pub fn case(&self, t: T, name: &str) -> Option<i32> {
        match self.to.layout.kind(t) {
            Kind::Switch(Key::Enum(n), _) => n.iter().position(|x| x == name).map(|i| i as i32),
            Kind::Switch(Key::Reg(r), _) => self.number(self.regs.name(*r), name),
            _ => None,
        }
    }
    /// The name of the case that a value of a switch of `from` has.
    pub fn case_name(&self, t: T, v: &V) -> &'a str {
        let V::C(i, _) = v else { return "" };
        match self.from.layout.kind(t) {
            Kind::Switch(Key::Enum(n), _) => n.get(*i as usize).map_or("", |s| s),
            Kind::Switch(Key::Reg(r), _) => self.name(self.regs.name(*r), *i),
            _ => "",
        }
    }

    /// `None`: the next version has nothing for it.
    pub fn convert(&mut self, ta: T, tb: T, v: V) -> Res<Option<V>> {
        if self.way.same(self.from, self.to, ta, tb) {
            return Ok(Some(v));
        }
        match self.way.types.get(&ta) {
            Some(hook) => hook(self, v, ta, tb),
            None => self.plain(ta, tb, v),
        }
    }
    /// Without the hook of the type.
    pub fn plain(&mut self, ta: T, tb: T, v: V) -> Res<Option<V>> {
        let (a, b) = (self.from, self.to);
        let wrong = || Err(format!("{} can't become {}", a.layout.types[ta].name, b.layout.types[tb].name));
        Ok(Some(match (a.layout.kind(ta), b.layout.kind(tb), v) {
            (Kind::Opt(_), Kind::Opt(_), V::N) => V::N,
            (Kind::Opt(x), Kind::Opt(y), V::O(v)) => self.convert(*x, *y, *v)?.map_or(V::N, V::some),
            (Kind::Opt(_), _, V::N) => b.format().default(tb, None)?,
            (Kind::Opt(x), _, V::O(v)) => return self.convert(*x, tb, *v),
            (Kind::Item(_), Kind::Opt(_), V::N) => V::N,
            (Kind::Either(..), Kind::Either(..), v) => return self.either(ta, tb, v),
            // it became possible to give only the name
            (_, Kind::Either(y, _), v) => match self.convert(ta, *y, v)? {
                Some(v) => V::C(0, v.into()),
                None => return Ok(None),
            },
            (Kind::Either(x, _), _, V::C(0, v)) => return self.convert(*x, tb, *v),
            (Kind::Either(..), _, _) => return Ok(None),
            (Kind::Set(_), Kind::Id, V::S(tag)) | (Kind::Id, Kind::Set(_), V::S(tag)) => V::S(tag),
            (Kind::Set(_), Kind::Id, _) => return Ok(None),
            (_, Kind::Opt(y), v) => self.convert(ta, *y, v)?.map_or(V::N, V::some),
            (Kind::List(x), Kind::List(y), V::L(l)) | (Kind::Half(_, x), Kind::Half(_, y), V::L(l)) => {
                let mut out = Vec::with_capacity(l.len());
                for v in l {
                    out.extend(self.convert(*x, *y, v)?);
                }
                V::L(out)
            }
            (Kind::Fixed(n, x), Kind::Fixed(m, y), V::L(l)) if n == m => {
                let mut out = Vec::with_capacity(l.len());
                for v in l {
                    match self.convert(*x, *y, v)? {
                        Some(v) => out.push(v),
                        None => return Ok(None),
                    }
                }
                V::L(out)
            }
            (Kind::Struct(x), Kind::Struct(y), V::L(l)) => {
                let mut l: Vec<Option<V>> = l.into_iter().map(Some).collect();
                let mut out: Vec<V> = Vec::with_capacity(y.len());
                let there: Vec<bool> =
                    x.iter().map(|f| f.when.as_ref().is_none_or(|w| l[w.field].as_ref().is_some_and(|v| w.holds(v.int())))).collect();
                for f in y {
                    if f.when.as_ref().is_some_and(|w| !w.holds(out[w.field].int())) {
                        out.push(V::N);
                        continue;
                    }
                    let i = x.iter().position(|g| g.name == f.name);
                    let empty = |i: usize| matches!((a.layout.kind(x[i].ty), b.layout.kind(f.ty)), (Kind::Opt(_), k) if !matches!(k, Kind::Opt(_)));
                    match i.filter(|i| there[*i]).and_then(|i| Some((i, l[i].take()?))) {
                        // it was optional and isn't any more
                        Some((i, V::N)) if empty(i) => {
                            self.changed = true;
                            out.push(b.format().default(f.ty, f.default.as_deref())?);
                        }
                        Some((i, v)) => match self.convert(x[i].ty, f.ty, v)? {
                            Some(v) => out.push(v),
                            None => return Ok(None),
                        },
                        None => out.push(b.format().default(f.ty, f.default.as_deref())?),
                    }
                }
                if self.in_item && !self.changed {
                    for (f, v) in x.iter().zip(&l).filter_map(|(f, v)| Some((f, v.as_ref()?))) {
                        let usual = a.format().default(f.ty, f.default.as_deref());
                        self.changed |= !usual.is_ok_and(|u| u == *v);
                    }
                }
                V::L(out)
            }
            (Kind::Enum(x), Kind::Enum(y), V::I(i)) => {
                let Some(name) = x.get(i as usize) else { return Err(format!("{}: there is no {i}", a.layout.types[ta].name)) };
                match y.iter().position(|n| n == name) {
                    Some(i) => V::I(i as i64),
                    None => return Ok(None),
                }
            }
            (Kind::Reg(x), Kind::Reg(y), V::I(i)) if x == y => match self.register(*x, i) {
                Some(i) => V::I(i),
                None => return Ok(None),
            },
            (Kind::Reg(x) | Kind::Holder(x, _), Kind::Holder(y, _) | Kind::Reg(y), V::I(i)) if x == y => match self.register(*x, i) {
                Some(i) => V::I(i),
                None => return Ok(None),
            },
            (Kind::Holder(_, x), Kind::Holder(_, y), V::O(v)) => match self.convert(*x, *y, *v)? {
                Some(v) => V::some(v),
                None => return Ok(None),
            },
            (Kind::Set(_), Kind::Set(_), V::S(tag)) => V::S(tag),
            (Kind::Set(x), Kind::Set(y), V::L(l)) if x == y => V::L(l.iter().filter_map(|v| self.register(*x, v.int())).map(V::I).collect()),
            (Kind::Switch(k, x), Kind::Switch(l, y), V::C(i, v)) => {
                let j = match (k, l) {
                    (Key::Enum(k), Key::Enum(l)) => k.get(i as usize).and_then(|n| l.iter().position(|m| m == n)),
                    (Key::Reg(k), Key::Reg(l)) if k == l => self.register(*k, i as i64).map(|i| i as usize),
                    _ => return wrong(),
                };
                let (Some(j), Some(Some(s))) = (j, x.get(i as usize)) else { return Ok(None) };
                let Some(Some(t)) = y.get(j) else { return Ok(None) };
                match self.convert(*s, *t, *v)? {
                    Some(v) => V::C(j as i32, v.into()),
                    None => return Ok(None),
                }
            }
            (Kind::Item(_), Kind::Item(_), V::N) => V::N,
            (Kind::Item(_), Kind::Item(_), V::Item(i)) => match self.item(*i)? {
                Some(i) => V::Item(i.into()),
                None => return Ok(None),
            },
            (Kind::State, Kind::State, V::I(i)) => V::I(self.block_state(i)),
            (Kind::SectionBlock, Kind::SectionBlock, V::I(i)) => V::I(self.block_state(i >> 12) << 12 | i & 0xfff),
            (Kind::Text(x), Kind::Text(y), V::B(b)) => V::B(self.text(*x, *y, b)?),
            (Kind::Meta, Kind::Meta, V::L(l)) => self.metadata(l)?,
            (Kind::Equipment, Kind::Equipment, V::L(l)) => {
                let (x, y) = (a.layout.named["slot"], b.layout.named["slot"]);
                let mut out = Vec::new();
                for e in l {
                    let V::L(mut e) = e else { return wrong() };
                    let Some(slot) = self.convert(x, y, e[0].clone())? else { continue };
                    let item = match e.pop() {
                        Some(V::Item(i)) => self.item(*i)?.map_or(V::N, |i| V::Item(i.into())),
                        _ => V::N,
                    };
                    out.push(V::L(vec![slot, item]));
                }
                if out.is_empty() {
                    return Ok(None);
                }
                V::L(out)
            }
            (Kind::F32, Kind::F64, v) => V::f64(v.as_f32() as f64),
            (Kind::F64, Kind::F32, v) => V::f32(v.as_f64() as f32),
            (Kind::Str | Kind::Id, Kind::Str | Kind::Id, v @ V::S(_)) => v,
            (Kind::Str, Kind::Text(_), V::S(s)) => V::text(&s),
            (Kind::Bitset(x), Kind::Bitset(y), V::B(d)) if x != y => V::B(crate::value::other_bitset(&d, *y)?),
            (Kind::Reg(r), Kind::Id, V::I(i)) => match self.from.names.list(&format!("registry/{}", self.regs.name(*r))).get(i as usize) {
                Some(n) => V::S(format!("minecraft:{n}")),
                None => return Ok(None),
            },
            (Kind::Id, Kind::Reg(r), V::S(n)) => match self.number(self.regs.name(*r), n.strip_prefix("minecraft:").unwrap_or(&n)) {
                Some(i) => V::I(i as i64),
                None => return Ok(None),
            },
            // lists and colors got "show it in the description" next to them, or lost it
            (x, Kind::Struct(y), v) if !matches!(x, Kind::Struct(_)) && y[0].name == "value" => {
                let Some(first) = self.convert(ta, y[0].ty, v)? else { return Ok(None) };
                let mut l = vec![first];
                for f in &y[1..] {
                    l.push(b.format().default(f.ty, f.default.as_deref())?);
                }
                V::L(l)
            }
            (Kind::Struct(x), y, V::L(l)) if !matches!(y, Kind::Struct(_) | Kind::Unit) && x[0].name == "value" => {
                return self.convert(x[0].ty, tb, l.into_iter().next().ok_or("nothing inside")?);
            }
            (Kind::Unit, Kind::Unit, v) => v,
            (_, Kind::Unit, _) => {
                self.changed = true;
                V::N
            }
            (Kind::Unit, _, _) => b.format().default(tb, None)?,
            (x, y, v @ V::I(_)) if (whole(x) || matches!(x, Kind::Enum(_))) && (whole(y) || matches!(y, Kind::Enum(_))) => v,
            (x, y, v @ (V::N | V::B(_))) if std::mem::discriminant(x) == std::mem::discriminant(y) => v,
            _ => return wrong(),
        }))
    }

    fn either(&mut self, ta: T, tb: T, v: V) -> Res<Option<V>> {
        let (Kind::Either(x, s), Kind::Either(y, t), V::C(i, v)) = (self.from.layout.kind(ta), self.to.layout.kind(tb), v) else {
            return Err("only half a choice".into());
        };
        let (from, to) = if i == 0 { (*x, *y) } else { (*s, *t) };
        Ok(self.convert(from, to, *v)?.map(|v| V::C(i, v.into())))
    }
    pub fn item(&mut self, i: Item) -> Res<Option<Item>> {
        let (changed, inside) = (std::mem::replace(&mut self.changed, i.changed), std::mem::replace(&mut self.in_item, true));
        let out = self.item_inside(i);
        self.in_item = inside;
        self.changed |= changed;
        out
    }
    fn item_inside(&mut self, i: Item) -> Res<Option<Item>> {
        let before = self.way.item.map(|_| i.clone());
        let Item { item, count, added, removed, origin, .. } = i;
        let r = self.regs.get("item").ok_or("no items")?;
        let Some((id, replaced)) = self.map(r).and_then(|m| m.get(item as i64)) else {
            self.changed = true;
            return Ok(None);
        };
        self.changed |= replaced;
        let (ta, tb) = (self.from.layout.named["component"], self.to.layout.named["component"]);
        let mut out = Item { item: id, count, added: Vec::with_capacity(added.len()), removed: Vec::new(), origin, changed: false };
        for (c, v) in added {
            match self.convert(ta, tb, V::C(c, v.into()))? {
                Some(V::C(c, v)) => {
                    out.added.retain(|o| o.0 != c);
                    out.added.push((c, *v));
                }
                _ => self.changed = true,
            }
        }
        for c in removed {
            out.removed.extend(self.by_name("data_component_type", c as i64).map(|c| c as i32));
        }
        if let (Some(hook), Some(before)) = (self.way.item, before) {
            hook(self, &before, &mut out)?;
        }
        if replaced && self.to_older && self.to_client {
            // it looks different, but its name says what it is
            let name = self.name("item", item);
            let mut add = |n: &str, v: V| {
                if let Some(c) = self.to.names.number("registry/data_component_type", n).filter(|c| out.component(*c).is_none()) {
                    out.added.push((c, v));
                }
            };
            add("item_name", V::text(&crate::text::pretty(name)));
            let size = self.from.stack_size(name);
            if size != self.to.stack_size(self.to.names.list("registry/item")[id as usize]) {
                add("max_stack_size", V::I(size));
            }
        }
        out.changed = self.changed;
        Ok(Some(out))
    }

    fn metadata(&mut self, l: Vec<V>) -> Res<V> {
        let Some(a) = self.entity else { return Ok(V::L(Vec::new())) };
        let Some(b) = self.by_name("entity_type", a as i64).map(|b| b as i32) else { return Ok(V::L(Vec::new())) };
        let places = self.way.metadata.borrow().get(&(a, b)).cloned();
        let places = places.unwrap_or_else(|| {
            let to = &self.to.metadata[b as usize];
            let old = if self.to_older { self.to } else { self.from };
            let place = |(name, _): &(String, i32)| {
                let renamed = old.replace.iter().filter(|r| r.registry == "metadata").find_map(|r| {
                    let (x, y) = if self.to_older { (&r.from, &r.to) } else { (&r.to, &r.from) };
                    x.eq_ignore_ascii_case(name).then(|| y.to_lowercase())
                });
                let name = renamed.as_ref().unwrap_or(name);
                to.iter().position(|t| t.0 == *name).map_or(-1, |i| i as i32)
            };
            let p: Rc<Vec<i32>> = Rc::new(self.from.metadata[a as usize].iter().map(place).collect());
            self.way.metadata.borrow_mut().insert((a, b), p.clone());
            p
        });
        let cases = |v: &'a Version| match v.layout.kind(v.layout.named["entity_value"]) {
            Kind::Switch(_, c) => c,
            _ => unreachable!("entity_value is a switch"),
        };
        let (ca, cb) = (cases(self.from), cases(self.to));
        let mut out = Vec::new();
        for e in l {
            let V::L(mut e) = e else { continue };
            let (Some(V::C(kind, v)), index) = (e.pop(), e[0].int()) else { continue };
            let hook = self.from.metadata[a as usize].get(index as usize).and_then(|f| self.way.fields.get(&f.0));
            if let Some(hook) = hook {
                for (name, v) in hook(self, *v)? {
                    out.extend(field_of(self.to, b, name, v));
                }
                continue;
            }
            let Some(place) = places.get(index as usize).filter(|p| **p >= 0) else { continue };
            let wanted = self.to.metadata[b as usize][*place as usize].1;
            let (Some(Some(x)), Some(Some(y))) = (ca.get(kind as usize), cb.get(wanted as usize)) else { continue };
            if let Some(v) = self.convert(*x, *y, *v)? {
                out.push(V::L(vec![V::I(*place as i64), V::C(wanted, v.into())]));
            }
        }
        Ok(V::L(out))
    }

    /// A field of the metadata of the entity that the packet is about, in the next version.
    pub fn metadata_field(&mut self, name: &str, v: V) -> Option<V> {
        let kind = self.by_name("entity_type", self.entity? as i64)?;
        field_of(self.to, kind as i32, name, v)
    }
    pub fn slot_name(&self, v: &V) -> &'a str {
        match self.from.layout.kind(self.from.layout.named["slot"]) {
            Kind::Enum(n) => n.get(v.int() as usize).map_or("", |s| s),
            _ => "",
        }
    }

    pub fn text(&mut self, a: TextForm, b: TextForm, data: Vec<u8>) -> Res<Vec<u8>> {
        // plain text is by far the most common
        let has = |s: &[u8]| data.windows(s.len()).any(|w| w == s);
        if data.first() != Some(&10) && data.first() != Some(&9) || !(has(b"translate") || has(b"_event") || has(b"Event") || has(b"object")) {
            return Ok(data);
        }
        let mut text = Nbt::parse(&data)?;
        crate::text::convert(self, a, b, &mut text);
        Ok(text.bytes())
    }
}
fn field_of(version: &Version, entity: i32, name: &str, v: V) -> Option<V> {
    let i = version.metadata.get(entity as usize)?.iter().position(|f| f.0.eq_ignore_ascii_case(name))?;
    Some(V::L(vec![V::I(i as i64), V::C(version.metadata[entity as usize][i].1, v.into())]))
}
fn whole(k: &Kind) -> bool {
    use Kind::*;
    matches!(k, Above | Bool | U8 | I8 | U16 | I16 | I32 | I64 | VarInt | VarLong)
}
