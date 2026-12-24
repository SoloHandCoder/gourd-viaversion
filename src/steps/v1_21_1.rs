//! Between 1.21.2 and 1.21.1.
use crate::layout::T;
use crate::step::{Ctx, Hooks, Out};
use crate::value::{Item, Res, V};
use std::collections::BTreeMap;

pub const DOWN: Hooks = Hooks {
    types: &[("particle", particle), ("trim_material", trim_material)],
    packets: &[
        ("login_s2c.login_finished", finished),
        ("play_s2c.add_entity", add_entity),
        ("play_s2c.entity_position_sync", position),
        ("play_s2c.teleport_entity", position),
        ("play_s2c.move_minecart_along_track", minecart),
        ("play_s2c.player_position", player_position),
        ("play_s2c.player_rotation", player_rotation),
        ("play_s2c.player_info_update", player_info),
        ("play_s2c.set_cursor_item", cursor_item),
        ("play_s2c.set_player_inventory", player_inventory),
        ("play_s2c.set_time", time),
        ("play_s2c.cooldown", cooldown),
        ("play_s2c.explode", explode),
        ("play_s2c.update_recipes", update_recipes),
        ("play_s2c.recipe_book_settings", book_settings),
        ("play_s2c.recipe_book_add", book_add),
        ("play_s2c.recipe_book_remove", book_remove),
        ("play_s2c.place_ghost_recipe", ghost),
    ],
    item: Some(item),
    ..Hooks::NONE
};
pub const UP: Hooks = Hooks {
    types: &[("trim_material", trim_material)],
    packets: &[
        ("play_c2s.accept_teleportation", accept),
        ("play_c2s.player_input", input),
        ("play_c2s.player_command", command),
        ("play_c2s.interact", acted),
        ("play_c2s.player_action", acted),
        ("play_c2s.move_player_pos", moved),
        ("play_c2s.move_player_pos_rot", moved),
        ("play_c2s.move_player_rot", turned),
        ("play_c2s.move_player_status_only", moved),
        ("play_c2s.place_recipe", place_recipe),
        ("play_c2s.recipe_book_seen_recipe", seen_recipe),
    ],
    item: Some(item_up),
    ..Hooks::NONE
};
const NOTHING: Res<Out> = Ok(Out::These(Vec::new()));
fn one(name: &'static str, v: V) -> Res<Out> {
    Ok(Out::These(vec![(name, v)]))
}

/// With `strict` the client would leave if something in a packet surprises it.
fn finished(c: &mut Ctx, v: V, t: T) -> Res<Out> {
    let profile = c.field(t, &v, "profile").clone();
    one("game_profile", c.packet("login_s2c.game_profile", vec![("profile", profile), ("strict", V::I(0))])?)
}

// ---- items and particles ----

/// The parts of a color were numbers from 0 to 1.
fn particle(c: &mut Ctx, mut v: V, ta: T, tb: T) -> Res<Option<V>> {
    let name = c.case_name(ta, &v);
    if !matches!(name, "dust" | "dust_color_transition") {
        return c.plain(ta, tb, v);
    }
    if let V::C(kind, inside) = &mut v {
        *kind = c.case(tb, name).ok_or("no dust")?;
        if let V::L(l) = &mut **inside {
            let colors = l.len() - 1;
            for color in &mut l[..colors] {
                let rgb = color.int();
                *color = V::L([16, 8, 0].map(|s| V::f32((rgb >> s & 255) as f32 / 255.)).to_vec());
            }
        }
    }
    Ok(Some(v))
}
/// Other colors for some kinds of armor: the kinds had numbers, then names. The client has the usual ones itself.
fn trim_material(c: &mut Ctx, mut v: V, ta: T, tb: T) -> Res<Option<V>> {
    if let V::O(m) = &mut v {
        if let V::L(l) = &mut **m {
            l[3] = V::L(vec![]);
        }
    }
    c.plain(ta, tb, v)
}
const FIRE: &str = "minecraft:is_fire";
fn item(c: &mut Ctx, from: &Item, to: &mut Item) -> Res<()> {
    let old = |n: &str| c.from.names.number("registry/data_component_type", n).and_then(|i| from.component(i));
    let new = |n: &str| c.number("data_component_type", n);
    if let (Some(V::S(tag)), Some(id)) = (old("damage_resistant"), new("fire_resistant")) {
        if tag == FIRE {
            to.added.push((id, V::N));
        }
    }
    // how long eating takes was a part of the food
    if let (Some(V::L(eating)), Some(id)) = (old("consumable"), new("food")) {
        if let Some((_, V::L(food))) = to.added.iter_mut().find(|a| a.0 == id) {
            food[3] = eating[0].clone();
        }
    }
    Ok(())
}
fn item_up(c: &mut Ctx, from: &Item, to: &mut Item) -> Res<()> {
    let old = c.from.names.number("registry/data_component_type", "fire_resistant");
    if let (Some(_), Some(id)) = (old.and_then(|i| from.component(i)), c.number("data_component_type", "damage_resistant")) {
        to.added.push((id, V::S(FIRE.into())));
    }
    Ok(())
}

