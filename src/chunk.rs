//! Chunks are most of what a server sends, so they don't go step by step: all block states are looked up at once in the table
//! from the server's version to the client's.
use crate::nbt::Nbt;
use crate::value::{Reader, Res, put_varint};
use std::ops::Range;

/// How a version writes chunks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Form {
    /// Each section says how many blocks with fluid it has.
    pub fluids: bool,
    /// Biomes with up to that many bits come with a palette.
    pub biome_palette: u8,
    /// The length of the data is sent although it is known, and the height maps are NBT.
    pub lengths: bool,
    /// Sets of bits are written as longs instead of bytes.
    pub longs: bool,
}
impl Form {
    pub fn of(protocol: i32) -> Self {
        Self { fluids: protocol >= 775, biome_palette: if protocol >= 778 { 8 } else { 3 }, lengths: protocol < 770, longs: protocol < 777 }
    }
}
/// From the numbers of the server to those of the client, and how many the client has. An empty table means they are the same.
#[derive(Default, Clone, Copy)]
pub struct Table<'a> {
    pub to: &'a [u32],
    pub size: usize,
}
impl Table<'_> {
    fn get(&self, v: u32) -> u32 {
        if self.to.is_empty() { v } else { self.to.get(v as usize).copied().unwrap_or(0) }
    }
    fn bits(&self) -> u8 {
        (usize::BITS - self.size.saturating_sub(1).leading_zeros()) as u8
    }
}

/// Everything of a chunk up to the block entities. `find`: numbers of block states whose places are wanted, as section and index.
#[allow(clippy::too_many_arguments)]
pub fn convert(
    r: &mut Reader,
    out: &mut Vec<u8>,
    from: Form,
    to: Form,
    blocks: Table,
    biomes: Table,
    find: Range<u32>,
    found: &mut Vec<(usize, usize)>,
) -> Res<()> {
    height_maps(r, out, from, to)?;
    let size = r.count(1)?;
    let data = r.take(size)?;
    let mut sections = Vec::with_capacity(data.len() + 64);
    let mut s = Reader::new(data);
    let mut section = 0;
    while s.left() > 0 {
        if !find.is_empty() {
            let mut look = Reader::new(&data[s.at + if from.fluids { 4 } else { 2 }..]);
            search(&mut look, from, &find, &mut |i| found.push((section, i)))?;
            section += 1;
        }
        sections.extend(s.take(2)?);
        let fluids = if from.fluids { s.take(2)? } else { &[0, 0] };
        if to.fluids {
            sections.extend(fluids);
        }
        container(&mut s, &mut sections, from.lengths, to.lengths, 4096, (8, 8), &blocks)?;
        container(&mut s, &mut sections, from.lengths, to.lengths, 64, (from.biome_palette, to.biome_palette), &biomes)?;
    }
    put_varint(out, sections.len() as i32);
    out.extend(sections);
    Ok(())
}

/// The numbers of the height maps that clients get, and their names in the older form.
const MAPS: [(i32, &str); 6] = [
    (0, "WORLD_SURFACE_WG"),
    (1, "WORLD_SURFACE"),
    (2, "OCEAN_FLOOR_WG"),
    (3, "OCEAN_FLOOR"),
    (4, "MOTION_BLOCKING"),
    (5, "MOTION_BLOCKING_NO_LEAVES"),
];
fn height_maps(r: &mut Reader, out: &mut Vec<u8>, from: Form, to: Form) -> Res<()> {
    let mut maps: Vec<(i32, Vec<i64>)> = Vec::new();
    if from.lengths {
        let n = r.left();
        let rest = r.take(n)?;
        let mut again = Reader::new(rest);
        crate::nbt::skip(&mut again)?;
        r.at -= n - again.at;
        if let Nbt::Map(m) = Nbt::parse(&rest[..again.at])? {
            for (k, v) in m {
                if let (Some((id, _)), Nbt::Longs(v)) = (MAPS.iter().find(|x| x.1 == k), v) {
                    maps.push((*id, v));
                }
            }
        }
    } else {
        for _ in 0..r.count(2)? {
            let id = r.varint()?;
            let n = r.count(8)?;
            maps.push((id, (0..n).map(|_| r.i64()).collect::<Res<_>>()?));
        }
    }
    if to.lengths {
        let named = maps.into_iter().filter_map(|(id, v)| Some((MAPS.iter().find(|x| x.0 == id)?.1.to_string(), Nbt::Longs(v))));
        out.extend(Nbt::Map(named.collect()).bytes());
    } else {
        put_varint(out, maps.len() as i32);
        for (id, v) in maps {
            put_varint(out, id);
            put_varint(out, v.len() as i32);
            v.iter().for_each(|x| out.extend(x.to_be_bytes()));
        }
    }
    Ok(())
}

