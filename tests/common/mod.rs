//! A bot that speaks any of the versions, with packets built from the descriptions in `protocols/`. It answers what a real client of that
//! version answers by itself, in the same order.
#![allow(dead_code)]
use gourd_viaversion::layout::{Kind, T};
use gourd_viaversion::step::Version;
use gourd_viaversion::value::{Reader, Res, V, put_varint};
use gourd_viaversion::world::{VERSIONS, World};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

/// All descriptions. They aren't made for several threads, so each test thread loads its own.
pub fn world() -> &'static World {
    thread_local!(static W: &'static World = Box::leak(Box::new(World::load().unwrap())));
    W.with(|w| *w)
}
pub fn place(name: &str) -> usize {
    VERSIONS.iter().position(|v| v.name == name).unwrap_or_else(|| panic!("no version {name}"))
}

/// The plugin, built once: its folder can be a server's plugin folder.
pub fn plugin() -> &'static str {
    static DIR: OnceLock<String> = OnceLock::new();
    DIR.get_or_init(|| {
        let root = env!("CARGO_MANIFEST_DIR");
        let target = format!("{root}/target/plugin");
        let ok = std::process::Command::new(env!("CARGO"))
            .args(["build", "--release", "--target", "wasm32-unknown-unknown", "--target-dir", &target])
            .current_dir(root)
            .status()
            .expect("cargo runs");
        assert!(ok.success(), "the plugin doesn't build");
        let dir = format!("{root}/target/test-plugins");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::copy(format!("{target}/wasm32-unknown-unknown/release/gourd_viaversion.wasm"), format!("{dir}/gourd-viaversion.wasm")).unwrap();
        dir
    })
}

/// A server with the plugin.
pub fn server(change: impl FnOnce(&mut gourd_server::Config)) -> gourd_bot::TestServer {
    let dir = plugin();
    gourd_bot::TestServer::start(|c| {
        c.plugin_dir = dir.into();
        c.plugins = toml::from_str("ViaVersion = { translate = true }").unwrap();
        change(c);
    })
}
/// The places of all versions but the server's own.
pub fn others() -> impl Iterator<Item = usize> {
    (0..VERSIONS.len()).filter(|v| *v != gourd_viaversion::world::SERVER)
}


