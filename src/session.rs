//! One connection: which state it is in, what the server said about registries and entities, and the way of each packet through the
//! steps.
use crate::chunk::{self, Form, Table};
use crate::items::{self, Marks};
use crate::step::{Ctx, Dynamic, Map, Out};
use crate::steps::State;
use crate::value::{Item, Origin, Reader, Res, V, put_string, put_varint};
use crate::world::{Route, SERVER, VERSIONS, World};
use std::collections::HashMap;
use std::rc::Rc;

/// Where packets go.
pub trait Sink {
    /// The current packet as it is, with this number.
    fn pass(&mut self, id: i32);
    fn to_client(&mut self, id: i32, data: &[u8]);
    fn to_server(&mut self, id: i32, data: &[u8]);
    fn close(&mut self);
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Phase {
    Handshake,
    Status,
    Login,
    Configuration,
    Play,
}
impl Phase {
    fn key(self, to_client: bool) -> &'static str {
        match (self, to_client) {
            (Phase::Handshake, _) => "handshake_c2s",
            (Phase::Status, false) => "status_c2s",
            (Phase::Status, true) => "status_s2c",
            (Phase::Login, false) => "login_c2s",
            (Phase::Login, true) => "login_s2c",
            (Phase::Configuration, false) => "configuration_c2s",
            (Phase::Configuration, true) => "configuration_s2c",
            (Phase::Play, false) => "play_c2s",
            (Phase::Play, true) => "play_s2c",
        }
    }
}
/// These always need work, whatever the descriptions say.
const SPECIAL: &[&str] = &[
    "select_known_packs", "registry_data", "update_tags", "finish_configuration", "level_chunk_with_light", "chunks_biomes", "add_entity",
    "remove_entities", "set_entity_data", "level_event", "login", "login_acknowledged", "configuration_acknowledged", "start_configuration",
];
/// The server compares items with what it has, so only these packets need marks.
const MARKED: &[&str] = &["container_set_content", "container_set_slot", "set_cursor_item", "set_player_inventory"];

pub struct Session {
    world: Rc<World>,
    client: usize,
    /// The versions from the server to the client.
    path: Vec<usize>,
    phase: Phase,
    states: Vec<State>,
    /// The types of the entities the client was told about, as the server calls them.
    entities: HashMap<i32, i32>,
    registries: HashMap<String, Vec<String>>,
    dynamic: Dynamic,
    biomes: Vec<u32>,
    biome_count: usize,
    packs: Vec<u8>,
    /// The lowest height of the world, and that of all kinds of worlds that aren't usual.
    bottom: i64,
    bottoms: HashMap<String, i64>,
    marks: Marks,
    /// For the log: what went wrong, but isn't bad enough to hang up.
    pub problems: Vec<String>,
}

impl Session {
    pub fn new(world: Rc<World>, client: usize) -> Self {
        let path: Vec<usize> = if client >= SERVER { (SERVER..=client).collect() } else { (client..=SERVER).rev().collect() };
        Self {
            client,
            states: path.iter().map(|_| State::default()).collect(),
            path,
            phase: Phase::Handshake,
            entities: HashMap::new(),
            registries: HashMap::new(),
            dynamic: Dynamic::default(),
            biomes: Vec::new(),
            biome_count: 0,
            packs: Vec::new(),
            bottom: -64,
            bottoms: HashMap::new(),
            marks: Marks::default(),
            problems: Vec::new(),
            world,
        }
    }