// ---- entities ----

const WOODS: [&str; 9] = ["oak", "spruce", "birch", "jungle", "acacia", "cherry", "dark_oak", "mangrove", "bamboo"];
fn add_entity(c: &mut Ctx, v: V, t: T) -> Res<Out> {
    let name = c.entity.map_or("", |e| c.name("entity_type", e));
    let wood = ["_chest_boat", "_chest_raft", "_boat", "_raft"].iter().find_map(|s| name.strip_suffix(s));
    let Some(wood) = wood else { return Ok(Out::Go(v)) };
    // pale oak looks most like birch
    let wood = WOODS.iter().position(|w| *w == wood).unwrap_or(2) as i64;
    let id = c.field(t, &v, "id").clone();
    let mut out = Vec::new();
    out.extend(c.turn("play_s2c.add_entity", t, v)?.map(|v| ("add_entity", v)));
    if let Some(kind) = c.metadata_field("Boat.type", V::I(wood)) {
        out.push(("set_entity_data", c.packet("play_s2c.set_entity_data", vec![("id", id), ("data", V::L(vec![kind]))])?));
    }
    Ok(Out::These(out))
}
fn angle(degrees: f32) -> V {
    V::I((degrees * 256. / 360.).floor() as i64 as i8 as i64)
}
fn to_place(c: &Ctx, id: V, pos: &V, turned: [V; 2], ground: V) -> Res<Out> {
    let [yaw, pitch] = turned;
    let mut fields = vec![("id", id), ("yaw", yaw), ("pitch", pitch), ("ground", ground)];
    fields.extend(["x", "y", "z"].into_iter().zip(pos.list().iter().cloned()));
    one("teleport_entity", c.packet("play_s2c.teleport_entity", fields)?)
}
fn position(c: &mut Ctx, v: V, t: T) -> Res<Out> {
    // only absolute places can be told
    if c.field(t, &v, "relative").clone() != V::N && c.field(t, &v, "relative").int() & 31 != 0 {
        return NOTHING;
    }
    let change = c.field(t, &v, "change").list();
    let turned = [&change[2], &change[3]].map(|a| angle(a.as_f32()));
    to_place(c, c.field(t, &v, "id").clone(), &change[0], turned, c.field(t, &v, "ground").clone())
}
fn minecart(c: &mut Ctx, v: V, t: T) -> Res<Out> {
    let Some(last) = c.field(t, &v, "steps").list().last() else { return NOTHING };
    let l = last.list();
    to_place(c, c.field(t, &v, "id").clone(), &l[0], [l[2].clone(), l[3].clone()], V::I(1))
}

// ---- the player ----

