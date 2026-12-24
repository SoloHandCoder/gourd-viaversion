//! Between 1.21.5 and 1.21.4.
use crate::layout::{T, TextForm};
use crate::nbt::Nbt;
use crate::step::{Ctx, Hooks, Out};
use crate::value::{Item, Res, V};

pub const DOWN: Hooks = Hooks {
    types: &[("block_entity", chunk_block), ("team", team)],
    packets: &[("play_s2c.block_entity_data", block), ("play_s2c.add_entity", add_entity), ("play_s2c.set_equipment", equipment)],
    fields: &[
        ("AbstractMinecart.custom_display_block", minecart),
        ("MushroomCow.type", mushroom_cow),
        ("AbstractHorse.flags", horse),
    ],
    item: Some(item),
};
pub const UP: Hooks = Hooks { packets: &[("play_c2s.container_click", click)], item: Some(item_up), ..Hooks::NONE };

/// Texts in blocks were JSON in strings.
fn texts(c: &mut Ctx, data: &mut Nbt) {
    let mut old = |t: &mut Nbt| {
        crate::text::convert(c, TextForm::New, TextForm::Old, t);
        *t = Nbt::Text(t.json());
    };
    if let Some(name) = data.get_mut("CustomName") {
        old(name);
    }
    for side in ["front_text", "back_text"] {
        for lines in ["messages", "filtered_messages"] {
            if let Some(Nbt::List(l)) = data.get_mut(side).and_then(|s| s.get_mut(lines)) {
                l.iter_mut().for_each(&mut old);
            }
        }
    }
}
fn chunk_block(c: &mut Ctx, mut v: V, ta: T, tb: T) -> Res<Option<V>> {
    super::block_data(c, &mut v, ta, texts)?;
    c.plain(ta, tb, v)
}
fn block(c: &mut Ctx, mut v: V, t: T) -> Res<Out> {
    super::block_data(c, &mut v, t, texts)?;
    Ok(Out::Go(v))
}
/// Two settings of a team were words.
fn team(c: &mut Ctx, mut v: V, ta: T, tb: T) -> Res<Option<V>> {
    let words = [("visibility", ["always", "never", "hideForOtherTeams", "hideForOwnTeam"]), ("collision", ["always", "never", "pushOtherTeams", "pushOwnTeam"])];
    for (name, words) in words {
        if let Some(f) = c.field_mut(ta, &mut v, name) {
            *f = V::S(words.get(f.int() as usize).unwrap_or(&"always").to_string());
        }
    }
    c.plain(ta, tb, v)
}
/// Experience had a packet of its own, with its value in it.
fn add_entity(c: &mut Ctx, v: V, t: T) -> Res<Out> {
    if c.entity.map(|e| c.name("entity_type", e)) != Some("experience_orb") {
        return Ok(Out::Go(v));
    }
    let field = |n: &str| c.field(t, &v, n).clone();
    let orb = vec![("id", field("id")), ("x", field("x")), ("y", field("y")), ("z", field("z")), ("value", V::I(1))];
    let motion = vec![("id", field("id")), ("x", field("mx")), ("y", field("my")), ("z", field("mz"))];
    Ok(Out::These(vec![
        ("add_experience_orb", c.packet("play_s2c.add_experience_orb", orb)?),
        ("set_entity_motion", c.packet("play_s2c.set_entity_motion", motion)?),
    ]))
}

