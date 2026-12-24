# How it works, and how to add a version

The plugin is a chain. Each step translates between two neighbouring versions, so a packet for 1.21.11 goes from 26.4.1 to 26.4,
26.3, 26.2, 26.1 and then to 1.21.11. A new version needs only one new step, and nobody has to know the others.

| Where | What |
|---|---|
| `data/<version>.txt` | names in the order of their numbers: blocks, items, packets, ... Made by a script, never by hand |
| `protocols/<version>.txt` | how packets look, and what replaces things that the older version doesn't have |
| `src/steps/` | hooks: the few things that need code, such as one packet that was two |
| `protocols/texts.txt` | words for messages that older clients can't translate themselves |
| `src/world.rs` | the list of versions |

Blocks in chunks don't take part in the chain. They are most of the traffic, so all steps are put into one table when the plugin
starts, and `src/chunk.rs` goes through each chunk once.

## Adding one

1. Download it and make its table. You need Java (21 for 1.20.5 to 1.21.11, 25 for 26.1 and newer) and a folder **outside** of
   this repository, because the files belong to Mojang:

   ```
   tools/fetch.py /somewhere/mc 1.21.1 --source
   tools/extract.py /somewhere/mc 26.4.1 26.4 ... 1.21.1
   ```

   Always name all versions, from the newest to the oldest. The first is written completely, the others as differences.
2. Add a line to `VERSIONS` in `src/world.rs`, and make `protocols/<version>.txt`.
3. Run `cargo test --test tables`. It lists everything that the older version lacks and that has no replacement yet, and packets
   without a description. Go on until it is content.
4. Compare the packets of both versions in the source from step 1. Write what differs into the file. Look at the types they use, too:
   a bot can't find a mistake here, because it reads the same descriptions.
5. Run all tests, then the real client (see [Testing](#testing)).

**A version newer than the server** is added in the same way: it goes to the top of the list, and `SERVER` in `src/world.rs`
becomes the place of the server's own version. The file that says what differs is always that of the *older* one of the two, so
the complete description moves to the new version, and the file of the server's version keeps only the differences. None of
this could be tried yet, as no newer version exists.

## The descriptions

A line that ends inside of brackets goes on in the next one. `#` starts a comment.

```
type hit = { pos: pos, face: direction, x: f32, y: f32, z: f32, inside: bool }
packet play_c2s use_item_on { hand: hand, hit: hit, sequence: varint }
case particle dust: { color: i32, scale: f32 }
replace block pale_oak_* -> birch_*
```

- `type NAME = ...` gives a type a name. In an older version's file it replaces the newer one everywhere, in all packets.
- `packet DIRECTION NAME { ... }`: the direction is one of `login_s2c`, `configuration_c2s`, `play_s2c` and so on; `common_` is for packets of
  configuration and play. `s2c` is to the client.
- `case TYPE KEY: ...` changes one case of a `switch`.
- `replace REGISTRY NAMES -> NAME`: the first line that fits counts. `*` stands for anything. Blocks can have properties:
  `-> lantern[hanging=true]`. Besides Minecraft's registries there are `packets/play_s2c` for renamed packets, and `metadata` for the
  values of entities, written `Class.field`.

| Type | Meaning |
|---|---|
| `bool u8 i8 u16 i16 i32 i64 f32 f64 varint varlong uuid string id` | what they say; `id` is a name such as `minecraft:stone` |
| `pos`, `lpvec3`, `nbt`, `text` | a block's place, a small vector, NBT, text |
| `raw<8>`, `bytes`, `rest` | 8 bytes; bytes with their length in front; all that is left |
| `opt<T>`, `list<T>`, `fixed<3, T>`, `either<A, B>` | maybe; with the count in front; exactly 3; one of two |
| `half<field, T>`, `grid<width, height, T>` | as many as half of a field, or as two fields multiplied |
| `{ a: T, b: T = 5 }` | fields. `= 5` is the value if the other version doesn't have the field |
| `b?a&4: T`, `b?a=1: T`, `b?a<2: T` | only there if `a` has bit 4, is 1, is below 2 |
| `enum(a b c)` | numbers with names. They are matched by name between versions |
| `switch reg<particle_type> { dust: T, ... }` | a number, and what follows depends on it |
| `reg<item>`, `set<item>`, `holder<sound_event, T>` | a number of a registry; several or a tag; a number or written out |
| `above` | nothing; it has the value of the packet's first number, for conditions |

Fields are matched by name. If a value can't be translated, the smallest thing around it that may be missing is left out: an entry
of a list, an optional value, or the packet.

## Hooks

`src/steps/v26_3.rs` is a short example. `DOWN` is to the older version, `UP` to the newer one. A hook can change a value and let it go on
(`Out::Go`), or make other packets from it (`Out::These`). `State` is what a step remembers about one connection.

Two rules, as packets come from strangers:

- Never `unwrap` what a client sent. An `Err` ends only that connection, with its text in the server's log.
- Never decide anything for the server. A hook says the same thing in another way; the server then checks it like every other packet.

## Items

If an item can't be shown as it is, the client gets a similar one, with a number hidden in its data. The plugin remembers for this
connection which item belongs to the number. When the client sends the item back, for example after moving it in creative mode, the
plugin puts the real one in. A number that the plugin didn't give to this client means nothing, so nobody can make items with it.

## Testing

```
cargo test
cargo test --test speed -- --ignored --nocapture
```

The first starts real servers, and a bot that speaks every version. The second measures what chunks cost.

The real game, on Linux, needs `Xvfb`, `xdotool` and ImageMagick. With a server that has `online_mode = false` and the player `Tester` as
an operator:

```
tools/fetch.py /somewhere/mc 1.21.1 --assets
cargo run --example walker -- 127.0.0.1:25565
MC=/somewhere/mc OUT=/somewhere/pictures tools/play.sh 1.21.1 127.0.0.1:25565 /somewhere/pictures/last.png tools/check.sh
```

The walker builds a small stage with blocks and mobs, and walks around as another player. The script plays through the list from the README,
says in the chat what worked, and takes pictures. **Look at them**: only a person sees that a block is the wrong one.