/// Turning the player was only possible together with a teleport. The client accepts it; the server must not hear of that.
const TURN: i64 = 0x7fff_fff0;
fn player_position(c: &mut Ctx, v: V, t: T) -> Res<Out> {
    let change = c.field(t, &v, "change").list();
    let relative = c.field(t, &v, "relative").int();
    let mut fields = vec![("yaw", change[2].clone()), ("pitch", change[3].clone()), ("relative", V::I(relative & 31)), ("id", c.field(t, &v, "id").clone())];
    fields.extend(["x", "y", "z"].into_iter().zip(change[0].list().iter().cloned()));
    let mut out = vec![("player_position", c.packet("play_s2c.player_position", fields)?)];
    let speed: Vec<f64> = change[1].list().iter().map(V::as_f64).collect();
    if speed.iter().any(|s| *s != 0.) && relative & (7 << 5) == 0 {
        let mut fields = vec![("id", V::I(c.state.player as i64))];
        fields.extend(["x", "y", "z"].into_iter().zip(speed.iter().map(|s| V::I((s.clamp(-3.9, 3.9) * 8000.) as i64))));
        out.push(("set_entity_motion", c.packet("play_s2c.set_entity_motion", fields)?));
    }
    Ok(Out::These(out))
}
fn player_rotation(c: &mut Ctx, v: V, t: T) -> Res<Out> {
    let get = |n: &'static str| (n, c.field(t, &v, n).clone());
    one("player_position", c.packet("play_s2c.player_position", vec![get("yaw"), get("pitch"), ("relative", V::I(7)), ("id", V::I(TURN))])?)
}
fn accept(c: &mut Ctx, v: V, t: T) -> Res<Out> {
    if c.field(t, &v, "id").int() == TURN { NOTHING } else { Ok(Out::Go(v)) }
}
/// It didn't tell the order of the list.
const ORDER: i64 = 64;
fn player_info(c: &mut Ctx, mut v: V, t: T) -> Res<Out> {
    if let Some(actions) = c.field_mut(t, &mut v, "actions") {
        *actions = V::I(actions.int() & !ORDER);
        if actions.int() == 0 {
            return NOTHING;
        }
    }
    Ok(Out::Go(v))
}
/// A clock that stands still was told as a negative time.
fn time(c: &mut Ctx, v: V, t: T) -> Res<Out> {
    let day = c.field(t, &v, "day").int();
    let day = if c.field(t, &v, "moves").int() != 0 { day } else { -day.max(1) };
    one("set_time", c.packet("play_s2c.set_time", vec![("time", c.field(t, &v, "time").clone()), ("day", V::I(day))])?)
}
fn same_item(c: &mut Ctx, v: V) -> Res<V> {
    let V::Item(i) = v else { return Ok(V::N) };
    Ok(c.item(*i)?.map_or(V::N, |i| V::Item(i.into())))
}
/// Two windows that were no windows: the cursor, and the inventory without anything open.
fn slot(c: &mut Ctx, v: V, t: T, window: i64, slot: V) -> Res<Out> {
    let item = same_item(c, c.field(t, &v, "item").clone())?;
    one("container_set_slot", c.packet("play_s2c.container_set_slot", vec![("container", V::I(window)), ("slot", slot), ("item", item)])?)
}
fn cursor_item(c: &mut Ctx, v: V, t: T) -> Res<Out> {
    slot(c, v, t, -1, V::I(-1))
}
fn player_inventory(c: &mut Ctx, v: V, t: T) -> Res<Out> {
    let place = c.field(t, &v, "slot").clone();
    slot(c, v, t, -2, place)
}
/// Now groups of items cool down. Usually they are named like the item.
fn cooldown(c: &mut Ctx, v: V, t: T) -> Res<Out> {
    let group = c.field(t, &v, "group").str().trim_start_matches("minecraft:");
    let Some(item) = c.number("item", group) else { return NOTHING };
    one("cooldown", c.packet("play_s2c.cooldown", vec![("item", V::I(item as i64)), ("duration", c.field(t, &v, "duration").clone())])?)
}
fn explode(c: &mut Ctx, v: V, t: T) -> Res<Out> {
    let get = |n: &str| c.field(t, &v, n).clone();
    let (center, push, particle, sound) = (get("center"), get("knockback"), get("particle"), get("sound"));
    let named = |v: &crate::step::Version, n: &str| v.layout.named[n];
    let Some(particle) = c.convert(named(c.from, "particle"), named(c.to, "particle"), particle)? else { return NOTHING };
    let Some(sound) = c.convert(named(c.from, "sound"), named(c.to, "sound"), sound)? else { return NOTHING };
    let mut fields = vec![("small", particle.clone()), ("particle", particle), ("sound", sound)];
    fields.extend(["x", "y", "z"].into_iter().zip(center.list().iter().cloned()));
    if let V::O(push) = push {
        fields.extend(["kx", "ky", "kz"].into_iter().zip(push.list().iter().map(|p| V::f32(p.as_f64() as f32))));
    }
    one("explode", c.packet("play_s2c.explode", fields)?)
}

// ---- what the player does ----

