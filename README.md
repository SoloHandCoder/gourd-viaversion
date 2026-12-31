<p align="center"><img src="docs/images/gourd.svg" width="96" height="96" alt="The Gourd logo: an orange bottle gourd"></p>

<h1 align="center">ViaVersion for Gourd</h1>

<p align="center">Players with older versions of Minecraft can join your <a href="https://github.com/SoloHandCoder/gourd">Gourd</a> server.<br>They need nothing but their normal game.</p>

<p align="center">
  <a href="https://github.com/SoloHandCoder/gourd-viaversion/releases/latest"><img src="https://img.shields.io/github/v/release/SoloHandCoder/gourd-viaversion?label=version&color=d2691e" alt="Newest version"></a>
  <img src="https://img.shields.io/badge/Minecraft-1.21_to_26.4.1-3f7d2c" alt="Minecraft 1.21 to 26.4.1">
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-555555" alt="License: MIT"></a>
</p>

<p align="center"><a href="https://github.com/SoloHandCoder/gourd-viaversion/releases/latest"><b>Download</b></a> · <a href="#install">Install</a> · <a href="#what-older-versions-see">What older versions see</a> · <a href="#what-was-tested">What was tested</a></p>

| 26.4.1 | The same place in 1.21.8 |
|---|---|
| ![A forest with red and orange poplars](docs/images/seen-by-26.4.1.png) | ![The same forest with green trees and white trunks](docs/images/seen-by-1.21.8.png) |

<p align="center"><sub>1.21.8 doesn't know poplars, so it gets similar trees that it knows. For the server they are still poplars.</sub></p>

**These versions can join:** 26.4.1, 26.4, 26.3, 26.2, 26.1 to 26.1.2, and everything from 1.21 to 1.21.11.

## Install

**With the launcher** (Gourd 0.2.0 or newer): open **Plugins**, then **Discover plugins**, and click **Install** next to ViaVersion. Done.

**By hand:**

