#!/usr/bin/env python3
"""Turns what tools/fetch.py downloaded into the small tables in data/: names in the order of their numbers, nothing else.

    tools/extract.py FOLDER VERSION...

Give the versions from the newest to the oldest. The first one is written completely (it must be the version of the server), each
other one as the difference to the one before. The format:

    key a b c           a list. Its position is the number.
    key 0-5 x 7-9       numbers mean "the same as in the newer version": 0 to 5, then x, then 7 to 9. A name that is itself a
                        number has a ' in front.
    -key                this version doesn't have the list

Keys are `registry/block` (numbers fixed by the game), `synced/dimension_type` (the server tells the numbers), `packets/play_s2c`,
`state/<properties>/<default>` (the blocks with these properties), `class/Entity` (the class above it, then its metadata),
`entities`, `stack/16` (items that stack to 16), `tag/...` (tags the newer version no longer has) and `keys` (names of texts).
"""
import json, os, re, subprocess, sys, zipfile

JAVA = os.environ.get('JAVA', '/usr/lib/jvm/java-25-openjdk-amd64/bin/java')
HERE = os.path.dirname(os.path.abspath(__file__))
REGISTRIES = '''block item entity_type block_entity_type menu mob_effect potion sound_event particle_type data_component_type attribute fluid game_event
data_component_predicate_type custom_stat stat_type villager_type villager_profession recipe_book_category slot_display recipe_display
number_format_type consume_effect_type position_source_type map_decoration_type command_argument_type command_suggestion_type
debug_subscription point_of_interest_type decorated_pot_pattern game_rule cat_variant frog_variant instrument armor_material recipe_serializer
item_sub_predicate_type block_transformer dialog_type dialog_body_type input_control_type dialog_action_type test_instance_type
test_environment_definition_type'''.split()
TEXTS = re.compile(r'^(block|item|entity|effect|enchantment|death|commands|container|argument|attribute|biome|filled_map|painting|jukebox_song|'
                   r'trim_\w+|upgrade|gamerule|advancements?|stat|stat_type|instrument|multiplayer|chat|build|sleep|event|parsing|permissions|itemGroup)\.')


def name(s):
    return s.removeprefix("minecraft:").removeprefix("brigadier:")


def ordered(entries):
    return [name(k) for k, v in sorted(entries.items(), key=lambda e: e[1]['protocol_id'])]


def tags(folder):
    """Every tag with everything in it."""
    raw = {}
    for root, _, files in os.walk(folder):
        for f in files:
            p = os.path.relpath(os.path.join(root, f), folder)[:-5]
            raw[p] = json.load(open(os.path.join(root, f)))['values']

    def entries(kind, tag, seen):
        if tag in seen:
            return []
        out = []
        for v in raw.get(f'{kind}/{tag}', []):
            v = v['id'] if isinstance(v, dict) else v
            out += entries(kind, name(v[1:]), seen | {tag}) if v[0] == '#' else [name(v)]
        return list(dict.fromkeys(out))
    out = {}
    for p in raw:
        kind, tag = (p.split('/', 2)[0] + '/' + p.split('/', 2)[1], p.split('/', 2)[2]) if p.startswith('worldgen/') else p.split('/', 1)
        out[f'tag/{kind}:{tag}'] = entries(kind, tag, frozenset())
    return out


