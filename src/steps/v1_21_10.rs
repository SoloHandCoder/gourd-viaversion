//! Between 1.21.11 and 1.21.9.
use crate::layout::T;
use crate::step::{Ctx, Hooks, Out};
use crate::value::{Res, V};

pub const DOWN: Hooks = Hooks { types: &[], packets: &[("play_s2c.initialize_border", border), ("play_s2c.set_border_lerp_size", border)], ..Hooks::NONE };
pub const UP: Hooks = Hooks::NONE;

/// The time was in milliseconds, now it is in ticks.
fn border(c: &mut Ctx, mut v: V, t: T) -> Res<Out> {
    if let Some(time) = c.field_mut(t, &mut v, "time") {
        *time = V::I(time.int().saturating_mul(50));
    }
    Ok(Out::Go(v))
}