#[derive(Clone, Debug)]
pub struct Got {
    pub state: &'static str,
    pub name: &'static str,
    pub value: V,
}
pub struct OldBot {
    sock: TcpStream,
    buf: Vec<u8>,
    compressed: bool,
    pub version: &'static Version,
    pub state: &'static str,
    pub player: i64,
    pub pos: [f64; 3],
    pub look: [f32; 2],
    sequence: i64,
    /// The type of each entity.
    pub entities: HashMap<i64, i64>,
    /// Everything so far, but for chunks.
    pub log: Vec<Got>,
    pub chunks: HashMap<[i32; 2], Sections>,
}
impl OldBot {
    pub fn connect(addr: SocketAddr, version: usize, protocol: i32, intent: i64) -> Self {
        let sock = TcpStream::connect(addr).unwrap();
        sock.set_nodelay(true).unwrap();
        sock.set_read_timeout(Some(Duration::from_millis(20))).unwrap();
        let mut b = Self {
            sock,
            buf: Vec::new(),
            compressed: false,
            version: &world().versions[version],
            state: "handshake",
            player: 0,
            pos: [0.; 3],
            look: [0.; 2],
            sequence: 0,
            entities: HashMap::new(),
            log: Vec::new(),
            chunks: HashMap::new(),
        };
        let host = V::S("localhost".into());
        b.send("intention", vec![("protocol", V::I(protocol as i64)), ("host", host), ("port", V::I(addr.port() as i64)), ("intent", V::I(intent))]);
        b.state = if intent == 1 { "status" } else { "login" };
        b
    }
    /// Joins and waits until the player stands in the world.
    pub fn join(addr: SocketAddr, version: usize, name: &str) -> Result<Self, String> {
        let protocol = world().versions[version].names.protocol;
        let mut b = Self::connect(addr, version, protocol, 2);
        b.send("hello", vec![("name", V::S(name.into())), ("id", V::B(vec![0; 16]))]);
        b.wait_where("play", "login", |_, _| true)?;
        b.wait_where("play", "player_position", |_, _| true)?;
        if b.has("play_c2s", "player_loaded") {
            b.send("player_loaded", vec![]);
        }
        Ok(b)
    }
    pub fn status(addr: SocketAddr, protocol: i32) -> String {
        let mut b = Self::connect(addr, 0, protocol, 1);
        b.send("status_request", vec![]);
        let v = b.wait_where("status", "status_response", |_, _| true).unwrap();
        v.list()[0].str().to_string()
    }
    pub fn has(&self, side: &str, name: &str) -> bool {
        self.version.names.number(&format!("packets/{side}"), name).is_some()
    }
    fn packet_type(&self, side: &str, name: &str) -> (i32, T) {
        let list = format!("{}_{side}", self.state);
        let id = self.version.names.number(&format!("packets/{list}"), name).unwrap_or_else(|| panic!("{} has no {list} {name}", self.version.names.version));
        (id, self.version.layout.packets[list.as_str()][id as usize].unwrap_or_else(|| panic!("{name} isn't described")))
    }
    /// Fields that aren't named get their defaults.
    pub fn build(&self, t: T, fields: Vec<(&str, V)>) -> V {
        let Kind::Struct(all) = self.version.layout.kind(t) else { panic!("not a struct") };
        let mut l: Vec<V> = Vec::new();
        for f in all {
            let there = f.when.as_ref().is_none_or(|w| w.holds(l[w.field].int()));
            let given = fields.iter().find(|x| x.0 == f.name).map(|x| x.1.clone());
            l.push(if there { given.unwrap_or_else(|| self.version.format().default(f.ty, f.default.as_deref()).unwrap()) } else { V::N });
        }
        for (n, _) in &fields {
            assert!(all.iter().any(|f| f.name == *n), "{} has no field {n}", self.version.names.version);
        }
        V::L(l)
    }
    pub fn send(&mut self, name: &str, fields: Vec<(&str, V)>) {
        let (id, t) = self.packet_type("c2s", name);
        let v = self.build(t, fields);
        let mut b = Vec::new();
        self.version.format().write(t, &v, &mut b).unwrap_or_else(|e| panic!("{name}: {e}"));
        self.send_raw(id, &b);
    }
    pub fn send_raw(&mut self, id: i32, data: &[u8]) {
        let mut p = Vec::new();
        if self.compressed {
            // small enough to go without
            p.push(0);
        }
        put_varint(&mut p, id);
        p.extend(data);
        let mut frame = Vec::new();
        put_varint(&mut frame, p.len() as i32);
        frame.extend(p);
        let _ = self.sock.write_all(&frame);
    }
    pub fn field<'v>(&self, side: &str, name: &str, v: &'v V, field: &str) -> &'v V {
        let (_, t) = self.packet_type(side, name);
        self.of(t, v, field)
    }
    pub fn of<'v>(&self, t: T, v: &'v V, field: &str) -> &'v V {
        let Kind::Struct(all) = self.version.layout.kind(t) else { panic!("not a struct") };
        &v.list()[all.iter().position(|f| f.name == field).unwrap_or_else(|| panic!("no field {field}"))]
    }

    fn frame(&mut self) -> Result<Option<Vec<u8>>, String> {
        let mut r = Reader::new(&self.buf);
        if let Ok(n) = r.varint() {
            if r.left() >= n as usize {
                let body = r.take(n as usize)?.to_vec();
                let at = r.at;
                self.buf.drain(..at);
                if !self.compressed {
                    return Ok(Some(body));
                }
                let mut r = Reader::new(&body);
                let size = r.varint()?;
                if size == 0 {
                    return Ok(Some(r.rest().to_vec()));
                }
                let mut out = Vec::new();
                flate2::read::ZlibDecoder::new(r.rest()).read_to_end(&mut out).map_err(|e| e.to_string())?;
                assert_eq!(out.len(), size as usize);
                return Ok(Some(out));
            }
        }
        let mut more = [0; 65536];
        match self.sock.read(&mut more) {
            Ok(0) => Err("the connection was closed".into()),
            Ok(n) => {
                self.buf.extend(&more[..n]);
                Ok(None)
            }
            Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }
    /// The next packet, if one comes soon. Everything is read completely, so a wrong byte anywhere fails the test.
    pub fn next(&mut self) -> Result<Option<Got>, String> {
        let Some(p) = self.frame()? else { return Ok(None) };
        let mut r = Reader::new(&p);
        let id = r.varint()?;
        let side = format!("{}_s2c", self.state);
        let name = self.version.names.list(&format!("packets/{side}")).get(id as usize).copied().ok_or(format!("{side} has no packet {id}"))?;
        let t = self.version.layout.packets[side.as_str()][id as usize].ok_or(format!("{name} isn't described"))?;
        if name == "level_chunk_with_light" {
            let (at, sections) = chunk(self.version, &p[r.at..]).map_err(|e| format!("chunk: {e}"))?;
            self.chunks.insert(at, sections);
            return Ok(Some(Got { state: self.state, name, value: V::N }));
        }
        let value = self.version.format().read(t, &mut r, false).map_err(|e| format!("{side} {name}: {e} in {:?}", &p[..p.len().min(200)]))?;
        if name == "add_entity" {
            self.entities.insert(value.list()[0].int(), value.list()[2].int());
        } else if name == "add_experience_orb" {
            self.entities.insert(value.list()[0].int(), self.number("entity_type", "experience_orb"));
        } else if name == "set_entity_data" {
            // the real client throws an exception for a value of another type
            let entity = value.list()[0].int();
            let kind = *self.entities.get(&entity).ok_or(format!("data of the unknown entity {entity}"))?;
            let fields = &self.version.metadata[kind as usize];
            for e in value.list()[1].list() {
                let [i, V::C(ty, _)] = e.list() else { return Err("strange entity data".into()) };
                let field = fields.get(i.int() as usize);
                if field.map(|f| f.1) != Some(*ty) {
                    let entity = self.version.names.list("registry/entity_type")[kind as usize];
                    return Err(format!("{entity} got a value of type {ty} for its field {}, {field:?}", i.int()));
                }
            }
        }
        if r.left() > 0 {
            return Err(format!("{side} {name}: {} bytes too many", r.left()));
        }
        if name == "commands" {
            self.check_commands(&value)?;
        }
        let got = Got { state: self.state, name, value };
        self.answer(&got)?;
        self.log.push(got.clone());
        Ok(Some(got))
    }
    /// Clients refuse all commands if one is about a registry they don't have.
    fn check_commands(&self, v: &V) -> Result<(), String> {
        if self.version.names.number("registry/command_argument_type", "resource_key").is_none() {
            return Ok(()); // since 26.4 they don't mind
        }
        let node = self.version.layout.named["command_node"];
        let ty = self.version.layout.named["argument"];
        for n in v.list()[0].list() {
            let V::C(kind, inside) = self.of(node, n, "argument") else { continue };
            let Kind::Switch(..) = self.version.layout.kind(ty) else { return Err("strange arguments".into()) };
            let kind = self.version.names.list("registry/command_argument_type")[*kind as usize];
            if matches!(kind, "resource" | "resource_or_tag" | "resource_selector") {
                let r = inside.list()[0].str().trim_start_matches("minecraft:");
                if !["registry", "synced"].iter().any(|k| self.version.names.lists.contains_key(format!("{k}/{r}").as_str())) {
                    return Err(format!("a command wants the unknown registry {r}"));
                }
            }
        }
        Ok(())
    }
    fn answer(&mut self, g: &Got) -> Result<(), String> {
        let get = |s: &Self, f: &str| s.field("s2c", g.name, &g.value, f).clone();
        match (g.state, g.name) {
            ("login", "login_compression") => self.compressed = true,
            ("login", "login_finished" | "game_profile") => {
                self.send("login_acknowledged", vec![]);
                // since 26.4 it starts here, and before with the packet that says so
                self.compressed |= self.has("login_c2s", "options_applied");
                self.state = "configuration";
            }
            ("login", "login_disconnect") => return Err(format!("refused: {}", get(self, "reason").str())),
            (_, "disconnect") => return Err(format!("disconnected: {:?}", get(self, "reason"))),
            ("configuration", "select_known_packs") => {
                self.send_distance(4);
                self.send("select_known_packs", vec![("packs", get(self, "packs"))])
            }
            ("configuration", "finish_configuration") => {
                self.send("finish_configuration", vec![]);
                self.state = "play";
            }
            (_, "keep_alive") => self.send("keep_alive", vec![("id", get(self, "id"))]),
            (_, "ping") => self.send("pong", vec![("id", get(self, "id"))]),
            ("play", "login") => {
                self.player = g.value.list()[0].int();
                self.entities.insert(self.player, self.number("entity_type", "player"));
            }
            ("play", "start_configuration") => {
                self.send("configuration_acknowledged", vec![]);
                self.state = "configuration";
            }
            ("play", "chunk_batch_finished") => self.send("chunk_batch_received", vec![("rate", V::f32(25.))]),
            ("play", "player_position") => {
                let id = get(self, "id");
                let (_, t) = self.packet_type("s2c", g.name);
                let Kind::Struct(f) = self.version.layout.kind(t) else { unreachable!() };
                let flags = get(self, "relative").int();
                // before 1.21.2 all of it was in the packet itself
                let (pos, look) = match f.iter().find(|f| f.name == "change") {
                    Some(change_type) => {
                        let change = get(self, "change");
                        let part = |n: &str| self.of(change_type.ty, &change, n).clone();
                        (part("pos").list().to_vec(), [part("yaw"), part("pitch")])
                    }
                    None => (["x", "y", "z"].map(|n| get(self, n)).to_vec(), [get(self, "yaw"), get(self, "pitch")]),
                };
                for (i, v) in pos.iter().enumerate() {
                    self.pos[i] = v.as_f64() + if flags >> i & 1 == 1 { self.pos[i] } else { 0. };
                }
                for (i, v) in look.iter().enumerate() {
                    self.look[i] = v.as_f32() + if flags >> (3 + i) & 1 == 1 { self.look[i] } else { 0. };
                }
                let here = self.here();
                let protocol = self.version.names.protocol;
                if protocol >= 777 {
                    let mut all = vec![("id", id)];
                    all.extend(here.into_iter().filter(|f| f.0 != "flags"));
                    self.send("accept_teleportation", all);
                } else {
                    self.send("accept_teleportation", vec![("id", id)]);
                    self.send("move_player_pos_rot", here);
                }
            }
            _ => {}
        }
        Ok(())
    }
    /// Its settings, with how many chunks it wants to see.
    pub fn send_distance(&mut self, distance: i64) {
        let (_, t) = self.packet_type("c2s", "client_information");
        let Kind::Struct(f) = self.version.layout.kind(t) else { unreachable!() };
        let info = self.build(f[0].ty, vec![("language", V::S("en_us".into())), ("distance", V::I(distance)), ("skin", V::I(127)), ("listing", V::I(1))]);
        self.send("client_information", vec![("info", info)]);
    }
    fn here(&self) -> Vec<(&'static str, V)> {
        let [x, y, z] = self.pos.map(V::f64);
        vec![("x", x), ("y", y), ("z", z), ("yaw", V::f32(self.look[0])), ("pitch", V::f32(self.look[1])), ("flags", V::I(0))]
    }

    /// Waits for a packet, also among those that came since [`Self::forget`].
    pub fn wait_where(&mut self, state: &str, name: &str, mut f: impl FnMut(&Self, &V) -> bool) -> Result<V, String> {
        let end = Instant::now() + Duration::from_secs(20);
        let mut at = 0;
        loop {
            while at < self.log.len() {
                let g = self.log[at].clone();
                at += 1;
                if g.state == state && g.name == name && f(self, &g.value) {
                    return Ok(g.value);
                }
            }
            if Instant::now() > end {
                let last: Vec<_> = self.log.iter().rev().take(12).map(|g| g.name).collect();
                return Err(format!("no {name} came. The last ones were {last:?}"));
            }
            self.next()?;
        }
    }
    pub fn wait(&mut self, name: &str) -> V {
        self.wait_where("play", name, |_, _| true).unwrap()
    }
    pub fn wait_for(&mut self, name: &str, f: impl FnMut(&Self, &V) -> bool) -> V {
        self.wait_where("play", name, f).unwrap()
    }
    pub fn forget(&mut self) {
        self.log.clear();
    }
    /// The name of a block as it was when its chunk came. The world goes down to -64.
    pub fn block(&self, x: i32, y: i32, z: i32) -> &'static str {
        let Some(c) = self.chunks.get(&[x >> 4, z >> 4]) else { return "no chunk" };
        let i = (y & 15) << 8 | (z & 15) << 4 | x & 15;
        self.block_name(c[(y + 64 >> 4) as usize][i as usize] as i64)
    }
    pub fn block_name(&self, state: i64) -> &'static str {
        self.version.names.blocks.iter().rfind(|b| b.first as i64 <= state).map_or("", |b| b.name)
    }
    /// Until the server answered everything sent so far.
    pub fn sync(&mut self) {
        let n = self.sequence + 1_000_000;
        self.sequence += 1;
        self.send("ping_request", vec![("time", V::I(n))]);
        self.wait_for("pong_response", |b, v| b.field("s2c", "pong_response", v, "time").int() == n);
    }
    pub fn command(&mut self, c: &str) {
        self.send("chat_command", vec![("command", V::S(c.into()))]);
    }
    pub fn chat(&mut self, m: &str) {
        self.send("chat", vec![("message", V::S(m.into()))]);
    }
    /// Waits for a message in the chat that contains `text`.
    pub fn hear(&mut self, text: &str) {
        let end = Instant::now() + Duration::from_secs(20);
        let mut at = 0;
        loop {
            while at < self.log.len() {
                let g = &self.log[at];
                at += 1;
                if matches!(g.name, "system_chat" | "player_chat" | "disguised_chat") && contains(&g.value, text) {
                    return;
                }
            }
            assert!(Instant::now() < end, "{}: nobody said {text:?}", self.version.names.version);
            self.next().unwrap_or_else(|e| panic!("{}: {e}", self.version.names.version));
        }
    }
    pub fn next_sequence(&mut self) -> V {
        self.sequence += 1;
        V::I(self.sequence)
    }
    pub fn number(&self, registry: &str, name: &str) -> i64 {
        self.version.names.number(&format!("registry/{registry}"), name).unwrap_or_else(|| panic!("no {registry} {name}")) as i64
    }
    pub fn move_to(&mut self, pos: [f64; 3], on_ground: bool) {
        // in steps that the server allows
        let from = self.pos;
        let n = (0..3).map(|i| (pos[i] - from[i]).abs()).fold(0., f64::max).ceil().max(1.) as usize * 2;
        for s in 1..=n {
            self.pos = std::array::from_fn(|i| from[i] + (pos[i] - from[i]) * s as f64 / n as f64);
            let [x, y, z] = self.pos.map(V::f64);
            self.send("move_player_pos", vec![("x", x), ("y", y), ("z", z), ("flags", V::I(on_ground as i64))]);
        }
    }
}
/// Whether a text is anywhere in a value.
pub fn contains(v: &V, text: &str) -> bool {
    match v {
        V::S(s) => s.contains(text),
        V::B(b) => String::from_utf8_lossy(b).contains(text),
        V::L(l) => l.iter().any(|v| contains(v, text)),
        V::O(v) | V::C(_, v) => contains(v, text),
        V::Item(i) => i.added.iter().any(|c| contains(&c.1, text)),
        _ => false,
    }
}
pub fn block_pos(x: i64, y: i64, z: i64) -> V {
    V::I((x & 0x3ffffff) << 38 | (z & 0x3ffffff) << 12 | y & 0xfff)
}