def read(folder, version):
    d = f'{folder}/{version}'
    info = json.load(zipfile.ZipFile(f'{d}/client.jar').open('version.json'))
    lang = json.load(zipfile.ZipFile(f'{d}/client.jar').open('assets/minecraft/lang/en_us.json'))
    out = {'protocol': [str(info['protocol_version'])]}
    for k, v in json.load(open(f'{d}/gen/reports/registries.json')).items():
        if name(k) in REGISTRIES:
            out['registry/' + name(k)] = ordered(v['entries'])
    for state, sides in json.load(open(f'{d}/gen/reports/packets.json')).items():
        for side, p in sides.items():
            out[f"packets/{state}_{'s2c' if side == 'clientbound' else 'c2s'}"] = ordered(p)
    next_state = 0
    blocks = json.load(open(f'{d}/gen/reports/blocks.json'))
    for b in out['registry/block']:
        b = blocks['minecraft:' + b]
        assert b['states'][0]['id'] == next_state, 'blocks are numbered in another way'
        next_state += len(b['states'])
    for k in out['registry/block']:
        b = blocks['minecraft:' + k]
        if 'properties' in b:
            default = next(i for i, s in enumerate(b['states']) if s.get('default'))
            shape = ','.join(f"{p}={'|'.join(v)}" for p, v in b['properties'].items())
            out.setdefault(f'state/{shape}/{default}', []).append(k)
    items = {}
    if os.path.exists(f'{d}/gen/reports/items.json'):
        items = {name(k): v['components'] for k, v in json.load(open(f'{d}/gen/reports/items.json')).items()}
    else:
        c = f'{d}/gen/reports/minecraft/components/item'
        for f in os.listdir(c):
            items[f[:-5]] = json.load(open(f'{c}/{f}'))['components']
    for i in out['registry/item']:
        n = items[i].get('minecraft:max_stack_size', 64)
        if n != 64:
            out.setdefault(f'stack/{n}', []).append(i)
    env = {k: v for k, v in os.environ.items() if k not in ('JAVA_TOOL_OPTIONS', '_JAVA_OPTIONS')}
    r = subprocess.run([JAVA, '-cp', f"{os.path.abspath(d)}/named.jar:{open(f'{d}/cp.txt').read()}", f'{HERE}/Extract.java'],
                       cwd=d, env=env, capture_output=True, text=True)
    for l in r.stdout.splitlines():
        m = re.match(r'(synced|registry/serializer|entities|class/\w+): (.*)', l)
        if m:
            out[m[1]] = m[2].split()
    if 'entities' not in out:
        raise SystemExit(r.stdout[-1500:] + r.stderr[-3000:])
    for k in out['synced']:
        found = []
        base = f'{d}/gen/data/minecraft/{k}'
        for root, _, files in os.walk(base):
            found += [os.path.relpath(os.path.join(root, f), base)[:-5] for f in files if f.endswith('.json')]
        out['synced/' + k] = sorted(found)
    kinds = {k.split('/', 1)[1] for k in out if k.startswith(('registry/', 'synced/'))}
    out.update({k: v for k, v in tags(f'{d}/gen/data/minecraft/tags').items() if k[4:].split(':')[0] in kinds})
    out['keys'] = sorted(k for k in lang if TEXTS.match(k) and ' ' not in k)
    subprocess.run(['rm', '-rf', f'{d}/logs'])
    return out


def quoted(e):
    return "'" + e if re.fullmatch(r"'.*|\d+(-\d+)?", e) else e


def difference(new, old):
    at = {e: i for i, e in enumerate(new)}
    out, i = [], 0
    while i < len(old):
        a = at.get(old[i])
        if a is None:
            out.append(quoted(old[i]))
            i += 1
            continue
        n = 1
        while i + n < len(old) and at.get(old[i + n]) == a + n:
            n += 1
        out.append(f'{a}-{a + n - 1}' if n > 1 else str(a))
        i += n
    return out


def main():
    folder, versions = sys.argv[1], sys.argv[2:]
    os.makedirs(f'{HERE}/../data', exist_ok=True)
    newer = None
    for v in versions:
        now = read(folder, v)
        lines = []
        for k, e in now.items():
            if k.startswith('tag/'):
                if newer and k not in newer and e:
                    lines.append(' '.join([k, *map(quoted, e)]))
            elif newer is None:
                lines.append(' '.join([k, *map(quoted, e)]))
            elif newer.get(k) != e:
                lines.append(' '.join([k, *(difference(newer[k], e) if k in newer else map(quoted, e))]))
        lines += ['-' + k for k in newer or [] if k not in now and not k.startswith('tag/')]
        with open(f'{HERE}/../data/{v}.txt', 'w') as o:
            o.write('\n'.join(lines) + '\n')
        print(v, len(lines), 'lines', flush=True)
        newer = now


if __name__ == '__main__':
    main()
