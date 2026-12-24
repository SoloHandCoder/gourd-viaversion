//! Between 26.1 and 1.21.11.
use crate::layout::T;
use crate::step::{Ctx, Hooks, Out};
use crate::value::{Res, V, put_small_vec};

pub const DOWN: Hooks = Hooks {
    types: &[("spawn_info", spawn_info), ("slot_display", slot_display)],
    packets: &[("play_s2c.set_time", time), ("play_s2c.game_event", game_event)],
    ..Hooks::NONE
};
pub const UP: Hooks = Hooks { types: &[], packets: &[("play_c2s.interact", interact)], ..Hooks::NONE };
const SPECTATOR: i64 = 3;

/// Each kind of world got a clock of its own; there was one for all.
fn time(c: &mut Ctx, v: V, t: T) -> Res<Out> {
    let now = c.field(t, &v, "time").int();
    let clocks = c.field(t, &v, "clocks").list();
    let wanted = c.state.clock;
    // clocks are numbered as the server told; the first is that of the overworld
    if let Some(clock) = clocks.iter().find(|k| k.list()[0].int() == wanted).or(clocks.first()) {
        let clock = clock.list();
        (c.state.day, c.state.day_moves) = (clock[1].int(), clock[3].as_f32() != 0.);
    } else if c.state.day_moves {
        c.state.day += now - c.state.time;
    }
    c.state.time = now;
    let p = c.packet("play_s2c.set_time", vec![("time", V::I(now)), ("day", V::I(c.state.day)), ("moves", V::I(c.state.day_moves as i64))])?;
    Ok(Out::These(vec![("set_time", p)]))
}
fn spawn_info(c: &mut Ctx, v: V, ta: T, tb: T) -> Res<Option<V>> {
    c.state.gamemode = c.field(ta, &v, "gamemode").int();
    c.plain(ta, tb, v)
}
fn game_event(c: &mut Ctx, v: V, t: T) -> Res<Out> {
    if c.field(t, &v, "event").int() == 3 {
        c.state.gamemode = c.field(t, &v, "value").as_f32() as i64;
    }
    Ok(Out::Go(v))
}
/// Displays that only the newer version has become what is inside.
fn slot_display(c: &mut Ctx, v: V, ta: T, tb: T) -> Res<Option<V>> {
    let name = c.case_name(ta, &v);
    match (name, v) {
        ("dyed" | "with_any_potion" | "only_with_component", V::C(_, v)) => {
            let inner = match *v {
                V::L(mut l) => l.remove((name == "dyed") as usize),
                v => v,
            };
            c.convert(ta, tb, inner)
        }
        (_, v) => c.plain(ta, tb, v),
    }
}
/// Attacks became a packet of their own. Clicks were told twice, the exact one first.
fn interact(c: &mut Ctx, v: V, t: T) -> Res<Out> {
    let id = c.field(t, &v, "id").clone();
    let V::C(kind, what) = c.field(t, &v, "kind") else { return Err("a click without its kind".into()) };
    Ok(Out::These(match kind {
        1 if c.state.gamemode == SPECTATOR => vec![("spectate_entity", c.packet("play_c2s.spectate_entity", vec![("target", id)])?)],
        1 => vec![("attack", c.packet("play_c2s.attack", vec![("id", id)])?)],
        2 => {
            let at = what.list();
            let place = V::B(put_small_vec([0, 1, 2].map(|i| at[i].as_f32() as f64)));
            let fields = vec![("id", id), ("hand", at[3].clone()), ("at", place), ("sneaking", c.field(t, &v, "sneaking").clone())];
            vec![("interact", c.packet("play_c2s.interact", fields)?)]
        }
        _ => vec![],
    }))
}