    pub fn from_client(&mut self, id: i32, data: &[u8], out: &mut dyn Sink) -> Res<()> {
        let key = self.phase.key(false);
        let world = self.world.clone();
        let Some(name) = world.versions[self.client].names.list(&format!("packets/{key}")).get(id as usize).copied() else {
            return Err(format!("the client sent an unknown packet {key} {id}"));
        };
        match (self.phase, name) {
            (Phase::Handshake, _) => {
                let mut r = Reader::new(data);
                let _ = (r.varint()?, r.string()?, r.take(2)?);
                self.phase = if r.varint()? == 1 { Phase::Status } else { Phase::Login };
                out.pass(id);
                return Ok(());
            }
            (Phase::Status, _) => {
                out.pass(id);
                return Ok(());
            }
            (Phase::Login, "login_acknowledged") | (Phase::Play, "configuration_acknowledged") => {
                self.phase = Phase::Configuration;
                self.registries.clear();
                self.dynamic = Dynamic::default();
                self.entities.clear();
            }
            (Phase::Configuration, "finish_configuration") => self.phase = Phase::Play,
            (Phase::Configuration, "select_known_packs") => {
                // it knows its own version, so it has everything that the names we send stand for
                if Reader::new(data).varint()? < 1 {
                    return Err("the client doesn't know the content of its own version".into());
                }
                out.to_server(self.server_number("configuration_c2s", name)?, &self.packs);
                return Ok(());
            }
            _ => {}
        }
        match self.route(key, name, id, false) {
            Route::Same(id) => out.pass(id),
            Route::Drop => {}
            Route::Work => {
                let v = self.read(self.client, key, name, data, false)?;
                let v = if key == "play_c2s" { self.resolve(v)? } else { v };
                for (name, mut v) in self.travel(key, vec![(name, v)], false, None)? {
                    items::each(&mut v, &mut |i| {
                        if let Some(o) = i.origin.take() {
                            if let V::Item(o) = &o.0 {
                                *i = Item { count: i.count, ..(**o).clone() };
                            }
                        }
                    });
                    let (id, data) = self.write(SERVER, key, name, &v)?;
                    out.to_server(id, &data);
                }
            }
        }
        Ok(())
    }

    pub fn from_server(&mut self, id: i32, data: &[u8], out: &mut dyn Sink) -> Res<()> {
        let key = self.phase.key(true);
        let world = self.world.clone();
        let Some(name) = world.versions[SERVER].names.list(&format!("packets/{key}")).get(id as usize).copied() else {
            return Err(format!("the server sent an unknown packet {key} {id}"));
        };
        if self.phase == Phase::Status {
            out.pass(id);
            return Ok(());
        }
        match self.route(key, name, id, true) {
            Route::Same(id) => out.pass(id),
            Route::Drop => {}
            Route::Work => {
                // one packet that can't be shown is better than no game
                if let Err(e) = self.down(key, name, id, data, out) {
                    self.problems.push(format!("{key} {name}: {e}"));
                }
            }
        }
        Ok(())
    }
    fn down(&mut self, key: &'static str, name: &'static str, id: i32, data: &[u8], out: &mut dyn Sink) -> Res<()> {
        let (mut entity, mut about) = (None, 0);
        match name {
            "select_known_packs" => {
                self.packs = data.to_vec();
                let releases = VERSIONS[self.client].releases;
                let mut b = Vec::new();
                put_varint(&mut b, releases.len() as i32);
                for r in releases {
                    ["minecraft", "core", r].iter().for_each(|s| put_string(&mut b, s));
                }
                out.to_client(self.client_number(key, name)?, &b);
                return Ok(());
            }
            "registry_data" => return self.registry(data, out),
            "update_tags" => return self.tags(key, data, out),
            "finish_configuration" => {
                self.finish_registries(out)?;
                out.pass(self.client_number(key, name)?);
                return Ok(());
            }
            "level_chunk_with_light" => return self.chunk(key, name, data, out),
            "chunks_biomes" => {
                let mut r = Reader::new(data);
                let (from, to) = self.forms();
                let table = Table { to: &self.biomes, size: self.biome_count };
                let n = r.count(8)?;
                let mut b = Vec::with_capacity(data.len());
                put_varint(&mut b, n as i32);
                for _ in 0..n {
                    b.extend(r.take(8)?);
                    let size = r.count(1)?;
                    let part = chunk::biomes(r.take(size)?, from, to, table)?;
                    put_varint(&mut b, part.len() as i32);
                    b.extend(part);
                }
                out.to_client(self.client_number(key, name)?, &b);
                return Ok(());
            }
            "start_configuration" => {
                out.pass(self.client_number(key, name)?);
                return Ok(());
            }
            "set_entity_data" | "set_equipment" => {
                about = Reader::new(data).varint()?;
                entity = self.entities.get(&about).copied();
                if entity.is_none() {
                    return Ok(());
                }
            }
            _ => {}
        }
        let marked = MARKED.contains(&name);
        let mut v = self.read(SERVER, key, name, data, marked)?;
        let server = &self.world.versions[SERVER];
        let entity_type = |s: &str| server.names.number("registry/entity_type", s);
        match name {
            "add_entity" => {
                if let V::L(l) = &mut v {
                    let kind = l[2].int() as i32;
                    about = l[0].int() as i32;
                    self.entities.insert(about, kind);
                    entity = Some(kind);
                    if entity_type("falling_block") == Some(kind) {
                        if let Some(d) = l.last_mut() {
                            *d = V::I(self.state(d.int()));
                        }
                    }
                }
            }
            "remove_entities" => {
                for id in v.list().first().map_or(&[][..], V::list) {
                    self.entities.remove(&(id.int() as i32));
                    for s in &mut self.states {
                        s.horses.remove(&(id.int() as i32));
                        s.angry.remove(&(id.int() as i32));
                    }
                }
            }
            "login" => {
                let player = v.list()[0].int() as i32;
                self.entities.clear();
                self.entities.extend(entity_type("player").map(|t| (player, t)));
                self.states.iter_mut().for_each(|s| s.player = player);
            }
            "level_event" => {
                if let V::L(l) = &mut v {
                    // breaking a block, and brushing one
                    if matches!(l[0].int(), 2001 | 3008) {
                        l[2] = V::I(self.state(l[2].int()));
                    }
                }
            }
            _ => {}
        }
        if matches!(name, "login" | "respawn") {
            self.states.iter_mut().for_each(|s| s.loaded = false);
            let server = &self.world.versions[SERVER];
            let (t, spawn) = (server.layout.named["spawn_info"], v.list().iter().find(|v| matches!(v, V::L(l) if l.len() > 5 && matches!(l[0], V::I(_)))));
            debug_assert!(matches!(server.layout.kind(t), crate::layout::Kind::Struct(f) if f[0].name == "dimension"));
            let number = spawn.map_or(0, |s| s.list()[0].int()) as usize;
            let list = self.registries.get("dimension_type");
            let kind = match list {
                Some(l) => l.get(number).map(|s| s.as_str()),
                None => server.names.list("synced/dimension_type").get(number).copied(),
            };
            let kind = kind.unwrap_or("overworld");
            let usual = if matches!(kind, "the_nether" | "the_end") { 0 } else { -64 };
            self.bottom = self.bottoms.get(kind).copied().unwrap_or(usual);
        }
        let custom_data = self.world.versions[self.client].names.number("registry/data_component_type", "custom_data");
        for (name, mut v) in self.travel(key, vec![(name, v)], true, entity.map(|e| (e, about)))? {
            if marked {
                let id = custom_data.ok_or("no custom data")?;
                items::each(&mut v, &mut |i| self.marks.mark(i, id));
            }
            let (id, data) = self.write(self.client, key, name, &v)?;
            out.to_client(id, &data);
        }
        let _ = id;
        Ok(())
    }

