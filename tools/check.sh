#!/bin/bash
# The list every version has to pass, for tools/play.sh: it plays with a real client next to `examples/walker.rs` and takes pictures.
#     OUT=FOLDER MC=... tools/play.sh VERSION HOST:PORT FOLDER/last.png tools/check.sh
# Which parts to do can be given: PARTS="blocks mobs".
mkdir -p "$OUT"
key() { xdotool key "$1"; sleep "${2:-0.4}"; }
say() { key slash 0.7; xdotool type --delay 15 "$1"; sleep 0.2; key Return 0.8; }
shot() { import -window root -resize 854x480 "$OUT/$1.png"; }
go() { say "tp @s $1"; sleep "${2:-2}"; }
part() { [ -z "$PARTS" ] || [[ " $PARTS " == *" $1 "* ]]; }
sleep "${START:-6}"; key Escape; key Escape 1
say "gamemode creative"; say "clear @s"
if part blocks; then go "8.5 201 15 180 3" 4; shot blocks; go "8.5 201 11 180 25"; shot plants; go "23.5 201 12 180 15"; shot stations; fi
if part mobs; then go "8.5 201 20 0 8" 3; shot mobs; fi
if part break; then
    go "5.5 201 20.5 0 40"; say "setblock 5 201 21 poplar_planks"; say "gamemode survival"; say "give @s diamond_axe"; key 1
    xdotool mousedown 1; sleep 3; xdotool mouseup 1; sleep 1.5; shot break_survival
    say "execute if block 5 201 21 air run say digging works"
    say "clear @s"; say "give @s poplar_planks 5"; key 1; xdotool click 3; sleep 1; shot place_survival
    say "execute if block 5 201 21 poplar_planks run say placing works"; say "gamemode creative"; xdotool click 1; sleep 0.7
    say "execute if block 5 201 21 air run say breaking works"
fi
if part chat; then
    key t 0.8; xdotool type --delay 15 "hello from an old client"; key Return 1
    key slash 0.8; xdotool type --delay 15 "gamem"; sleep 1; shot complete1; key Tab 0.3; xdotool type " "; sleep 1; shot complete2; key ctrl+a; key BackSpace; key Escape
fi
# windows are three times their size on a screen of 1280x720
click() { xdotool mousemove "$1" "$2"; sleep 0.25; xdotool click "${3:-1}"; sleep 0.5; }
shift_click() { xdotool mousemove "$1" "$2"; sleep 0.25; xdotool keydown shift; sleep 0.1; xdotool click 1; sleep 0.2; xdotool keyup shift; sleep 0.6; }
if part chest; then
    go "20.5 201 10.2 180 40"; say "clear @s"; say "item replace block 20 201 8 container.0 with diamond 5"; xdotool click 3; sleep 1.5; shot chest1
    shift_click 424 186; shot chest2; key Escape
    say "execute if items entity @s container.* diamond unless items block 20 201 8 container.0 * run say chest works"
fi
if part craft; then
    go "22.5 201 10.2 180 40"; say "clear @s"; say "give @s oak_log 4"; xdotool click 3; sleep 1.5
    click 424 561; click 490 186; shot craft1; shift_click 772 240; shot craft2; key Escape
    say "execute if items entity @s container.* oak_planks run say crafting works"
fi
if part creative; then
    say "gamemode creative"; say "clear @s"; say "give @s poplar_planks[custom_data={a:1},custom_name=\"new\"] 3"; key e 1.5; shot creative1
    click 398 516; click 452 516; click 398 234; click 506 516; shot creative2; key Escape
    say "execute if items entity @s hotbar.1 poplar_planks[custom_data={a:1}] unless items entity @s hotbar.0 * run say moving works"
    say "execute if items entity @s hotbar.2 * run say creative works"
fi
if part entities; then
    go "2.5 201 20.5 0 30"; say "gamemode survival"; say "summon pig 2.5 201 22.5 {NoAI:1b,Health:1f,Tags:[\"victim\"]}"; sleep 0.5; xdotool click 1; sleep 1.5
    say "execute unless entity @e[type=pig,tag=victim] run say hitting works"
    say "summon minecart 2.5 201 22.5 {Tags:[\"seat\"]}"; sleep 0.5; xdotool click 3; sleep 1; shot riding
    say "execute as @e[tag=seat] on passengers run say riding works"; xdotool keydown shift; sleep 0.7; xdotool keyup shift; say "kill @e[tag=seat]"; say "gamemode creative"
fi
if part nether; then
    say "execute in the_nether run tp @s 0 100 0 0 20"; sleep 5; say "fill ~-8 ~ ~-8 ~8 ~6 ~14 air"; say "fill ~-8 ~-1 ~-8 ~8 ~-1 ~14 netherrack"
    say "effect give @s night_vision 20"; say "summon piglin ~2 ~ ~6 {NoAI:1b}"; say "setblock ~-2 ~ ~6 soul_campfire"; sleep 2; shot nether
    say "execute in overworld run tp @s 8.5 201 20 0 5"; sleep 5; shot back
fi
if part walk; then
    go "8.5 201 14.5 0 0"; say "gamemode survival"; xdotool keydown w; sleep 1.5; xdotool key space; sleep 0.8; xdotool keyup w; sleep 0.5; shot walked
    say "execute at @s positioned 8.5 201 17 if entity @s[distance=..1.5] run say did not move"; say "tp @s ~ ~ ~"; say "gamemode creative"
fi
if part death; then say "gamemode survival"; say "kill @s"; sleep 2.5; shot dead; click 640 424; sleep 4; shot respawned; say "gamemode creative"; say "tp @s 8.5 201 20"; fi
