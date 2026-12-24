//! Lets players with other versions of Minecraft join. The README says how to install it, docs/ADDING_A_VERSION.md how it works.
use gourd_plugin::*;
use std::cell::RefCell;
use std::rc::Rc;

mod chunk;
pub mod data;
pub mod items;
pub mod layout;
pub mod nbt;
pub mod session;
pub mod step;
mod steps;
mod text;
pub mod value;
pub mod world;

use session::{Session, Sink};
use world::{SERVER, VERSIONS, World};

thread_local!(static WORLD: RefCell<Option<Rc<World>>> = const { RefCell::new(None) });
fn world() -> Option<Rc<World>> {
    WORLD.with_borrow(|w| w.clone())
}
struct ToWire<'a>(&'a mut Wire);
impl Sink for ToWire<'_> {
    fn pass(&mut self, id: i32) {
        self.0.pass_as(id);
    }
    fn to_client(&mut self, id: i32, data: &[u8]) {
        self.0.to_client(id, data);
    }
    fn to_server(&mut self, id: i32, data: &[u8]) {
        self.0.to_server(id, data);
    }
    fn close(&mut self) {
        self.0.close();
    }
}

struct Via {
    session: Session,
    client: Client,
    told: u32,
}
impl Translator for Via {
    fn prepare(_: Worker) -> Result {
        let world = World::load().map_err(|e| error(&e))?;
        WORLD.set(Some(Rc::new(world)));
        Ok(())
    }
    fn new(client: Client) -> Self {
        let world = world().expect("prepare ran before");
        let place = world.place(client.protocol).unwrap_or(SERVER);
        Via { session: Session::new(world, place), client, told: 0 }
    }
    fn from_client(&mut self, packet: Packet, wire: &mut Wire) -> Result {
        self.session.from_client(packet.id, packet.data, &mut ToWire(wire)).map_err(|e| error(&e))
    }
    fn from_server(&mut self, packet: Packet, wire: &mut Wire) -> Result {
        let r = self.session.from_server(packet.id, packet.data, &mut ToWire(wire));
        for p in self.session.problems.drain(..) {
            self.told += 1;
            if self.told <= 20 {
                log!("a packet for {} (protocol {}) was left out: {p}", self.client.address, self.client.protocol);
            }
        }
        r.map_err(|e| error(&e))
    }
}
fn error(e: &str) -> Error {
    Error::from(e.to_string())
}

/// Tells clients with a version that isn't supported which ones are.
struct Refuse {
    protocol: i32,
    login: Option<bool>,
}
impl Translator for Refuse {
    fn new(client: Client) -> Self {
        Self { protocol: client.protocol, login: None }
    }
    fn from_client(&mut self, packet: Packet, wire: &mut Wire) -> Result {
        match self.login {
            None => {
                let mut r = packet.reader();
                let _ = (r.varint()?, r.string()?, r.u16()?);
                self.login = Some(r.varint()? != 1);
                wire.pass();
            }
            Some(false) => wire.pass(),
            // the first packet of a login has the same place in every version, and so has the answer
            Some(true) => {
                let text = format!("{{\"text\":\"{}\"}}", session::refusal(self.protocol));
                wire.to_client(0, &PacketWriter::new().string(&text).finish());
                wire.close();
            }
        }
        Ok(())
    }
    fn from_server(&mut self, packet: Packet, wire: &mut Wire) -> Result {
        if self.login == Some(true) {
            return Ok(());
        }
        if packet.id == 0 {
            if let Some(s) = session::status(packet.reader().string()?) {
                wire.to_client(0, &PacketWriter::new().string(&s).finish());
                return Ok(());
            }
        }
        wire.pass();
        Ok(())
    }
}

/// Whether the server numbers a registry as the tables say.
fn same_names(names: &data::Names, r: &str) -> bool {
    let key = match r.strip_prefix("packet/") {
        Some(p) => format!("packets/{p}"),
        None => format!("registry/{r}"),
    };
    registry(r).iter().map(|n| n.replace('/', "_")).eq(names.list(&key).iter().map(|n| n.replace('/', "_")))
}

/// Released versions have numbers below that; those of snapshots are much higher.
const HIGHEST: i32 = 1500;

#[plugin(name = "ViaVersion")]
fn main(server: &mut Setup) -> Result {
    if !server.needs([Permit::Translate]) {
        return Ok(());
    }
    let own = &VERSIONS[SERVER];
    let names = data::Names::read(own.name, own.data(), None);
    if let Some(r) = ["item", "block", "packet/play_s2c", "packet/play_c2s"].iter().find(|r| !same_names(&names, r)) {
        let text = format!("this plugin is for a server with version {} (another {r} list). Get the one that fits your server", own.name);
        return Err(error(&text));
    }
    let supported: Vec<i32> = VERSIONS.iter().map(|v| v.protocol).filter(|p| *p != own.protocol).collect();
    let others: Vec<i32> = (0..HIGHEST).filter(|p| !VERSIONS.iter().any(|v| v.protocol == *p)).collect();
    server.translator::<Via>(&supported)?;
    server.translator::<Refuse>(&others)?;
    log!("Players can join with {}", session::supported());
    Ok(())
}