/// The blocks of a chunk, from the bottom up.
pub type Sections = Vec<Vec<u32>>;
/// Reads a whole chunk the way a client does, and checks that every number exists.
pub fn chunk(v: &Version, data: &[u8]) -> Res<([i32; 2], Sections)> {
    let protocol = v.names.protocol;
    let mut r = Reader::new(data);
    let at = [r.i32()?, r.i32()?];
    if protocol >= 770 {
        for _ in 0..r.count(2)? {
            r.varint()?;
            let n = r.count(8)?;
            r.take(n * 8)?;
        }
    } else {
        v.format().read(v.layout.types.iter().position(|t| matches!(t.kind, Kind::Nbt)).unwrap(), &mut r, false)?;
    }
    let n = r.count(1)?;
    let mut s = Reader::new(r.take(n)?);
    let mut sections = Vec::new();
    let biomes = v.names.list("synced/worldgen/biome").len() as u32;
    while s.left() > 0 {
        s.take(if protocol >= 775 { 4 } else { 2 })?;
        sections.push(container(&mut s, 4096, 4, 8, protocol < 770, v.names.states as u32)?);
        let (count, palette) = if protocol >= 778 { (4096, 8) } else { (64, 3) };
        container(&mut s, count, 1, palette, protocol < 770, biomes)?;
    }
    if sections.len() != 24 && sections.len() != 16 {
        return Err(format!("{} sections", sections.len()));
    }
    v.format().read(v.layout.named["block_entities"], &mut r, false)?;
    // light: 4 masks and 2 lists
    let mut lists = [0; 2];
    for i in 0..4 {
        let n = r.count(1)?;
        let part = r.take(if protocol >= 777 { n } else { n * 8 })?;
        if i < 2 {
            lists[i] = part.iter().map(|b| b.count_ones()).sum();
        }
    }
    for wanted in lists {
        if r.varint()? as u32 != wanted {
            return Err("the light doesn't fit its mask".into());
        }
        for _ in 0..wanted {
            if r.varint()? != 2048 {
                return Err("light of a wrong size".into());
            }
            r.take(2048)?;
        }
    }
    if r.left() > 0 { Err(format!("{} bytes too many", r.left())) } else { Ok((at, sections)) }
}
fn container(r: &mut Reader, entries: usize, least: u32, most: u32, lengths: bool, all: u32) -> Res<Vec<u32>> {
    let bits = r.u8()? as u32;
    let mut palette = Vec::new();
    if bits == 0 {
        palette.push(r.varint()? as u32);
    } else if bits <= most {
        palette = (0..r.count(1)?).map(|_| Ok(r.varint()? as u32)).collect::<Res<_>>()?;
    } else if bits > 32 || 1u64 << bits < all as u64 {
        return Err(format!("{bits} bits are not enough"));
    }
    let bits = if bits == 0 { 0 } else { bits.max(least) };
    let n = if bits == 0 { 0 } else { entries.div_ceil(64 / bits as usize) };
    if lengths && r.varint()? as usize != n {
        return Err("a wrong length".into());
    }
    let longs = (0..n).map(|_| Ok(r.i64()? as u64)).collect::<Res<Vec<_>>>()?;
    let mut out = Vec::with_capacity(entries);
    for i in 0..entries {
        let v = if bits == 0 {
            0
        } else {
            let per = 64 / bits as usize;
            (longs[i / per] >> (i % per * bits as usize) & ((1 << bits) - 1)) as u32
        };
        let v = if palette.is_empty() { v } else { *palette.get(v as usize).ok_or("outside of the palette")? };
        if v >= all {
            return Err(format!("there is no block or biome {v}"));
        }
        out.push(v);
    }
    Ok(out)
}