const SNEAK: i64 = 32;
/// The end of a tick wasn't told; most of them have a movement as the last thing.
fn tick(c: &Ctx, out: &mut Vec<(&'static str, V)>) -> Res<()> {
    out.push(("client_tick_end", c.packet("play_c2s.client_tick_end", vec![])?));
    Ok(())
}
fn keys(c: &mut Ctx, keys: i64, out: &mut Vec<(&'static str, V)>) -> Res<()> {
    if c.state.keys != keys {
        c.state.keys = keys;
        out.push(("player_input", c.packet("play_c2s.player_input", vec![("flags", V::I(keys))])?));
    }
    Ok(())
}
/// It was only told in a vehicle, as numbers.
fn input(c: &mut Ctx, v: V, t: T) -> Res<Out> {
    let get = |n: &str| c.field(t, &v, n);
    let (left, forward, flags) = (get("left").as_f32(), get("forward").as_f32(), get("flags").int());
    let pressed = [forward > 0., forward < 0., left > 0., left < 0., flags & 1 != 0, flags & 2 != 0];
    let mut out = Vec::new();
    keys(c, pressed.iter().enumerate().map(|(i, p)| (*p as i64) << i).sum(), &mut out)?;
    Ok(Out::These(out))
}
fn command(c: &mut Ctx, v: V, t: T) -> Res<Out> {
    match c.field(t, &v, "action").int() {
        0 => c.state.sneaking = true,
        1 => c.state.sneaking = false,
        _ => return Ok(Out::Go(v)),
    }
    let mut out = Vec::new();
    let pressed = if c.state.sneaking { SNEAK } else { 0 };
    keys(c, pressed, &mut out)?;
    out.extend(c.turn("play_c2s.player_command", t, v)?.map(|v| ("player_command", v)));
    Ok(Out::These(out))
}
fn name_of(c: &Ctx, t: T) -> Res<&'static str> {
    let name = &c.from.layout.types[t].name;
    let name = name.rsplit('.').next().unwrap_or(name);
    let all = ["interact", "player_action", "move_player_pos", "move_player_pos_rot", "move_player_rot", "move_player_status_only"];
    all.into_iter().find(|n| *n == name).ok_or(format!("{name} is no movement"))
}
/// Before hitting and digging, so that swinging the arm for it isn't taken for a part of something else.
fn acted(c: &mut Ctx, v: V, t: T) -> Res<Out> {
    let name = name_of(c, t)?;
    let mut out = Vec::new();
    tick(c, &mut out)?;
    out.extend(c.turn(&format!("play_c2s.{name}"), t, v)?.map(|v| (name, v)));
    Ok(Out::These(out))
}
fn turned(c: &mut Ctx, v: V, t: T) -> Res<Out> {
    let name = name_of(c, t)?;
    let mut out = Vec::new();
    out.extend(c.turn(&format!("play_c2s.{name}"), t, v)?.map(|v| (name, v)));
    tick(c, &mut out)?;
    Ok(Out::These(out))
}
/// Whoever moves on their own has left the vehicle, and its keys are no longer told.
fn moved(c: &mut Ctx, v: V, t: T) -> Res<Out> {
    let mut out = Vec::new();
    let pressed = if c.state.sneaking { SNEAK } else { 0 };
    keys(c, pressed, &mut out)?;
    if let Out::These(l) = turned(c, v, t)? {
        out.extend(l);
    }
    Ok(Out::These(out))
}

// ---- recipes ----

/// The client needs all recipes to show those in its book. The server only tells what the player knows, and how it looks; the
/// recipes are made from that.
#[derive(Default)]
pub struct Recipes {
    /// Those in the book, by their number.
    known: BTreeMap<i64, V>,
    /// Those that work without the book: of the stonecutter, and which items fit into the smithing table.
    others: Vec<V>,
    settings: Vec<u8>,
    /// The last one the player clicked on.
    clicked: Option<String>,
}
const PREFIX: &str = "gourd:";
/// More than there are in the game; each costs memory.
const MOST: usize = 20_000;
fn stack(item: i32) -> V {
    V::Item(Item { item, count: 1, added: vec![], removed: vec![], origin: None, changed: false }.into())
}
fn stacks(items: Vec<i32>) -> V {
    V::L(items.into_iter().map(stack).collect())
}
fn recipe(c: &Ctx, id: String, kind: &str, content: V) -> Option<V> {
    let kind = c.number("recipe_serializer", kind)?;
    Some(V::L(vec![V::S(format!("{PREFIX}{id}")), V::C(kind, content.into())]))
}
/// All items that a part of a recipe can be.
fn items(c: &mut Ctx, t: T, v: &V) -> Vec<i32> {
    let V::C(_, inside) = v else { return vec![] };
    let kind = c.case_name(t, v);
    let mut item = |i: i64| c.by_name("item", i).map(|i| i as i32);
    match kind {
        "item" => item(inside.int()).into_iter().collect(),
        "item_stack" => match &**inside {
            V::Item(i) => item(i.item as i64).into_iter().collect(),
            _ => vec![],
        },
        "tag" => c.state.item_tags.get(inside.str()).cloned().unwrap_or_default(),
        "composite" => inside.list().iter().flat_map(|v| items(c, t, v)).collect(),
        "with_remainder" => inside.list().first().map_or(vec![], |v| items(c, t, v)),
        _ => vec![],
    }
}
fn result(c: &mut Ctx, t: T, v: &V) -> Res<Option<V>> {
    if let (V::C(_, inside), "item_stack") = (v, c.case_name(t, v)) {
        return Ok(Some(same_item(c, (**inside).clone())?).filter(|i| *i != V::N));
    }
    Ok(items(c, t, v).first().map(|i| stack(*i)))
}
fn display(c: &mut Ctx, entry: &[V]) -> Res<Option<V>> {
    let [id, shown, group, category, _, flags] = entry else { return Err("not a recipe".into()) };
    let (kind, V::C(_, inside)) = (c.case_name(c.from.layout.named["recipe_display"], shown), shown) else { return Ok(None) };
    let slot = c.from.layout.named["slot_display"];
    let l = inside.list();
    let group = V::S(match group.int() {
        0 => String::new(),
        n => n.to_string(),
    });
    let category = c.name("recipe_book_category", category.int() as i32);
    let of = |names: &[&str]| V::I(names.iter().position(|n| category.ends_with(n)).unwrap_or(names.len()) as i64);
    let crafting = of(&["building_blocks", "redstone", "equipment"]);
    let id = id.int().to_string();
    let parts = |c: &mut Ctx, l: &V| V::L(l.list().iter().map(|i| stacks(items(c, slot, i))).collect());
    Ok(match kind {
        "crafting_shaped" => {
            let Some(made) = result(c, slot, &l[3])? else { return Ok(None) };
            if l[2].list().len() as i64 != l[0].int().saturating_mul(l[1].int()) {
                return Ok(None);
            }
            let content = vec![group, crafting, l[0].clone(), l[1].clone(), parts(c, &l[2]), made, V::I(flags.int() & 1)];
            recipe(c, id, kind, V::L(content))
        }
        "crafting_shapeless" => {
            let Some(made) = result(c, slot, &l[1])? else { return Ok(None) };
            let content = vec![group, crafting, parts(c, &l[0]), made];
            recipe(c, id, kind, V::L(content))
        }
        "furnace" => {
            let Some(made) = result(c, slot, &l[2])? else { return Ok(None) };
            let kinds = [("blast", "blasting"), ("smoker", "smoking"), ("campfire", "campfire_cooking")];
            let kind = kinds.iter().find(|k| category.starts_with(k.0)).map_or("smelting", |k| k.1);
            let content = vec![group, of(&["food", "blocks"]), stacks(items(c, slot, &l[0])), made, l[5].clone(), l[4].clone()];
            recipe(c, id, kind, V::L(content))
        }
        _ => None,
    })
}
fn all_recipes(c: &Ctx) -> Res<(&'static str, V)> {
    let r = &c.state.recipes;
    let all = r.others.iter().chain(r.known.values()).cloned().collect();
    Ok(("update_recipes", c.packet("play_s2c.update_recipes", vec![("recipes", V::L(all))])?))
}
fn update_recipes(c: &mut Ctx, v: V, t: T) -> Res<Out> {
    let slot = c.from.layout.named["slot_display"];
    let mut others = Vec::new();
    for (i, r) in c.field(t, &v, "stonecutter").list().iter().enumerate() {
        let input = match &r.list()[0] {
            V::S(tag) => c.state.item_tags.get(tag).cloned().unwrap_or_default(),
            l => l.list().iter().filter_map(|i| c.by_name("item", i.int())).map(|i| i as i32).collect(),
        };
        if let Some(made) = result(c, slot, &r.list()[1])? {
            others.extend(recipe(c, format!("cut/{i}"), "stonecutting", V::L(vec![V::S(String::new()), stacks(input), made])));
        }
    }
    let sets = c.field(t, &v, "sets").list();
    let mut set = |name: &str| {
        let set = sets.iter().find(|s| s.list()[0].str().trim_start_matches("minecraft:") == name);
        stacks(set.map_or(&[][..], |s| s.list()[1].list()).iter().filter_map(|i| c.by_name("item", i.int())).map(|i| i as i32).collect())
    };
    let parts = ["smithing_template", "smithing_base", "smithing_addition"].map(&mut set).to_vec();
    others.extend(recipe(c, "smithing".into(), "smithing_trim", V::L(parts)));
    c.state.recipes.others = others;
    let p = all_recipes(c)?;
    Ok(Out::These(vec![p]))
}
fn book_settings(c: &mut Ctx, v: V, t: T) -> Res<Out> {
    if let V::B(b) = c.field(t, &v, "settings") {
        c.state.recipes.settings = b.clone();
    }
    NOTHING
}
fn book(c: &Ctx, action: i64, recipes: Vec<V>, new: Vec<V>) -> Res<(&'static str, V)> {
    let mut settings = c.state.recipes.settings.clone();
    settings.resize(8, 0);
    let mut fields = vec![("action", V::I(action)), ("settings", V::B(settings)), ("recipes", V::L(recipes))];
    if action == 0 {
        fields.push(("new", V::L(new)));
    }
    Ok(("recipe", c.packet("play_s2c.recipe", fields)?))
}
fn book_add(c: &mut Ctx, v: V, t: T) -> Res<Out> {
    let replace = c.field(t, &v, "replace").int() != 0;
    if replace {
        c.state.recipes.known.clear();
    }
    let (mut names, mut new) = (Vec::new(), Vec::new());
    for entry in c.field(t, &v, "entries").list() {
        let entry = entry.list();
        let Some(r) = display(c, entry)? else { continue };
        if c.state.recipes.known.len() >= MOST {
            break;
        }
        let name = r.list()[0].clone();
        if entry[5].int() & 2 != 0 {
            new.push(name.clone());
        }
        names.push(name);
        c.state.recipes.known.insert(entry[0].int(), r);
    }
    if names.is_empty() && !replace {
        return NOTHING;
    }
    Ok(Out::These(vec![all_recipes(c)?, book(c, if replace { 0 } else { 1 }, names, new)?]))
}
fn book_remove(c: &mut Ctx, v: V, t: T) -> Res<Out> {
    let gone: Vec<i64> = c.field(t, &v, "recipes").list().iter().map(V::int).collect();
    gone.iter().for_each(|i| drop(c.state.recipes.known.remove(i)));
    let names = gone.iter().map(|i| V::S(format!("{PREFIX}{i}"))).collect();
    Ok(Out::These(vec![book(c, 2, names, vec![])?]))
}
/// The shadow of a recipe whose items aren't there comes after a click on it.
fn ghost(c: &mut Ctx, v: V, t: T) -> Res<Out> {
    let Some(id) = c.state.recipes.clicked.clone() else { return NOTHING };
    one("place_ghost_recipe", c.packet("play_s2c.place_ghost_recipe", vec![("container", c.field(t, &v, "container").clone()), ("recipe", V::S(id))])?)
}
fn number(v: &V) -> Option<V> {
    v.str().strip_prefix(PREFIX)?.parse::<i32>().ok().map(|i| V::I(i as i64))
}
fn place_recipe(c: &mut Ctx, v: V, t: T) -> Res<Out> {
    let get = |n: &'static str| (n, c.field(t, &v, n).clone());
    let Some(id) = number(c.field(t, &v, "recipe")) else { return NOTHING };
    let p = c.packet("play_c2s.place_recipe", vec![get("container"), ("recipe", id), get("all")])?;
    // the state of the other direction is the same one
    c.state.recipes.clicked = Some(c.field(t, &v, "recipe").str().into());
    one("place_recipe", p)
}
fn seen_recipe(c: &mut Ctx, v: V, t: T) -> Res<Out> {
    let Some(id) = number(c.field(t, &v, "recipe")) else { return NOTHING };
    one("recipe_book_seen_recipe", c.packet("play_c2s.recipe_book_seen_recipe", vec![("recipe", id)])?)
}
