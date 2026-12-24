#!/usr/bin/env python3
"""Downloads versions of Minecraft from Mojang and prepares them for reading, for `extract.py` and for tests.

    tools/fetch.py FOLDER VERSION...

FOLDER must be outside of this repository: nothing in it may be committed. For each version it then has
    <version>/client.jar, server.jar   as Mojang offers them
    <version>/named.jar                the client with readable names (before 26.1 Mojang shipped the names separately)
    <version>/cp.txt                   the class path of the client
    <version>/gen/reports              what Mojang's own data generator says
    <version>/src                      the readable source of what matters here, with --source
    assets                             what the client shows, without most sounds, with --assets (for client.sh)
Needs Java 25 (JAVA=...). Remapping needs tiny-remapper, readable source vineflower; both are downloaded.
"""
import concurrent.futures as f, json, os, re, subprocess, sys, urllib.request, zipfile

JAVA = os.environ.get('JAVA', '/usr/lib/jvm/java-25-openjdk-amd64/bin/java')
REMAPPER = 'https://maven.fabricmc.net/net/fabricmc/tiny-remapper/0.11.2/tiny-remapper-0.11.2-fat.jar'
VINEFLOWER = 'https://repo1.maven.org/maven2/org/vineflower/vineflower/1.12.0/vineflower-1.12.0.jar'
MANIFEST = 'https://piston-meta.mojang.com/mc/game/version_manifest_v2.json'
PACKAGES = ['network', 'core', 'world/item', 'world/entity', 'world/level/block/entity', 'world/level/chunk', 'resources', 'client/multiplayer',
            'commands', 'advancements', 'stats', 'server/network', 'world/inventory', 'util', 'world/scores', 'world/waypoints', 'data/registries',
            'sounds', 'world/level/gameevent', 'world/level/block/state', 'tags', 'world/effect', 'server/dialog', 'server/packs/repository',
            'world/level/saveddata', 'world/level/dimension', 'world/level/biome', 'world/attribute', 'world/timeline', 'world/clock']


def get(url, path=None):
    if path and os.path.exists(path):
        return
    for i in range(5):
        try:
            d = urllib.request.urlopen(url, timeout=120).read()
            break
        except Exception as e:
            if i == 4:
                raise SystemExit(f'{url}: {e}')
    if not path:
        return d
    os.makedirs(os.path.dirname(path) or '.', exist_ok=True)
    with open(path + '.part', 'wb') as o:
        o.write(d)
    os.rename(path + '.part', path)


