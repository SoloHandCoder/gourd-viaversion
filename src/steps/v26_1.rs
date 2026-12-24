//! Between 26.2 and 26.1.
use crate::layout::T;
use crate::step::{Ctx, Hooks, Out};
use crate::value::{Res, V};

pub const DOWN: Hooks = Hooks { types: &[("team", team)], packets: &[], ..Hooks::NONE };
pub const UP: Hooks = Hooks { types: &[], packets: &[("play_c2s.spectate_entity", spectate)], ..Hooks::NONE };

/// Teams without a color had the format "reset" as one.
fn team(c: &mut Ctx, mut v: V, ta: T, tb: T) -> Res<Option<V>> {
    if let Some(color) = c.field_mut(ta, &mut v, "color") {
        *color = match color {
            V::O(i) => (**i).clone(),
            _ => V::I(21),
        };
    }
    // now it isn't an option any more, so it has to go around the usual way
    let all = ["title", "prefix", "suffix", "visibility", "collision", "color", "options"].map(|n| (n, c.field(ta, &v, n).clone()));
    let mut out = Vec::new();
    for (n, v) in all {
        let v = match v {
            V::B(b) => V::B(c.text(crate::layout::TextForm::New, crate::layout::TextForm::New, b)?),
            v => v,
        };
        out.push((n, v));
    }
    c.make(tb, out).map(Some)
}
/// Zero means nobody now.
fn spectate(c: &mut Ctx, v: V, t: T) -> Res<Out> {
    let target = V::I(c.field(t, &v, "target").int() + 1);
    Ok(Out::These(vec![("spectator_action", c.packet("play_c2s.spectator_action", vec![("target", target)])?)]))
}
