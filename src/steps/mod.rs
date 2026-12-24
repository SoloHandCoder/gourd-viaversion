//! What can't be described in `protocols/`: packets that became others, or a value that means something else.
use crate::layout::T;
use crate::nbt::Nbt;
use crate::step::{Ctx, Hooks};
use crate::value::{Res, V};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

mod v1_21_1;
mod v1_21_11;
mod v1_21_3;
mod v1_21_4;
mod v1_21_5;
mod v1_21_8;
mod v1_21_10;
mod v26_1;
mod v26_2;
mod v26_3;

/// What the steps remember about a connection.
#[derive(Default)]
pub struct State {
    /// The number of the player as an entity.
    pub player: i32,
    /// The number of a teleport that the client accepted, until it says where it is.
    pub teleport: Option<V>,
    /// It used an item since its last tick.
    pub used: bool,
    /// The open window, if it is a brewing stand.
    pub brewing: Option<i64>,
    pub cushions: HashSet<i64>,
    pub gamemode: i64,
    /// The clock of the world the player is in, by its number, and what it shows.
    pub clock: i64,
    pub time: i64,
    pub day: i64,
    pub day_moves: bool,
    /// Horses: their marks, and whether they wear a saddle.
    pub horses: HashMap<i32, (i64, bool)>,
    /// Bees and wolves: until when they are angry, and the data that says they no longer are.
    pub angry: HashMap<i32, (i64, V)>,
    /// Which items the client has in its tags.
    pub item_tags: Rc<HashMap<String, Vec<i32>>>,
    /// What the client knows of recipes, for those before 1.21.2.
    pub recipes: v1_21_1::Recipes,
    /// The keys for moving that the server knows of, and whether the player sneaks.
    pub keys: i64,
    pub sneaking: bool,
    /// The chosen place in the hotbar.
    pub held: i64,
    /// The client is in its world, and the server knows.
    pub loaded: bool,
}

/// The hooks between `older` and the version after it.
pub fn hooks(older: &str, to_older: bool) -> Hooks {
    match (older, to_older) {
        ("26.3", true) => v26_3::DOWN,
        ("26.3", false) => v26_3::UP,
        ("26.2", true) => v26_2::DOWN,
        ("26.2", false) => v26_2::UP,
        ("26.1.2", true) => v26_1::DOWN,
        ("26.1.2", false) => v26_1::UP,
        ("1.21.11", true) => v1_21_11::DOWN,
        ("1.21.11", false) => v1_21_11::UP,
        ("1.21.10", true) => v1_21_10::DOWN,
        ("1.21.10", false) => v1_21_10::UP,
        ("1.21.8", true) => v1_21_8::DOWN,
        ("1.21.8", false) => v1_21_8::UP,
        ("1.21.5", true) => v1_21_5::DOWN,
        ("1.21.5", false) => v1_21_5::UP,
        ("1.21.4", true) => v1_21_4::DOWN,
        ("1.21.4", false) => v1_21_4::UP,
        ("1.21.1", true) => v1_21_1::DOWN,
        ("1.21.1", false) => v1_21_1::UP,
        ("1.21.3", true) => v1_21_3::DOWN,
        ("1.21.3", false) => v1_21_3::UP,
        _ => Hooks::NONE,
    }
}

/// Changes the data of a block entity: the field `data` of a struct or packet, if it is a compound.
fn block_data(c: &mut Ctx, v: &mut V, t: T, f: impl FnOnce(&mut Ctx, &mut Nbt)) -> Res<()> {
    if let Some(V::B(b)) = c.field_mut(t, v, "data") {
        if b.first() == Some(&10) {
            let mut data = Nbt::parse(b)?;
            f(c, &mut data);
            *b = data.bytes();
        }
    }
    Ok(())
}

/// Arguments of commands that name something of a registry. Clients look up the registry, and some only the server has; those have
/// their own kind of argument, which since 26.4 is no longer a different one.
pub fn argument(c: &mut Ctx, v: V, ta: T, tb: T) -> Res<Option<V>> {
    let name = c.case_name(ta, &v);
    if let (Some(key), V::C(_, inside)) = (matches!(name, "resource" | "resource_or_tag").then(|| format!("{name}_key")), &v) {
        let registry = inside.list().first().map_or("", V::str);
        let registry = registry.strip_prefix("minecraft:").unwrap_or(registry);
        let lists = &c.to.names.lists;
        let known = lists.contains_key(format!("registry/{registry}").as_str()) || lists.contains_key(format!("synced/{registry}").as_str());
        if let (false, Some(key)) = (known, c.case(tb, &key)) {
            return Ok(Some(V::C(key, inside.clone())));
        }
    }
    c.plain(ta, tb, v)
}