/// The block in a minecart was a number, and whether to show it another field.
fn minecart(c: &mut Ctx, v: V) -> Res<Vec<(&'static str, V)>> {
    let state = v.int();
    let block = if state == 0 { 0 } else { c.block_state(state) };
    Ok(vec![("AbstractMinecart.display_block", V::I(block)), ("AbstractMinecart.custom_display", V::I((state != 0) as i64))])
}
fn mushroom_cow(_: &mut Ctx, v: V) -> Res<Vec<(&'static str, V)>> {
    Ok(vec![("MushroomCow.type", V::S(if v.int() == 1 { "brown" } else { "red" }.into()))])
}
/// Saddles weren't something that animals wear, but a mark on them.
const SADDLED: i64 = 4;
fn horse(c: &mut Ctx, v: V) -> Res<Vec<(&'static str, V)>> {
    let known = c.state.horses.entry(c.id).or_default();
    known.0 = v.int() & !SADDLED;
    Ok(vec![("AbstractHorse.flags", V::I(known.0 | if known.1 { SADDLED } else { 0 }))])
}
fn equipment(c: &mut Ctx, v: V, t: T) -> Res<Out> {
    let kind = c.entity.map_or("", |e| c.name("entity_type", e));
    let slots = c.field(t, &v, "slots").list();
    let saddle = slots.iter().find(|s| c.slot_name(&s.list()[0]) == "saddle").map(|s| s.list()[1] != V::N);
    let Some(saddled) = saddle else { return Ok(Out::Go(v)) };
    let data = match kind {
        "pig" => c.metadata_field("Pig.saddle_id", V::I(saddled as i64)),
        "strider" => c.metadata_field("Strider.saddle_id", V::I(saddled as i64)),
        _ => {
            let known = c.state.horses.entry(c.id).or_default();
            known.1 = saddled;
            let flags = known.0 | if saddled { SADDLED } else { 0 };
            c.metadata_field("AbstractHorse.flags", V::I(flags))
        }
    };
    let id = c.field(t, &v, "id").clone();
    let mut out = Vec::new();
    if let Some(p) = c.turn("play_s2c.set_equipment", t, v)? {
        out.push(("set_equipment", p));
    }
    if let Some(d) = data {
        out.push(("set_entity_data", c.packet("play_s2c.set_entity_data", vec![("id", id), ("data", V::L(vec![d]))])?));
    }
    Ok(Out::These(out))
}

/// Parts of an item that had "show it in the description" themselves.
const SHOWN: [&str; 9] =
    ["enchantments", "stored_enchantments", "can_place_on", "can_break", "attribute_modifiers", "dyed_color", "trim", "jukebox_playable", "unbreakable"];
fn item(c: &mut Ctx, before: &Item, out: &mut Item) -> Res<()> {
    let number = |v: &crate::step::Version, n: &str| v.names.number("registry/data_component_type", n).unwrap_or(-1);
    let Some(V::L(display)) = before.component(number(c.from, "tooltip_display")) else { return Ok(()) };
    let mut more = false;
    for hidden in display[1].list() {
        let name = c.name("data_component_type", hidden.int() as i32);
        if !SHOWN.contains(&name) {
            more = true;
        } else if let Some(V::L(l)) = out.added.iter_mut().find(|o| o.0 == number(c.to, name)).map(|o| &mut o.1) {
            if let Some(show) = l.last_mut() {
                *show = V::I(0);
            }
        }
    }
    if display[0].int() != 0 {
        out.added.push((number(c.to, "hide_tooltip"), V::N));
    }
    if more {
        out.added.push((number(c.to, "hide_additional_tooltip"), V::N));
    }
    Ok(())
}
fn item_up(c: &mut Ctx, before: &Item, out: &mut Item) -> Res<()> {
    let number = |v: &crate::step::Version, n: &str| v.names.number("registry/data_component_type", n).unwrap_or(-1);
    let mut hidden: Vec<i32> = SHOWN
        .iter()
        .filter(|n| matches!(before.component(number(c.from, n)), Some(V::L(l)) if l.last().is_some_and(|s| s.int() == 0)))
        .map(|n| number(c.to, n))
        .collect();
    if before.component(number(c.from, "hide_additional_tooltip")).is_some() {
        let more = ["banner_patterns", "bees", "block_entity_data", "block_state", "bundle_contents", "charged_projectiles", "container", "container_loot"];
        let rest = ["firework_explosion", "fireworks", "instrument", "map_id", "painting/variant", "pot_decorations", "potion_contents", "tropical_fish/pattern", "written_book_content"];
        hidden.extend(more.iter().chain(&rest).map(|n| number(c.to, n)));
    }
    let all = before.component(number(c.from, "hide_tooltip")).is_some();
    if all || !hidden.is_empty() {
        let hidden = hidden.into_iter().map(|h| V::I(h as i64)).collect();
        out.added.push((number(c.to, "tooltip_display"), V::L(vec![V::I(all as i64), V::L(hidden)])));
    }
    Ok(())
}
/// The client told whole items; now it tells short sums of them. Without them the server just sends what changed.
fn click(c: &mut Ctx, v: V, t: T) -> Res<Out> {
    let all = ["container", "state", "slot", "button", "mode"].map(|n| (n, c.field(t, &v, n).clone()));
    Ok(Out::These(vec![("container_click", c.packet("play_c2s.container_click", all.to_vec())?)]))
}