1. Download `gourd_viaversion.wasm` from the [release page](https://github.com/SoloHandCoder/gourd-viaversion/releases/latest) and put it into the folder `plugins` of your server.
2. Add these lines at the end of `gourd.toml`:

   ```toml
   [plugins."ViaVersion"]
   translate = true
   ```

3. Restart the server. The log says `Loaded plugin ViaVersion`.

`translate = true` allows the plugin to read and change what goes between the server and players with other versions. It can't see players with 26.4.1.

## Try it

1. In the Minecraft launcher, choose *Installations*, *New installation*, and a version such as 1.21.8.
2. Start it and add your server as always. The server list shows it like any other server.
3. Join. There is nothing to set up, and there are no commands.

Someone with a version that isn't supported sees which ones fit, in the server list and when joining:

> Your version of Minecraft is too old for this server. You can join with: 26.4.1, 26.4, 26.3, ...

## What older versions see

- **Blocks, items and mobs that they don't know look like similar ones.** Poplar planks look like birch planks, for example. For the server they are still what they are: an item keeps its name and everything else, also if the player moves it, puts it into a chest or uses the creative menu.
- They can't get new things from their creative menu, because it only has what their version knows. `/give` works for everything.
- New sounds and particles are replaced or left out, and so are new screens.
- Commands work completely, with completion.

The replacements are lines like `replace block poplar_* -> birch_*` in [`protocols`](protocols). Change them if you like others, and build again.

## What doesn't work

- 1.20.6 and older. Up to 1.20.4 items were stored in a completely different way.
- Newer versions than 26.4.1: there are none yet. One can be added in the same way; [docs/ADDING_A_VERSION.md](docs/ADDING_A_VERSION.md) explains how.
- Experience orbs all have the smallest size before 1.21.5. The experience is right.
- In 1.21 and 1.21.1, recipes whose result depends on what is put in, such as dyed armor, aren't in the recipe book. They can be crafted.

## What was tested

Every version was tried with the **real game** from Mojang, on a server with `online_mode = false`: joining, building, chat, commands, inventories, the creative menu, mobs, the Nether and dying.

**Not tested:** real accounts (`online_mode = true`) with older versions, because the tests have none. The server does this part itself, and the plugin only passes it on.

<details>
<summary><b>The whole table</b></summary>

| Players with | Tried with | Join, blocks | Break, place | Chat, commands | Inventory, chest, crafting | Creative menu | Mobs, players, riding | Nether | Death |
|---|---|---|---|---|---|---|---|---|---|
| 26.4 | 26.4 | ✔ | ✔ | ✔ | ✔ | ✔ | ✔ | ✔ | ✔ |
| 26.3 | 26.3 | ✔ | ✔ | ✔ | ✔ | ✔ | ✔ | ✔ | ✔ |
| 26.2 | 26.2 | ✔ | ✔ | ✔ | ✔ | ✔ | ✔ | ✔ | ✔ |
| 26.1, 26.1.1, 26.1.2 | 26.1.2 | ✔ | ✔ | ✔ | ✔ | ✔ | ✔ | ✔ | ✔ |
| 1.21.11 | 1.21.11 | ✔ | ✔ | ✔ | ✔ | ✔ | ✔ | ✔ | ✔ |
| 1.21.9, 1.21.10 | 1.21.10 | ✔ | ✔ | ✔ | ✔ | ✔ | ✔ | ✔ | ✔ |
| 1.21.7, 1.21.8 | 1.21.8 | ✔ | ✔ | ✔ | ✔ | ✔ | ✔ | ✔ | ✔ |
| 1.21.6 | 1.21.6 | ✔ | ✔ | ✔ | ✔ | ✔ | ✔ | ✔ | ✔ |
| 1.21.5 | 1.21.5 | ✔ | ✔ | ✔ | ✔ | ✔ | ✔ | ✔ | ✔ |
| 1.21.4 | 1.21.4 | ✔ | ✔ | ✔ | ✔ | ✔ | ✔ | ✔ | ✔ |
| 1.21.2, 1.21.3 | 1.21.3 | ✔ | ✔ | ✔ | ✔ | ✔ | ✔ | ✔ | ✔ |
| 1.21, 1.21.1 | 1.21.1 | ✔ | ✔ | ✔ | ✔ | ✔ | ✔ | ✔ | ✔ |

Versions in the same row speak exactly the same language to the server, so one of them was tried.

"Blocks" is a wall of new and changed blocks and plants, compared by eye. "Mobs" are 23 of them and another player who walks around. "Nether" is the way there and back.

A bot that speaks all versions also checks with every change that each block of a generated world, each item and each entity arrives, that items come back unchanged, and that broken packets end only the connection they came from.

</details>

## Is it safe?

The server checks players with older versions exactly like all others: how they move, what they may do and who they are. The plugin only translates; it never says yes for the server. An older game can't make up items: when the plugin replaces one, it remembers for whom, and accepts it back only from that player.

## How fast is it?

Joining with an older version and a view distance of 10 costs the server about 0.3 seconds of processor time, spread over all processors.

<details>
<summary><b>More numbers</b></summary>

Sending a chunk to a player with 26.4.1 costs the server about 0.2 ms of processor time, and to an older version about 0.7 ms, no matter how old. The time goes into changing the chunk (about 0.2 ms) and compressing it again. The first player with an older version waits a third of a second longer, because the tables are loaded then.

</details>

## For developers

`cargo test` runs all tests. [docs/ADDING_A_VERSION.md](docs/ADDING_A_VERSION.md) explains how everything works.

The tables in `data` hold names and numbers that a script gets from Mojang's own data generator. No files of the game are in this repository.

<details>
<summary><b>Build it yourself</b></summary>

You need [Rust](https://rustup.rs). The file `gourd_viaversion.wasm` is in `target/wasm32-unknown-unknown/release` afterwards:

```bash
rustup target add wasm32-unknown-unknown
cargo build --release --target wasm32-unknown-unknown
```

</details>

## More for Gourd

| Project | What it does |
|---|---|
| [Gourd](https://github.com/SoloHandCoder/gourd) | the Minecraft server itself, with its launcher |
| [Skript](https://github.com/SoloHandCoder/gourd-skript) | your own commands, menus and events in plain English |
| [Simple Voice Chat](https://github.com/SoloHandCoder/gourd-simple-voice-chat) | players hear who is near |
| [Geyser](https://github.com/SoloHandCoder/gourd-geyser) | Bedrock Edition can join, from phones, consoles and Windows |

## License

[MIT](LICENSE). The idea and the name come from [ViaVersion and ViaBackwards](https://github.com/ViaVersion) for Java servers. This is a new program and contains nothing of them.

Not an official Minecraft product, and not approved by or associated with Mojang or Microsoft.
