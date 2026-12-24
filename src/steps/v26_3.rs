//! Between 26.4 and 26.3.
use crate::layout::T;
use crate::step::{Ctx, Hooks, Out};
use crate::value::{Res, V, small_vec};

pub const DOWN: Hooks = Hooks {
    types: &[("argument", argument), ("suggestions", suggestions)],
    packets: &[
        ("play_s2c.explode", explode),
        ("play_s2c.add_entity_motion", push),
        ("play_s2c.entity_position_sync", position),
    ],
    ..Hooks::NONE
};
pub const UP: Hooks = Hooks::NONE;

/// The kinds of text argument were one type before.
pub fn argument(c: &mut Ctx, v: V, ta: T, tb: T) -> Res<Option<V>> {
    let string = c.case(tb, "string").unwrap_or(-1);
    let name = c.case_name(ta, &v);
    if name == "string" || c.by_name("command_argument_type", if let V::C(i, _) = v { i as i64 } else { -1 }) != Some(string as i64) {
        return super::argument(c, v, ta, tb);
    }
    let kind = match name {
        "word" => 0,
        "greedy_string" => 2,
        _ => 1,
    };
    Ok(Some(V::C(string, V::L(vec![V::I(kind)]).into())))
}
fn suggestions(c: &mut Ctx, v: V, ta: T, _: T) -> Res<Option<V>> {
    let name = match c.case_name(ta, &v) {
        "literal" => "ask_server",
        n => n,
    };
    Ok(Some(V::S(format!("minecraft:{name}"))))
}
/// A particle that nobody sees.
fn no_particle(c: &Ctx) -> Res<V> {
    let block = c.number("particle_type", "block").ok_or("no block particle")?;
    Ok(V::C(block, V::I(0).into()))
}
fn explode(c: &mut Ctx, v: V, t: T) -> Res<Out> {
    let (particle, sound) = (*c.field(t, &v, "particle") != V::N, *c.field(t, &v, "sound") != V::N);
    let Some(mut out) = c.turn("play_s2c.explode", t, v)? else { return Ok(Out::These(vec![])) };
    let to = c.packet_type("play_s2c.explode")?;
    if !particle {
        c.set(to, &mut out, "particle", no_particle(c)?);
    }
    c.set(to, &mut out, "play", V::I(sound as i64));
    Ok(Out::These(vec![("explode", out)]))
}
/// Only an explosion can push the player without stopping them first. This one is far away, silent and invisible.
fn push(c: &mut Ctx, v: V, t: T) -> Res<Out> {
    if c.field(t, &v, "id").int() as i32 != c.state.player {
        return Ok(Out::These(vec![]));
    }
    let V::B(motion) = c.field(t, &v, "motion") else { return Ok(Out::These(vec![])) };
    let push = V::some(V::L(small_vec(motion)?.map(V::f64).to_vec()));
    let far = V::L(vec![V::f64(0.), V::f64(-10_000.), V::f64(0.)]);
    let p = c.packet("play_s2c.explode", vec![("center", far), ("knockback", push), ("particle", no_particle(c)?), ("play", V::I(0))])?;
    Ok(Out::These(vec![("explode", p)]))
}
/// The head turns with a packet of its own.
fn position(c: &mut Ctx, v: V, t: T) -> Res<Out> {
    let (id, head) = (c.field(t, &v, "id").clone(), c.field(t, &v, "head").as_f32());
    let Some(p) = c.turn("play_s2c.entity_position_sync", t, v)? else { return Ok(Out::These(vec![])) };
    let head = c.packet("play_s2c.rotate_head", vec![("id", id), ("yaw", V::I((head * 256. / 360.).floor() as i64 as i8 as i64))])?;
    Ok(Out::These(vec![("entity_position_sync", p), ("rotate_head", head)]))
}