    /// Through all steps, as values.
    fn travel(&mut self, key: &str, mut packets: Vec<(&'static str, V)>, to_client: bool, entity: Option<(i32, i32)>) -> Res<Vec<(&'static str, V)>> {
        let world = self.world.clone();
        let last = self.path.len() - 1;
        let (mut entity, about) = (entity.map(|e| e.0), entity.map_or(0, |e| e.1));
        for n in 0..last {
            let (i, j) = if to_client { (n, n + 1) } else { (last - n, last - n - 1) };
            let (mut ctx, way) = context(&world, &self.path, &self.dynamic, &mut self.states, i, j);
            (ctx.entity, ctx.id) = (entity, about);
            let mut next = Vec::with_capacity(packets.len());
            for (name, v) in packets {
                let number = |v: usize, name: &str| {
                    let version = &world.versions[v];
                    let id = version.names.number(&format!("packets/{key}"), name)?;
                    version.layout.packets.get(key)?.get(id as usize).copied().flatten()
                };
                let Some(ta) = number(self.path[i], name) else { return Err(format!("{name} has no description")) };
                let v = match way.packets.get(format!("{key}.{name}").as_str()) {
                    None => v,
                    Some(hook) => match hook(&mut ctx, v, ta)? {
                        Out::Go(v) => v,
                        Out::These(l) => {
                            next.extend(l);
                            continue;
                        }
                    },
                };
                let renamed = other_packet(&world, self.path[i], self.path[j], key, name);
                if let Some((name, tb)) = renamed.and_then(|r| Some((r, number(self.path[j], r)?))) {
                    next.extend(ctx.convert(ta, tb, v)?.map(|v| (name, v)));
                }
            }
            if to_client {
                entity = entity.and_then(|e| ctx.by_name("entity_type", e as i64)).map(|e| e as i32);
            }
            packets = next;
        }
        Ok(packets)
    }

    /// Finds the originals of the items in a packet from the client. They are put back when it arrived at the server's version.
    fn resolve(&mut self, mut v: V) -> Res<V> {
        let custom_data = self.world.versions[self.client].names.number("registry/data_component_type", "custom_data").unwrap_or(0);
        let mut found = Vec::new();
        items::each(&mut v, &mut |i| {
            i.origin = None;
            if let Some(k) = self.marks.unmark(i, custom_data) {
                // the parts of it were resolved before
                found.push((k, i.clone()));
                i.origin = Some(Rc::new(Origin(V::I(found.len() as i64 - 1))));
            }
        });
        if found.is_empty() {
            return Ok(v);
        }
        let mut done: Vec<Rc<Origin>> = Vec::new();
        for (known, now) in found {
            let original = match &known.origin.0 {
                V::Item(o) if now.same_components(&known.sent) => Item { count: now.count, ..(**o).clone() },
                V::Item(o) => {
                    let mut sides = [known.sent.clone(), now];
                    for s in &mut sides {
                        let mut v = V::Item(Box::new(std::mem::replace(s, Item { item: 0, count: 1, added: vec![], removed: vec![], origin: None, changed: false })));
                        // what is inside may be marked, too
                        items::each(&mut v, &mut |i| {
                            i.origin = match i.origin.take().map(|o| o.0.int()) {
                                Some(n) if (n as usize) < done.len() => Some(done[n as usize].clone()),
                                _ => {
                                    let known = self.marks.unmark(i, custom_data);
                                    known.map(|k| k.origin.clone())
                                }
                            };
                        });
                        let mut v = self.item_to_server(v)?;
                        items::each(&mut v, &mut |i| {
                            if let Some(V::Item(o)) = i.origin.take().map(|o| o.0.clone()) {
                                *i = Item { count: i.count, ..*o };
                            }
                        });
                        if let V::Item(i) = v {
                            *s = *i;
                        }
                    }
                    items::merge(o, &sides[0], &sides[1])
                }
                _ => continue,
            };
            done.push(Rc::new(Origin(V::Item(original.into()))));
        }
        items::each(&mut v, &mut |i| {
            if let Some(n) = i.origin.take().map(|o| o.0.int()) {
                i.origin = done.get(n as usize).cloned();
            }
        });
        Ok(v)
    }
    fn item_to_server(&mut self, v: V) -> Res<V> {
        let world = self.world.clone();
        let mut v = v;
        for j in (0..self.path.len() - 1).rev() {
            let (mut ctx, _) = context(&world, &self.path, &self.dynamic, &mut self.states, j + 1, j);
            let V::Item(i) = v else { break };
            v = ctx.item(*i)?.map_or(V::N, |i| V::Item(i.into()));
        }
        Ok(v)
    }

    fn forms(&self) -> (Form, Form) {
        let form = |v: usize| Form::of(self.world.versions[v].names.protocol);
        (form(SERVER), form(self.client))
    }
    /// A block state for the client. The steps would do the same, but don't know that this number is one.
    fn state(&self, v: i64) -> i64 {
        let all = &self.world.states[self.client];
        if all.is_empty() { v } else { all.get(v as usize).copied().unwrap_or(0) as i64 }
    }
    fn server_number(&self, key: &str, name: &str) -> Res<i32> {
        self.world.versions[SERVER].names.number(&format!("packets/{key}"), name).ok_or(format!("the server has no {name}"))
    }
    fn client_number(&self, key: &str, name: &str) -> Res<i32> {
        self.world.versions[self.client].names.number(&format!("packets/{key}"), name).ok_or(format!("the client has no {name}"))
    }
    fn read(&self, version: usize, key: &str, name: &str, data: &[u8], origins: bool) -> Res<V> {
        let v = &self.world.versions[version];
        let id = v.names.number(&format!("packets/{key}"), name).ok_or("unknown")?;
        let t = v.layout.packets[key][id as usize].ok_or(format!("{name} has no description"))?;
        let mut r = Reader::new(data);
        let value = v.format().read(t, &mut r, origins).map_err(|e| format!("{key} {name}: {e}"))?;
        match r.left() {
            0 => Ok(value),
            n => Err(format!("{key} {name}: {n} bytes too many")),
        }
    }
    fn write(&self, version: usize, key: &str, name: &str, v: &V) -> Res<(i32, Vec<u8>)> {
        let to = &self.world.versions[version];
        let id = to.names.number(&format!("packets/{key}"), name).ok_or("unknown")?;
        let t = to.layout.packets[key][id as usize].ok_or(format!("{name} has no description"))?;
        let mut out = Vec::new();
        to.format().write(t, v, &mut out)?;
        Ok((id, out))
    }

    /// Whether a packet can go on without being read.
    fn route(&self, key: &'static str, name: &'static str, id: i32, to_client: bool) -> Route {
        if let Some(r) = self.world.routes.borrow().get(&(self.client, key, id)) {
            return *r;
        }
        let r = self.find_route(key, name, id, to_client);
        self.world.routes.borrow_mut().insert((self.client, key, id), r);
        r
    }
    fn find_route(&self, key: &str, name: &'static str, id: i32, to_client: bool) -> Route {
        if SPECIAL.contains(&name) && to_client {
            return Route::Work;
        }
        let mut at = (name, id);
        let mut path = self.path.clone();
        if !to_client {
            path.reverse();
        }
        for w in path.windows(2) {
            let (a, b) = (&self.world.versions[w[0]], &self.world.versions[w[1]]);
            let way = self.world.way(w[0], w[1]);
            if way.packets.contains_key(format!("{key}.{}", at.0).as_str()) {
                return Route::Work;
            }
            let Some(next) = other_packet(&self.world, w[0], w[1], key, at.0) else { return Route::Drop };
            let number = b.names.number(&format!("packets/{key}"), next).unwrap_or(0);
            let types = (a.layout.packets[key][at.1 as usize], b.layout.packets[key][number as usize]);
            let (Some(ta), Some(tb)) = types else { return Route::Drop };
            if !way.same(a, b, ta, tb) {
                return Route::Work;
            }
            at = (next, number);
        }
        Route::Same(at.1)
    }

    /// The server tells the names of one registry. The client has the content already, and gets those names it knows.
    fn registry(&mut self, data: &[u8], out: &mut dyn Sink) -> Res<()> {
        let mut r = Reader::new(data);
        let short = |s: &str| s.strip_prefix("minecraft:").unwrap_or(s).to_string();
        let registry = short(r.string()?);
        let mut own = HashMap::new();
        let mut names = Vec::new();
        for _ in 0..r.count(1)? {
            let name = short(r.string()?);
            if r.u8()? != 0 {
                let start = r.at;
                crate::nbt::skip(&mut r)?;
                own.insert(name.clone(), data[start..r.at].to_vec());
            }
            names.push(name);
        }
        if registry == "dimension_type" {
            let bottom = |d: &Vec<u8>| crate::nbt::Nbt::parse(d).ok()?.get("min_y")?.int();
            self.bottoms = own.iter().filter_map(|(k, v)| Some((k.clone(), bottom(v)?))).collect();
        }
        self.registries.insert(registry.clone(), names);
        let lists = self.lists(&registry);
        if let Some(Some(l)) = lists.last() {
            self.send_registry(&registry, l, &own, out)?;
        }
        Ok(())
    }
    fn send_registry(&self, registry: &str, names: &[String], own: &HashMap<String, Vec<u8>>, out: &mut dyn Sink) -> Res<()> {
        let mut b = Vec::new();
        let full = |n: &str| if n.contains(':') { n.to_string() } else { format!("minecraft:{n}") };
        put_string(&mut b, &full(registry));
        put_varint(&mut b, names.len() as i32);
        for n in names {
            put_string(&mut b, &full(n));
            match own.get(n) {
                Some(d) => {
                    b.push(1);
                    b.extend(d);
                }
                None => b.push(0),
            }
        }
        out.to_client(self.client_number("configuration_s2c", "registry_data")?, &b);
        Ok(())
    }
    /// The names of a registry in each version on the way, for those that the server tells.
    fn lists(&self, registry: &str) -> Vec<Option<Vec<String>>> {
        let key = format!("synced/{registry}");
        let mut lists: Vec<Option<Vec<String>>> = Vec::new();
        for (n, v) in self.path.iter().enumerate() {
            let known = self.world.versions[*v].names.lists.get(key.as_str());
            let before = if n == 0 { self.registries.get(registry).cloned() } else { lists[n - 1].clone() };
            let vanilla = |v: usize, name: &str| self.world.versions[self.path[v]].names.list(&key).contains(&name);
            lists.push(match (known, before) {
                (None, _) => None,
                (Some(_), Some(b)) if n == 0 => Some(b),
                (Some(k), None) => Some(k.iter().map(|s| s.to_string()).collect()),
                (Some(k), Some(mut b)) => {
                    // what a data pack added stays; what only the other version has goes
                    b.retain(|name| k.contains(&name.as_str()) || !vanilla(n - 1, name));
                    let more: Vec<_> = k.iter().filter(|s| !b.iter().any(|x| x == *s)).map(|s| s.to_string()).collect();
                    b.extend(more);
                    Some(b)
                }
            });
        }
        lists
    }
    /// All registries were told, so the numbers are fixed now. The client also gets those that only its version has.
    fn finish_registries(&mut self, out: &mut dyn Sink) -> Res<()> {
        if !self.dynamic.lists.is_empty() {
            return Ok(());
        }
        let world = self.world.clone();
        let mut all: Vec<&str> = Vec::new();
        for v in &self.path {
            for r in world.versions[*v].names.list("synced") {
                if !all.contains(r) {
                    all.push(r);
                }
            }
        }
        let mut lists: Vec<HashMap<String, Vec<String>>> = self.path.iter().map(|_| HashMap::new()).collect();
        for r in all {
            let per = self.lists(r);
            if let (false, Some(Some(l))) = (self.registries.contains_key(r), per.last()) {
                self.send_registry(r, l, &HashMap::new(), out)?;
            }
            for (to, l) in lists.iter_mut().zip(per) {
                to.extend(l.map(|l| (r.to_string(), l)));
            }
        }
        let mut maps = Vec::new();
        for n in 0..self.path.len() - 1 {
            let (a, b) = (self.path[n], self.path[n + 1]);
            let mut step = HashMap::new();
            for r in 0..world.regs.len() {
                let name = world.regs.name(r);
                let list = |n: usize| match lists[n].get(name) {
                    Some(l) => Some((true, l.iter().map(|s| s.as_str()).collect::<Vec<_>>())),
                    None => world.versions[self.path[n]].names.lists.get(format!("registry/{name}").as_str()).map(|l| (false, l.to_vec())),
                };
                if let (Some((x, a_list)), Some((y, b_list))) = (list(n), list(n + 1)) {
                    if x || y {
                        let older = a < b;
                        let replace = &world.versions[a.max(b)].replace;
                        let down = Map::new(name, &a_list, &b_list, replace, older);
                        let up = Map::new(name, &b_list, &a_list, replace, !older);
                        step.insert(r, [Rc::new(down), Rc::new(up)]);
                    }
                }
            }
            maps.push(step);
        }
        let biome = world.regs.get("worldgen/biome");
        let count = |n: usize| lists[n].get("worldgen/biome").map_or(0, Vec::len);
        self.biome_count = count(self.path.len() - 1);
        self.biomes = (0..count(0) as u32).collect();
        for step in &maps {
            if let Some(m) = biome.and_then(|b| step.get(&b)) {
                self.biomes.iter_mut().for_each(|x| *x = m[0].get(*x as i64).map_or(0, |t| t.0 as u32));
            }
        }
        self.dynamic = Dynamic { lists, maps };
        Ok(())
    }

    fn tags(&mut self, key: &str, data: &[u8], out: &mut dyn Sink) -> Res<()> {
        if key == "configuration_s2c" {
            self.finish_registries(out)?;
        }
        type Tags = Vec<(String, Vec<(String, Vec<i32>)>)>;
        let mut r = Reader::new(data);
        let mut tags: Tags = Vec::new();
        for _ in 0..r.count(2)? {
            let registry = r.string()?.trim_start_matches("minecraft:").to_string();
            let mut l = Vec::new();
            for _ in 0..r.count(2)? {
                let name = r.string()?.to_string();
                let n = r.count(1)?;
                l.push((name, (0..n).map(|_| r.varint()).collect::<Res<_>>()?));
            }
            tags.push((registry, l));
        }
        let world = self.world.clone();
        for n in 0..self.path.len() - 1 {
            let (a, b) = (self.path[n], self.path[n + 1]);
            tags.retain_mut(|(registry, l)| {
                let names = &world.versions[b].names;
                let there = names.lists.contains_key(format!("registry/{registry}").as_str()) || self.dynamic.lists[n + 1].contains_key(registry.as_str());
                let Some(reg) = world.regs.get(registry) else {
                    // no packet uses it, but its numbers may still differ
                    return there && self.remap_unused(&world, n, registry, l);
                };
                let fixed = || world.way(a, b).map(reg);
                if let Some(m) = self.dynamic.maps[n].get(&reg).map(|m| &*m[0]).or_else(fixed) {
                    for (_, entries) in l.iter_mut() {
                        *entries = entries.iter().filter_map(|e| m.get(*e as i64)).filter(|m| !m.1).map(|m| m.0).collect();
                    }
                }
                there
            });
            if a < b {
                let names = &world.versions[b].names;
                // flowing water and lava were fluids of their own
                if let Some((_, l)) = tags.iter_mut().find(|t| t.0 == "fluid") {
                    let list = names.list("registry/fluid");
                    for (_, entries) in l {
                        for i in 0..entries.len() {
                            let name = format!("flowing_{}", list[entries[i] as usize]);
                            let flowing = list.iter().position(|n| *n == name).map(|p| p as i32);
                            entries.extend(flowing.filter(|f| !entries.contains(f)).into_iter().collect::<Vec<_>>());
                        }
                    }
                }
                // tags that only the older version uses
                for (k, entries) in names.lists.iter().filter_map(|(k, l)| Some((k.strip_prefix("tag/")?, l))) {
                    let (registry, tag) = k.split_once(':').unwrap_or((k, ""));
                    let number = |e: &str| match self.dynamic.lists[n + 1].get(registry) {
                        Some(l) => l.iter().position(|x| x == e).map(|i| i as i32),
                        None => names.list(&format!("registry/{registry}")).iter().position(|x| *x == e).map(|i| i as i32),
                    };
                    let list = entries.iter().filter_map(|e| number(e)).collect();
                    let tag = (format!("minecraft:{tag}"), list);
                    match tags.iter_mut().find(|t| t.0 == registry) {
                        Some(t) if t.1.iter().any(|x| x.0 == tag.0) => {}
                        Some(t) => t.1.push(tag),
                        None => tags.push((registry.to_string(), vec![tag])),
                    }
                }
            }
        }
        if let Some((_, l)) = tags.iter().find(|t| t.0 == "item") {
            let l = Rc::new(l.iter().cloned().collect::<HashMap<_, _>>());
            self.states.iter_mut().for_each(|s| s.item_tags = l.clone());
        }
        let mut b = Vec::with_capacity(data.len());
        put_varint(&mut b, tags.len() as i32);
        for (registry, l) in tags {
            put_string(&mut b, &format!("minecraft:{registry}"));
            put_varint(&mut b, l.len() as i32);
            for (name, entries) in l {
                put_string(&mut b, &name);
                put_varint(&mut b, entries.len() as i32);
                entries.iter().for_each(|e| put_varint(&mut b, *e));
            }
        }
        out.to_client(self.client_number(key, "update_tags")?, &b);
        Ok(())
    }
    fn remap_unused(&self, world: &World, n: usize, registry: &str, l: &mut Vec<(String, Vec<i32>)>) -> bool {
        let list = |n: usize| -> Vec<&str> {
            match self.dynamic.lists[n].get(registry) {
                Some(l) => l.iter().map(|s| s.as_str()).collect(),
                None => world.versions[self.path[n]].names.list(&format!("registry/{registry}")).to_vec(),
            }
        };
        let (a, b) = (list(n), list(n + 1));
        if a != b {
            let older = self.path[n] < self.path[n + 1];
            let m = Map::new(registry, &a, &b, &world.versions[self.path[n].max(self.path[n + 1])].replace, older);
            for (_, entries) in l {
                *entries = entries.iter().filter_map(|e| m.get(*e as i64)).filter(|m| !m.1).map(|m| m.0).collect();
            }
        }
        true
    }

    fn chunk(&mut self, key: &'static str, name: &'static str, data: &[u8], out: &mut dyn Sink) -> Res<()> {
        let world = self.world.clone();
        let mut r = Reader::new(data);
        let mut b = Vec::with_capacity(data.len() + 1024);
        b.extend(r.take(8)?);
        let (from, to) = self.forms();
        let blocks = Table { to: &world.states[self.client], size: world.versions[self.client].names.states };
        let biomes = Table { to: &self.biomes, size: self.biome_count };
        let mut beds = Vec::new();
        let bed_type = world.versions[self.client].names.number("registry/block_entity_type", "bed");
        let find = bed_type.map_or(0..0, |_| world.beds.clone());
        chunk::convert(&mut r, &mut b, from, to, blocks, biomes, find, &mut beds)?;
        // block entities
        let list = |v: usize| world.versions[v].layout.named.get("block_entities").copied().ok_or("block_entities");
        let mut v = world.versions[SERVER].format().read(list(SERVER)?, &mut r, false)?;
        for n in 0..self.path.len() - 1 {
            let (mut ctx, _) = context(&world, &self.path, &self.dynamic, &mut self.states, n, n + 1);
            v = ctx.convert(list(self.path[n])?, list(self.path[n + 1])?, v)?.unwrap_or(V::L(Vec::new()));
        }
        if let (Some(bed), V::L(l)) = (bed_type, &mut v) {
            // the fields of `block_entities`: place in the chunk, height, type, data
            let y = |section: usize, i: usize| ((section << 4) + (i >> 8)) as i64 + self.bottom;
            let place = |i: usize| ((i & 15) << 4 | i >> 4 & 15) as i64;
            l.extend(beds.iter().map(|(s, i)| V::L(vec![V::I(place(*i)), V::I(y(*s, *i)), V::I(bed as i64), V::B(vec![0])])));
        }
        world.versions[self.client].format().write(list(self.client)?, &v, &mut b)?;
        chunk::light(&mut r, &mut b, from, to)?;
        out.to_client(self.client_number(key, name)?, &b);
        Ok(())
    }
}

fn context<'a>(
    world: &'a World,
    path: &[usize],
    dynamic: &'a Dynamic,
    states: &'a mut [State],
    i: usize,
    j: usize,
) -> (Ctx<'a>, &'a crate::step::Way) {
    let (a, b) = (path[i], path[j]);
    let way = world.way(a, b);
    let ctx = Ctx {
        from: &world.versions[a],
        to: &world.versions[b],
        way,
        dynamic: dynamic.maps.get(i.min(j)),
        regs: &world.regs,
        to_client: j > i,
        to_older: b > a,
        entity: None,
        id: 0,
        changed: false,
        in_item: false,
        state: &mut states[i.min(j)],
    };
    (ctx, way)
}
/// What the neighbour calls a packet.
fn other_packet(world: &World, a: usize, b: usize, key: &str, name: &str) -> Option<&'static str> {
    let names = &world.versions[b].names;
    let list = format!("packets/{key}");
    let same = |n: &str| names.number(&list, n).map(|i| names.list(&list)[i as usize]);
    let replace = world.versions[a.max(b)].replace.iter().filter(|r| r.registry == list);
    let renamed = replace.filter_map(|r| if a < b { (r.from == name).then_some(&r.to) } else { (r.to == name).then_some(&r.from) });
    renamed.filter_map(|n| same(n)).next().or_else(|| same(name))
}

