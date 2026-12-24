//! Between 1.21.6 and 1.21.5.
use crate::layout::T;
use crate::step::{Ctx, Hooks};
use crate::value::{Res, V};

pub const DOWN: Hooks = Hooks { types: &[("sound_source", sound_source)], packets: &[], ..Hooks::NONE };
pub const UP: Hooks = Hooks::NONE;

/// The sounds of the interface had no volume of their own.
fn sound_source(c: &mut Ctx, v: V, ta: T, tb: T) -> Res<Option<V>> {
    Ok(Some(c.plain(ta, tb, v)?.unwrap_or(V::I(0))))
}