fn longs(entries: usize, bits: u8) -> usize {
    entries.div_ceil(64 / bits as usize)
}
/// Blocks or biomes of one section: bits per entry, a palette unless there are many bits, and the entries packed into longs.
/// `palette`: up to how many bits there is one, here and there.
fn container(r: &mut Reader, out: &mut Vec<u8>, lengths: bool, put_lengths: bool, entries: usize, palette: (u8, u8), t: &Table) -> Res<()> {
    let bits = r.u8()?;
    if bits > 32 {
        return Err(format!("{bits} bits for an entry of a chunk"));
    }
    let length = |r: &mut Reader| if lengths { r.varint().map(drop) } else { Ok(()) };
    if bits == 0 {
        out.push(0);
        put_varint(out, t.get(r.varint()? as u32) as i32);
        length(r)?;
        if put_lengths {
            out.push(0);
        }
        return Ok(());
    }
    // blocks have at least 4 bits, even if less are sent
    let wide = if entries == 4096 { bits.max(4) } else { bits };
    if wide <= palette.0 {
        let n = r.count(1)?;
        let list = (0..n).map(|_| Ok(t.get(r.varint()? as u32))).collect::<Res<Vec<_>>>()?;
        length(r)?;
        let count = longs(entries, wide);
        let data = r.take(count * 8)?;
        if wide <= palette.1 {
            out.push(bits);
            put_varint(out, n as i32);
            list.iter().for_each(|v| put_varint(out, *v as i32));
            if put_lengths {
                put_varint(out, count as i32);
            }
            out.extend(data);
        } else {
            repack(data, out, wide, t.bits().max(palette.1 + 1), entries, put_lengths, |v| list.get(v as usize).copied().unwrap_or(0));
        }
        return Ok(());
    }
    length(r)?;
    let data = r.take(longs(entries, bits) * 8)?;
    let new = t.bits();
    if new <= palette.1 {
        // so few exist that the client expects a palette here
        out.push(new.max(1));
        put_varint(out, t.size as i32);
        (0..t.size as i32).for_each(|i| put_varint(out, i));
        let at = out.len();
        repack(data, out, bits, new.max(1), entries, put_lengths, |v| t.get(v));
        out.remove(at);
    } else {
        repack(data, out, bits, new, entries, put_lengths, |v| t.get(v));
    }
    Ok(())
}
/// Finds blocks in a section. Nearly always a look at the palette is enough.
fn search(r: &mut Reader, form: Form, find: &Range<u32>, f: &mut dyn FnMut(usize)) -> Res<()> {
    let bits = r.u8()?;
    if bits == 0 || bits > 32 {
        return Ok(());
    }
    let mut palette = None;
    if bits <= 8 {
        let list = (0..r.count(1)?).map(|_| Ok(r.varint()? as u32)).collect::<Res<Vec<_>>>()?;
        if !list.iter().any(|v| find.contains(v)) {
            return Ok(());
        }
        palette = Some(list);
    }
    if form.lengths {
        r.varint()?;
    }
    let bits = bits.max(4) as usize;
    let (per, mask) = (64 / bits, (1u64 << bits) - 1);
    for i in 0..longs(4096, bits as u8) {
        let long = r.i64()? as u64;
        for n in 0..per.min(4096 - i * per) {
            let v = (long >> (n * bits) & mask) as u32;
            let v = palette.as_ref().map_or(v, |p| p.get(v as usize).copied().unwrap_or(0));
            if find.contains(&v) {
                f(i * per + n);
            }
        }
    }
    Ok(())
}
fn repack(data: &[u8], out: &mut Vec<u8>, bits: u8, new: u8, entries: usize, put_lengths: bool, f: impl Fn(u32) -> u32) {
    out.push(new);
    if put_lengths {
        put_varint(out, longs(entries, new) as i32);
    }
    let (mask, per, new_per) = ((1u64 << bits) - 1, 64 / bits as usize, 64 / new as usize);
    let (mut left, mut long, mut filled) = (entries, 0u64, 0);
    for chunk in data.chunks_exact(8) {
        let mut v = u64::from_be_bytes(chunk.try_into().unwrap());
        for _ in 0..per.min(left) {
            long |= (f((v & mask) as u32) as u64) << (filled * new as usize);
            v >>= bits;
            filled += 1;
            if filled == new_per {
                out.extend(long.to_be_bytes());
                (long, filled) = (0, 0);
            }
        }
        left -= per.min(left);
    }
    if filled > 0 {
        out.extend(long.to_be_bytes());
    }
}

/// `chunks_biomes`: only the biomes of a chunk.
pub fn biomes(data: &[u8], from: Form, to: Form, t: Table) -> Res<Vec<u8>> {
    let (mut r, mut out) = (Reader::new(data), Vec::with_capacity(data.len()));
    while r.left() > 0 {
        container(&mut r, &mut out, from.lengths, to.lengths, 64, (from.biome_palette, to.biome_palette), &t)?;
    }
    Ok(out)
}

/// Which sections have light, and the light itself. That is the end of the packet.
pub fn light(r: &mut Reader, out: &mut Vec<u8>, from: Form, to: Form) -> Res<()> {
    if from.longs != to.longs {
        for _ in 0..4 {
            let start = r.at;
            let n = r.count(1)?;
            r.take(n * if from.longs { 8 } else { 1 })?;
            out.extend(crate::value::other_bitset(&r.data[start..r.at], to.longs)?);
        }
    }
    out.extend(r.rest());
    Ok(())
}
