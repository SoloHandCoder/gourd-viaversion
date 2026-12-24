//! Between 1.21.11 and 1.21.9.
use crate::layout::T;
use crate::step::{Ctx, Hooks, Out};
use crate::value::{Res, V};

pub const DOWN: Hooks = Hooks {
    packets: &[("play_s2c.initialize_border", border), ("play_s2c.set_border_lerp_size", border), ("play_s2c.set_time", calm_down)],
    fields: &[("Bee.anger_end_time", bee), ("Wolf.anger_end_time", wolf)],
    ..Hooks::NONE
};
pub const UP: Hooks = Hooks::NONE;

/// The time was in milliseconds, now it is in ticks.
fn border(c: &mut Ctx, mut v: V, t: T) -> Res<Out> {
    if let Some(time) = c.field_mut(t, &mut v, "time") {
        *time = V::I(time.int().saturating_mul(50));
    }
    Ok(Out::Go(v))
}
/// The server told how long an animal is still angry, and when that was over. Now it tells only the time of the end.
fn anger(c: &mut Ctx, end: V, field: &'static str) -> Res<Vec<(&'static str, V)>> {
    // nothing stays angry for longer than 39 seconds; the time isn't known yet right after joining
    let left = (end.int() - c.state.time).clamp(0, 39 * 20);
    c.state.angry.remove(&c.id);
    if let (true, Some(calm)) = (left > 0, c.metadata_field(field, V::I(0))) {
        c.state.angry.insert(c.id, (c.state.time + left, calm));
    }
    Ok(vec![(field, V::I(left))])
}
fn bee(c: &mut Ctx, end: V) -> Res<Vec<(&'static str, V)>> {
    anger(c, end, "Bee.remaining_anger_time")
}
fn wolf(c: &mut Ctx, end: V) -> Res<Vec<(&'static str, V)>> {
    anger(c, end, "Wolf.remaining_anger_time")
}
fn calm_down(c: &mut Ctx, v: V, t: T) -> Res<Out> {
    let now = c.field(t, &v, "time").int();
    c.state.time = now;
    let over: Vec<i32> = c.state.angry.iter().filter(|(_, a)| a.0 <= now).map(|(id, _)| *id).collect();
    if over.is_empty() {
        return Ok(Out::Go(v));
    }
    let mut out = Vec::new();
    for id in over {
        if let Some((_, calm)) = c.state.angry.remove(&id) {
            out.push(("set_entity_data", c.packet("play_s2c.set_entity_data", vec![("id", V::I(id as i64)), ("data", V::L(vec![calm]))])?));
        }
    }
    if let Some(v) = c.turn("play_s2c.set_time", t, v)? {
        out.push(("set_time", v));
    }
    Ok(Out::These(out))
}
