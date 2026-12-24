//! Between 1.21.4 and 1.21.2.
use crate::layout::T;
use crate::step::{Ctx, Hooks, Out};
use crate::value::{Res, V};

pub const DOWN: Hooks = Hooks {
    types: &[("component.custom_model_data", model)],
    packets: &[("play_s2c.set_held_slot", held), ("play_s2c.player_info_update", player_info)],
    fields: &[("Salmon.type", salmon)],
    ..Hooks::NONE
};
pub const UP: Hooks = Hooks {
    types: &[("component.custom_model_data", model_up)],
    packets: &[
        ("play_c2s.set_carried_item", carried),
        ("play_c2s.pick_item", pick),
        ("play_c2s.move_player_pos", moved),
        ("play_c2s.move_player_pos_rot", moved),
        ("play_c2s.move_player_rot", moved),
        ("play_c2s.move_player_status_only", moved),
    ],
    ..Hooks::NONE
};

fn salmon(_: &mut Ctx, v: V) -> Res<Vec<(&'static str, V)>> {
    Ok(vec![("Salmon.type", V::S(["small", "medium", "large"].get(v.int() as usize).unwrap_or(&"medium").to_string()))])
}
/// It was one number.
fn model(c: &mut Ctx, v: V, _: T, _: T) -> Res<Option<V>> {
    let floats = v.list()[0].list();
    let number = floats.first().map(|f| f.as_f32());
    c.changed |= floats.len() != 1 || v.list()[1..].iter().any(|l| !l.list().is_empty()) || number.is_some_and(|n| n.fract() != 0.);
    Ok(number.map(|n| V::I(n as i64)))
}
fn model_up(_: &mut Ctx, v: V, _: T, _: T) -> Res<Option<V>> {
    let empty = || V::L(vec![]);
    Ok(Some(V::L(vec![V::L(vec![V::f32(v.int() as f32)]), empty(), empty(), empty()])))
}
/// It didn't tell whether hats are shown.
const HAT: i64 = 128;
fn player_info(c: &mut Ctx, mut v: V, t: T) -> Res<Out> {
    if let Some(actions) = c.field_mut(t, &mut v, "actions") {
        *actions = V::I(actions.int() & !HAT);
        if actions.int() == 0 {
            return Ok(Out::These(vec![]));
        }
    }
    Ok(Out::Go(v))
}
fn held(c: &mut Ctx, v: V, t: T) -> Res<Out> {
    c.state.held = c.field(t, &v, "slot").int();
    Ok(Out::Go(v))
}
fn carried(c: &mut Ctx, v: V, t: T) -> Res<Out> {
    c.state.held = c.field(t, &v, "slot").int();
    Ok(Out::Go(v))
}
/// The client looked for the item itself and named its place; that is the same as swapping it into the hand.
fn pick(c: &mut Ctx, v: V, t: T) -> Res<Out> {
    let slot = c.field(t, &v, "slot").int();
    if !(9..36).contains(&slot) {
        return Ok(Out::These(vec![]));
    }
    const SWAP: i64 = 2;
    let fields = vec![("slot", V::I(slot)), ("button", V::I(c.state.held)), ("mode", V::I(SWAP))];
    let p = c.packet("play_c2s.container_click", fields)?;
    Ok(Out::These(vec![("container_click", p)]))
}
/// It didn't say when the world is there; it moves then.
fn moved(c: &mut Ctx, v: V, t: T) -> Res<Out> {
    if c.state.loaded {
        return Ok(Out::Go(v));
    }
    c.state.loaded = true;
    let name = &c.from.layout.types[t].name;
    let name = name.rsplit('.').next().unwrap_or(name).to_string();
    let Some(name) = ["move_player_pos", "move_player_pos_rot", "move_player_rot", "move_player_status_only"].into_iter().find(|n| *n == name) else {
        return Ok(Out::Go(v));
    };
    let mut out = vec![("player_loaded", c.packet("play_c2s.player_loaded", vec![])?)];
    if let Some(v) = c.turn(&format!("play_c2s.{name}"), t, v)? {
        out.push((name, v));
    }
    Ok(Out::These(out))
}