def java(*args, cwd='.'):
    env = {k: v for k, v in os.environ.items() if k not in ('JAVA_TOOL_OPTIONS', '_JAVA_OPTIONS')}
    r = subprocess.run([JAVA, *args], cwd=cwd, env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
    if r.returncode:
        raise SystemExit(r.stdout[-3000:])


def tiny(proguard, out):
    """Mojang's list of names, in the format of the remapper."""
    prim = {'void': 'V', 'int': 'I', 'long': 'J', 'float': 'F', 'double': 'D', 'boolean': 'Z', 'byte': 'B', 'short': 'S', 'char': 'C'}
    classes = {}
    for l in proguard.splitlines():
        if l and l[0] not in ' #':
            a, b = l.rstrip(':').split(' -> ')
            classes[a] = b.replace('.', '/')

    def desc(t):
        n = t.count('[]')
        t = t.replace('[]', '')
        return '[' * n + (prim.get(t) or 'L' + classes.get(t, t.replace('.', '/')) + ';')
    with open(out, 'w') as o:
        o.write('tiny\t2\t0\tofficial\tnamed\n')
        for l in proguard.splitlines():
            if not l or l.startswith('#') or l.strip().startswith('#'):
                continue
            if l[0] != ' ':
                a, b = l.rstrip(':').split(' -> ')
                o.write(f"c\t{classes[a]}\t{a.replace('.', '/')}\n")
                continue
            m = re.match(r'\s+(?:\d+:\d+:)?(\S+) ([^\s(]+)(?:\((.*)\))?(?::\d+)*(?::\d+)? -> (\S+)$', l)
            t, n, args, ob = m.groups()
            if args is None:
                o.write(f'\tf\t{desc(t)}\t{ob}\t{n}\n')
            elif not n.startswith('<'):
                o.write(f"\tm\t({''.join(desc(x) for x in args.split(',') if x)}){desc(t)}\t{ob}\t{n}\n")


def allowed(lib):
    ok = 'rules' not in lib or any(r['action'] == 'allow' and r.get('os', {}).get('name', 'linux') == 'linux' for r in lib['rules'])
    return ok and 'artifact' in lib['downloads'] and not re.search('arm64|aarch|x86.jar', lib['downloads']['artifact']['path'])


def version(root, url, name, source, assets):
    d = f'{root}/{name}'
    os.makedirs(d, exist_ok=True)
    get(url, f'{d}/version.json')
    v = json.load(open(f'{d}/version.json'))
    libs = [l['downloads']['artifact'] for l in v['libraries'] if allowed(l)]
    with f.ThreadPoolExecutor(12) as ex:
        list(ex.map(lambda a: get(a['url'], f"{root}/lib/{a['path']}"), libs))
    for side in ['client', 'server']:
        get(v['downloads'][side]['url'], f'{d}/{side}.jar')
    lib = [f"{root}/lib/{a['path']}" for a in libs]
    if 'client_mappings' not in v['downloads']:
        if not os.path.exists(f'{d}/named.jar'):
            os.link(f'{d}/client.jar', f'{d}/named.jar')
    elif not os.path.exists(f'{d}/named.jar'):
        get(REMAPPER, f'{root}/remapper.jar')
        tiny(get(v['downloads']['client_mappings']['url']).decode(), f'{d}/names.tiny')
        java('-Xmx2g', '-jar', f'{root}/remapper.jar', f'{d}/client.jar', f'{d}/named.part.jar', f'{d}/names.tiny', 'official', 'named',
             '--threads=2', *lib)
        os.rename(f'{d}/named.part.jar', f'{d}/named.jar')
        os.remove(f'{d}/names.tiny')
    with open(f'{d}/cp.txt', 'w') as o:
        o.write(':'.join(lib))
    if not os.path.exists(f'{d}/gen/reports/packets.json'):
        java('-Xmx2g', '-DbundlerMainClass=net.minecraft.data.Main', '-jar', 'server.jar', '--reports', '--server', '--output', 'gen', cwd=d)
        subprocess.run(['rm', '-rf', f'{d}/libraries', f'{d}/versions', f'{d}/logs', f'{d}/gen/.cache'])
    if source and not os.path.exists(f'{d}/src'):
        get(VINEFLOWER, f'{root}/vineflower.jar')
        with zipfile.ZipFile(f'{d}/named.jar') as z:
            some = [n for n in z.namelist() if any(n.startswith(f'net/minecraft/{p}') for p in PACKAGES) and n.endswith('.class')]
            z.extractall(f'{d}/classes', some)
        java('-Xmx3g', '-jar', f'{root}/vineflower.jar', '--silent', '--thread-count=2', f'--add-external={d}/named.jar', f'{d}/classes', f'{d}/src')
        subprocess.run(['rm', '-rf', f'{d}/classes'])
    if assets:
        i = v['assetIndex']
        get(i['url'], f"{root}/assets/indexes/{i['id']}.json")
        all = json.load(open(f"{root}/assets/indexes/{i['id']}.json"))['objects']
        hashes = {o['hash'] for n, o in all.items() if not n.endswith('.ogg')}
        with f.ThreadPoolExecutor(24) as ex:
            list(ex.map(lambda h: get(f'https://resources.download.minecraft.net/{h[:2]}/{h}', f'{root}/assets/objects/{h[:2]}/{h}'), hashes))
    print(name, 'is ready', flush=True)


def main():
    args = [a for a in sys.argv[1:] if not a.startswith('--')]
    root = os.path.abspath(args[0])
    os.makedirs(root, exist_ok=True)
    urls = {v['id']: v['url'] for v in json.loads(get(MANIFEST))['versions']}
    for name in args[1:]:
        version(root, urls[name], name, '--source' in sys.argv, '--assets' in sys.argv)


if __name__ == '__main__':
    main()