/// Every version that can join, for people.
pub fn supported() -> String {
    let mut all: Vec<&str> = Vec::new();
    for r in VERSIONS.iter().flat_map(|v| v.releases.iter().rev()) {
        if !all.contains(r) {
            all.push(r);
        }
    }
    all.join(", ")
}
/// The answer to a client whose version isn't supported.
pub fn refusal(protocol: i32) -> String {
    let what = if protocol < VERSIONS[SERVER].protocol { "old" } else { "new" };
    format!("Your version of Minecraft is too {what} for this server. You can join with: {}", supported())
}

/// Changes the answer for the server list so that the client shows, in red, which versions fit.
pub fn status(json: &str) -> Option<String> {
    let first = |v: &'static crate::world::File| (v.releases[0], v.releases[v.releases.len() - 1]);
    let range = format!("{} - {}", first(VERSIONS.last()?).0, first(&VERSIONS[0]).1);
    let at = json.find("\"version\":{\"name\":\"")? + 19;
    let end = json[at..].find('"')? + at;
    let json = format!("{}{range}{}", &json[..at], &json[end..]);
    // the server puts the client's own number there because someone translates for it
    let at = json.find("\"protocol\":")? + 11;
    let end = json[at..].find(|c: char| c != '-' && !c.is_ascii_digit())? + at;
    Some(format!("{}{}{}", &json[..at], VERSIONS[SERVER].protocol, &json[end..]))
}
