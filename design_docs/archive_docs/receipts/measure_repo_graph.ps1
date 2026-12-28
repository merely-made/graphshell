param(
    [string]$ReposRoot = 'C:\Users\mark_\Code\repos',
    [string]$GitRef = 'origin/main',
    [ValidateSet('baseline', 'claims', 'steps', 'literal-steps', 'patches', 'single-consumers',
                 'review', 'resident', 'omissions', 'cuts', 'consumers', 'first-stretch', 'gate')]
    [string]$Mode = 'baseline',
    [ValidateSet('optimal', 'proposed')]
    [string]$Order = 'optimal',
    [ValidateSet('leave', 'inker', 'murm')]
    [string]$ErrandTarget = 'leave',
    [ValidateSet('split', 'mere', 'armillary', 'sites')]
    [string]$Resident = 'split',
    [ValidateSet('wgpu-cue', 'netrender')]
    [string]$ContractHome = 'wgpu-cue',
    [ValidateSet('mere', 'inker')]
    [string]$FetchHome = 'mere',
    [ValidateSet('S1','S2','S3','S4a','S5a')]
    [string]$Gate,
    [switch]$MergeWgpu,
    [switch]$MoveEmblem,
    [ValidateSet('merge', 'cut-e2d', 'cut-d2e')]
    [string]$EideticDramatis = 'merge'
)
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

# One entry point on Windows and Unix. Use the workspace's Python (3.11+
# for tomllib), not a partial TOML grammar or cargo metadata/lock resolution.
$python = (Get-Command python3,python -CommandType Application -ErrorAction SilentlyContinue |
    Select-Object -First 1).Source
if (-not $Gate) { $gateName = '-' } else { $gateName = $Gate }
$options = @($ReposRoot, $GitRef, $Mode, $Order, $ErrandTarget, $EideticDramatis,
             $Resident, $ContractHome, $FetchHome, $gateName, [int]$MergeWgpu.IsPresent, [int]$MoveEmblem.IsPresent)
@'
from collections import Counter, defaultdict
from pathlib import Path, PurePosixPath
from typing import NamedTuple
import io
import posixpath
import re
import subprocess
import sys
import tomllib

root, ref, *options = sys.argv[1:]
mode, order, errand, identity, resident, home, readers, gate, bridges, faces = map(str.lower, options)
root = Path(root).resolve()
repos = {p.name: p for p in root.iterdir() if not p.name.startswith('.') and (p/'.git').exists()}
for fork in ('bole', 'didgeridoo', 'p2mere', 'vano'):
    path = root.parent/'crates'/fork
    if (path/'.git').exists():
        repos.setdefault(fork, path)

def git(repo, *args, data=None):
    return subprocess.run(['git', '-C', repos[repo], *args], input=data, stdout=subprocess.PIPE,
                          check=True).stdout

def read_manifests(repo):
    # Resolve once per checkout; cat-file consumes exactly the blobs listed.
    rows = []
    for row in git(repo, 'ls-tree', '-rz', ref).split(b'\0'):
        if not row:
            continue
        meta, raw = row.split(b'\t', 1)
        path = raw.decode()
        if path.split('/')[-1] != 'Cargo.toml' or re.search(r'(^|/)(vendor|patches)/|^support/name-claims/', path):
            continue
        rows.append((meta.split()[-1], repo+'/'+path))
    stream = io.BytesIO(git(repo, 'cat-file', '--batch', data=b''.join(sha+b'\n' for sha, _ in rows)))
    for sha, path in rows:
        blob, kind, size = stream.readline().split()
        if blob != sha or kind != b'blob':
            raise ValueError(path)
        yield path, tomllib.loads(stream.read(int(size)).decode('utf-8-sig'))
        stream.read(1)

manifests = {path: m for repo in sorted(repos) for path, m in read_manifests(repo)}
packages = defaultdict(list)
workspaces = {}
for path, m in manifests.items():
    if 'package' in m and m['package']['name'] != 'tests':
        packages[m['package']['name']].append(path)
    if 'workspace' in m:
        workspaces[posixpath.dirname(path)] = m['workspace'].get('dependencies', {})

def repo_of(path):
    return path.partition('/')[0]

def source(name, dep, base):
    if 'git' in dep:
        match = re.fullmatch(r'https?://github\.com/merely-made/([^/]+?)(?:\.git)?/?', dep['git'])
        if match:
            return {'mer3ly-net': 'mer3ly.net'}.get(match[1], match[1]), 'git'
        return None, None
    if 'path' in dep:
        target = posixpath.normpath(posixpath.join(base, dep['path'].replace('\\', '/')))
        return repo_of(target), 'path'
    if name in packages:
        return repo_of(packages[name][0]), 'registry-name'
    return None, None

class Edge(NamedTuple):
    src: str
    caller: str
    dst: str
    package: str
    kind: str
    path: str = ''
    alias: str = ''

edges, declarations = [], defaultdict(list)
for path, m in manifests.items():
    repo = repo_of(path)
    caller = m.get('package', {}).get('name')
    parent = posixpath.dirname(path)
    workspace = next((str(p) for p in PurePosixPath(path).parents if str(p) in workspaces), None)
    for scope, body in [('package', m), *m.get('target', {}).items(), ('workspace', m.get('workspace', {}))]:
        for table in ('dependencies', 'build-dependencies', 'dev-dependencies'):
            for alias, spec in body.get(table, {}).items():
                spec = spec if isinstance(spec, dict) else {}
                inherited = spec.get('workspace')
                shared = workspaces[workspace][alias] if inherited else {}
                dep = (shared if isinstance(shared, dict) else {}) | spec
                name = dep.get('package', alias)
                dst, via = source(name, dep, workspace if inherited else parent)
                if not dst:
                    continue
                label = 'workspace' if scope == 'workspace' else 'inherited' if inherited else via
                declarations[path].append((name, dst, label))
                if caller and scope != 'workspace':
                    kind = 'dev' if table == 'dev-dependencies' else 'optional' if dep.get('optional') else 'normal'
                    edges.append(Edge(repo, caller, dst, name, kind, path, alias))
    for registry, patches in m.get('patch', {}).items():
        for alias, dep in patches.items():
            name = dep.get('package', alias)
            dst, via = source(name, dep, parent)
            if dst:
                declarations[path].append((name, dst, 'patch '+registry))

filters = {'all (normal+optional+dev)': ('normal','optional','dev'),
           'non-dev (normal+optional)': ('normal','optional'), 'normal-only': ('normal',)}
all_kinds = next(iter(filters.values()))

def graph(items):
    result = defaultdict(lambda: defaultdict(set))
    for e in items:
        if e.src != e.dst:
            result[e.src, e.dst][e.kind].add(e.caller+'->'+e.package)
    return result

def loops(g, kinds=all_kinds):
    # Small repository graph: two nodes share an SCC iff each reaches the other.
    adj = defaultdict(set)
    for (a, b), rows in g.items():
        if any(k in rows for k in kinds):
            adj[a].add(b)
    def reachable(a):
        seen, todo = {a}, [a]
        while todo:
            for b in adj[todo.pop()] - seen:
                seen.add(b)
                todo.append(b)
        return seen
    reach = {a: reachable(a) for a in list(adj)}
    groups = {tuple(sorted(b for b in reach[a] if a in reach.get(b, ()))) for a in reach}
    return sorted((s for s in groups if len(s) > 1), key=lambda s: (len(s), s))

def detail(pair, rows, kinds=all_kinds):
    parts = [k+':['+', '.join(sorted(rows[k]))+']' for k in kinds if k in rows]
    if parts:
        print('      '+' -> '.join(pair)+' :: '+'; '.join(parts))

def report(title, g, verbose=False):
    counts = Counter(next(k for k in all_kinds if k in row) for row in g.values())
    print(f'=== {title} ===')
    print(f"Repo edges: total={len(g)} (normal={counts['normal']}, optional-only={counts['optional']}, dev-only={counts['dev']})")
    for label, kinds in filters.items():
        groups = loops(g, kinds)
        print(f'  Loops [{label}]: {len(groups)} SCC(s)')
        for group in groups:
            print(f"    SCC ({len(group)} repos): {', '.join(group)}")
            if verbose:
                for pair in sorted(g):
                    if set(pair) <= set(group):
                        detail(pair, g[pair], kinds)

def names(text):
    return set(text.split())

contracts = names('document-session-api genet-host-api source-splice')
stations = names('station-route station-custody signalman-messages')
apps = names('signalman signalman-desktop conversation-records signalman-authority-guest linkboy')
identity_pkgs = names('''castellan-client castellan custody-wire djinn-custodian dramatis-resident
                         dramatis gaz gazette sporran insigne notochord personae''')
views = names('''incipit incipit-graph incipit-session mere-cartography platen mere-view mere-overmap
                 graphshell-rdf-trail mere-cli mere-panel domain-store mere-curation''')
community = names('mere-moot capsule-library-guest community-list community-authority-guest')
fetch_group = names('mere-fetch mere-ipfs-reader smolweb-gateway friend-reads')
host_moves = names('mere mere-shacl pandect incipit incipit-graph incipit-session mere-cartography mere-overmap esp mere-gather')
cuts = names('''scenograph->mere-curation authority-host->incipit-graph graphshell-client-tests->incipit
                sheet-leaf->mere-cartography ux-events->incipit-graph''')
sites = names('gemot gemot-site gemot-site-host release-gateway')
pieces = {'mere-provider':'mere', 'resident-tests':'mere', 'site-provider':'gemot', 'djinn':'armillary',
          'compute-endpoint':'distillery', 'identity-policy':'dramatis', 'micron-carriage':'murm',
          'blob-custody':'eidetic', 'mere-host':'mere', 'flora-social-test':'gemot'}

# D1-D7: original (kind, package) -> one or more synthetic crate nodes.
assigned = defaultdict(set)
def bind(part, normal='', optional='', dev=''):
    for kind, text in zip(all_kinds, (normal, optional, dev)):
        for pkg in names(text):
            assigned[kind, pkg].add(part)

bind('mere-provider', '''
    apparatus-core armillary djinn ostiary peer-facts cambium-dialog distillery mere-mesh
    castellan-client custody-wire dramatis dramatis-resident gaz insigne notochord personae sporran
    eidetic muniment periplus stickleback gemini-protocol authority-host chirograph friend-reads
    graphshell-door graphshell-endpoint graphshell-host incipit incipit-graph incipit-session
    mere-overmap mere-registry smolweb-gateway mere-pageload catchment mere mere-checkout mere-facts
    mere-projects mere-records pandect mere-transport murm-holder murm-resolve murm-sync
    p2mere-core p2mere-store sceno scenograph scenotime''',
    optional='castellan djinn-custodian mere-ontology murm-webrtc')
bind('site-provider', '''
    gemot-site gemot-site-host release-gateway gemini-protocol murm-holder murm-resolve murm-sync
    mere-transport stickleback muniment personae dramatis-resident castellan-client
    chirograph graphshell-endpoint graphshell-host ostiary sceno scenotime''',
    optional='gemot errand scroll-protocol murm-tor')
bind('compute-endpoint', 'mere-mesh notochord personae mere-transport')
bind('identity-policy', 'dramatis-resident dramatis personae', optional='castellan')
bind('micron-carriage', optional='retinue')
bind('djinn', 'armillary ostiary peer-facts')
bind('resident-tests', dev='''
    mere-resident mere-mesh esp castellan authority-host djinn-testkit insigne djinn-custodian
    graphshell-client mere-overmap graphshell-endpoint graphshell-door djinn ostiary castellan-client
    mere-view p2mere-core stickleback scenotime''')

def check_inventory():
    rows = [e for e in edges if e.caller == 'mere-resident']
    actual = Counter((e.kind, e.package) for e in rows)
    expected = Counter(assigned.keys())
    if actual != expected:
        raise SystemExit(f'Reconcile P5 (include crates/p2mere): missing={expected-actual}, new={actual-expected}')
    return rows

def piece(part, target, kind='normal'):
    dest = pieces.get(target)
    if not dest:
        dest = repo_of(packages[target][0])
    return Edge(pieces[part], part, dest, target, kind)

def project(steps, placement, restore):
    host = 'S7' in steps
    legacy = 'legacy' in steps
    split = host and not legacy and placement == 'split'
    sites_only = host and not legacy and placement == 'sites'
    if split or sites_only:
        check_inventory()
    for e in edges:
        pair = e.caller+'->'+e.package
        if 'S2' in steps:
            if identity == 'cut-e2d' and (e.src, e.dst) == ('eidetic','dramatis'):
                continue
            if identity == 'cut-d2e' and (e.src, e.dst) == ('dramatis','eidetic'):
                continue
        if 'S5b' in steps and pair == 'pictograph->genet-livery':
            continue
        if 'S6f' in steps and e.caller == 'distillery' and e.kind == 'dev' and e.package in ('gemot','mien','mooting'):
            if not legacy:
                yield piece('flora-social-test', e.package, 'dev')
            continue
        if 'S8b' in steps and e.caller == 'uxtree' and e.package in ('inker','nematic'):
            continue
        if 'S9' in steps and errand == 'inker' and 'literal' not in steps and pair == 'mere-gather->mere-transport' and e.kind == 'dev':
            continue
        if host and pair != restore:
            if pair in cuts:
                continue
            if e.caller == 'graphshell-host' and e.package in host_moves:
                yield e._replace(src='mere', caller='mere-host')
                continue
        if host and legacy:
            if pair in ('mere-fetch->pandect','mere-fetch->mere-transport','smolweb-gateway->retinue'):
                continue
            if e.caller == 'mere-resident' and e.package in sites | names('distillery mere-mesh esp retinue cambium-dialog mere-pageload'):
                continue
        if split and e.caller == 'mere-resident':
            for part in assigned[e.kind, e.package]:
                target = 'mere-provider' if e.package == 'mere-resident' else e.package
                yield Edge(pieces[part], part, pieces.get(target, e.dst), target, e.kind)
            continue
        if split and e.package == 'mere-resident':
            yield e._replace(dst='mere', package='mere-provider')
            continue
        if sites_only and e.caller == 'mere-resident':
            # Necessity control: share site inputs, remove only the four reverse edges.
            if 'site-provider' in assigned[e.kind, e.package] or e.package == 'retinue':
                yield e._replace(src='gemot', caller='site-provider')
            if e.package in sites:
                continue
        yield e
    if 'S6f' in steps and not legacy:
        for pkg in ('distillery','esp','eidetic','personae'):
            yield piece('flora-social-test', pkg, 'dev')
    if host:
        yield piece('mere-host', 'graphshell-host')
        yield piece('mere-host', 'cambium', 'optional')
    if split:
        for pkg in ('mere-host','blob-custody','identity-policy','compute-endpoint'):
            yield piece('mere-provider', pkg)
        yield piece('site-provider', 'micron-carriage', 'optional')
        if restore and restore not in cuts and not restore.startswith('graphshell-host->'):
            part, target = restore.split('->')
            if target == 'cambium-dialog':  # explicit Git source under support/patches
                yield Edge(pieces[part], part, 'cambium', target, 'normal')
            else:
                yield piece(part, target)

def scenario(steps, placement=resident, contract=home, fetch=readers, restore=''):
    moves, merges = {}, {}
    def move(pkgs, dest):
        for pkg in pkgs:
            if not packages.get(pkg):
                raise SystemExit('Missing package: '+pkg)
            moves[pkg] = dest

    if 'S1' in steps:
        move(['dramatis-surface'], 'graphshell')
    if 'S2' in steps and identity == 'merge':
        merges['dramatis'] = 'eidetic'
    if 'apps' in steps or 'S3' in steps:
        move(apps, 'signalman')
    if 'S3' in steps:
        move(stations, 'signalman')
    if 'S4a' in steps:
        move(contracts, contract)
    if 'proof' in steps:
        move(['cue-execution-proof'], 'genet')
    if 'S4b' in steps:
        merges.update(dict.fromkeys(['wgpu-graft','wgpu-scry','wgpu-weld','wgpu-cue'], 'wgpu-bridges'))
    if 'S5a' in steps:
        move(['tinct'], 'netrender')
    if 'S5b' in steps:
        merges['emblem'] = 'netrender'
    if 'S6a' in steps:
        move(['mere-athanor'], 'turnstone')
    if 'S7' in steps:
        move(views, 'mere')
        move(['djinn-testkit'], 'armillary')
        move(['release-gateway'], 'gemot')
        move(community, 'gemot' if 'legacy' in steps else 'turnstone')
        move(fetch_group, 'inker' if 'legacy' in steps else fetch)
        if placement != 'split' or 'legacy' in steps:
            move(['mere-resident'], 'mere' if 'legacy' in steps or placement == 'sites' else placement)
    if 'S8a' in steps:
        move(['script-didge'], 'cambium')
    if 'S9' in steps and errand != 'leave':
        merges['errand'] = errand
    if 'S10a' in steps:
        merges['graphshell'] = 'cambium'
    if 'S10b' in steps:
        merges['scenograph'] = 'cambium'
    if 'S11' in steps:
        merges['seiche'] = 'scenograph' if 'legacy' in steps else 'cambium'

    def owner(repo, pkg):
        repo = moves.get(pkg, repo)
        while repo in merges:
            repo = merges[repo]
        return repo
    return graph(e._replace(src=owner(e.src, e.caller), dst=owner(e.dst, e.package))
                 for e in project(steps, placement, restore))

first = ['S1','S2','S3','S4a','proof','S5a']
minimal = first + ['S6a','S6f','S7','S8a','S10a']
joint = minimal + ['S4b','S8b','S10b']

def check_gate():
    # Real inputs only. Synthetic projections must never satisfy a cutover.
    rules = {
        's1': ({'dramatis-surface':'graphshell'}, r'dramatis->(graphshell|scenograph|cambium)'),
        's2': (dict.fromkeys(identity_pkgs, 'eidetic'), r'dramatis->.*|.*->dramatis|eidetic->(graphshell|scenograph|cambium)'),
        's3': (dict.fromkeys(apps | stations, 'signalman'), r'retinue->.*'),
        's4a': (dict.fromkeys(contracts, home) | {'cue-execution-proof':'genet'}, r'(wgpu-cue|netrender)->genet'),
        's5a': ({'tinct':'netrender'}, r'netrender->(genet|graphshell|cambium)'),
    }
    if gate not in rules:
        raise SystemExit('Choose -Gate S1, S2, S3, S4a or S5a')
    expected, forbidden = rules[gate]
    bad = [pair for a,b in graph(edges) if re.fullmatch(forbidden, pair := a+'->'+b)]
    for pkg, target in expected.items():
        if [repo_of(path) for path in packages[pkg]] != [target]:
            bad.append(f'{pkg} needs one home in {target}')
    for path, entries in declarations.items():
        for pkg, dst, label in entries:
            if pkg in expected and dst != expected[pkg]:
                bad.append(f'{path}: {label} still takes {pkg} from {dst}')
    if bad:
        raise SystemExit(f'{gate} failed on {ref}: '+ '; '.join(sorted(set(bad))))
    print(f'{gate} manifest gate passed on {ref} (check resolved sources and builds separately)')

def inventory():
    rows = check_inventory()
    external = [e for e in rows if e.src != e.dst]
    print(f'Entries={len(rows)}; non-self={sum(e.package != e.caller for e in rows)}; '
          f'external={len(external)} across {len({e.dst for e in external})} repos')
    for e in rows:
        parts = ', '.join(p+'@'+pieces[p] for p in sorted(assigned[e.kind, e.package]))
        print(f'{e.kind}/{e.package} ({e.alias}, {e.dst}) => {parts}')
    for e in edges:
        pair = e.caller+'->'+e.package
        if pair in cuts or (e.caller == 'graphshell-host' and e.package in host_moves):
            print(f'Host: {pair} ({e.kind})')
        if e.package == 'mere-resident':
            print(f'Caller: {e.path} ({e.kind})')

def sequence():
    stages = {s:[s] for s in ('S1','S2','S3','S4a','S5a')}
    stages['S4a'].append('proof')
    if mode == 'steps':
        if bridges == '1':
            stages['S4b'] = ['S4b']
        if faces == '1':
            stages['S5b'] = ['S5b']
        stages['S6'] = ['S6a','S6f']
        for step in ('S7','S8a','S8b','S9','S10a','S10b','S11'):
            stages[step] = [step]
    done = []
    print(f'Scenario: contracts={home} resident={resident} fetch={readers} S2={identity} S9={errand}')
    for step, parts in stages.items():
        done.extend(parts)
        conditional = 'S6a' in done or 'S5b' in done or identity != 'merge'
        report(step+(' (conditional)' if conditional else ' (manifest moves)'), scenario(done))

def historical():
    # Retain the old proposed-order comparison, never use its drops for review.
    literal = mode == 'literal-steps'
    done = ['legacy','literal'] if literal else ['legacy']
    def stage(label, *parts):
        done.extend(parts)
        report('Historical, conditional: '+label, scenario(done, contract='netrender'))
    stage('1. Surface', 'S1')
    stage('2. Identity', 'S2')
    if not literal:
        done.extend(['S4a','proof'])
    stage('3. Bridges', 'S4b')
    stage('4. Emblem', 'S5b')
    stage('5. Seiche', 'S11')
    stage('6. Errand', 'S9')
    if not literal:
        done.extend(['S6a','S6f'])
    stage('7. Distillery')
    if not literal:
        stage('8a. Signalman', 'S3')
    stage('8b. Assumed host cuts', 'S7')
    if not literal:
        stage('8c. Inker', 'S5a','S8a','S8b')
    stage('8. Cambium', 'S10a','S10b')

if mode == 'baseline':
    g = graph(edges)
    report(f'Measured baseline ({ref})', g, True)
    print('=== All repo-to-repo edges ===')
    for pair in sorted(g):
        detail(pair, g[pair])
elif mode == 'patches':
    for path in sorted(declarations):
        for pkg, dst, label in sorted(declarations[path]):
            if label.startswith('patch '):
                print(f'{path}: {label}: {pkg} -> {dst}')
elif mode == 'single-consumers':
    inbound = defaultdict(set)
    for e in edges:
        if e.caller != e.package:
            inbound[e.package].add(e.src+'::'+e.caller)
    for pkg in sorted(packages):
        path = packages[pkg][0]
        if re.search(r'/(ports|apps|testing|probes|examples|guest|fixtures|support)/', path):
            continue
        if len(inbound[pkg]) < 2:
            print(f"{pkg} ({path}) -> used by: {', '.join(inbound[pkg]) or 'NONE'}")
elif mode == 'consumers':
    groups = {'S1':{'dramatis-surface'}, 'S2':identity_pkgs, 'S3':apps|stations,
              'S4a':contracts|{'cue-execution-proof'}, 'S5a':{'tinct'}}
    for path, entries in sorted(declarations.items()):
        hits = set()
        for pkg, dst, label in entries:
            for step, group in groups.items():
                if pkg in group or (step == 'S3' and dst == 'retinue' and manifests[path].get('package',{}).get('name') in group):
                    hits.add(f'{step}/{pkg}:{label}->{dst}')
        if hits:
            print(path+' : '+', '.join(sorted(hits)))
elif mode == 'claims':
    report('Surface moved to Graphshell', scenario(['S1']))
    for target in ('netrender','wgpu-cue','inker','cambium'):
        report('Contracts only -> '+target, scenario(['S4a'], contract=target))
    report('Contracts and proof', scenario(['S4a','proof']))
    for step in ('apps','S3'):
        g = scenario([step])
        outgoing = sorted(pair for pair in g if pair[0] == 'retinue')
        print(f'Retinue outgoing after {step}: {len(outgoing)}')
        for pair in outgoing:
            detail(pair, g[pair])
elif mode == 'resident':
    inventory()
elif mode == 'gate':
    check_gate()
elif mode == 'review':
    report(f'Measured baseline ({ref})', graph(edges))
    report('First stretch only (manifest moves under S2 merge)', scenario(first))
    for placement in ('split','mere','armillary','sites'):
        report(f'Conditional S10: recommendations together; resident={placement}, home={home}, fetch={readers}',
               scenario(joint, placement))
    for target in ('netrender','wgpu-cue'):
        report('Conditional S10: joint comparison; contracts='+target, scenario(joint, 'split', target))
        report('Conditional S10: required cuts only; contracts='+target, scenario(minimal, 'split', target))
    report('Conditional S10: Inker with hooks intact', scenario(joint, 'split', fetch='inker'))
elif mode == 'omissions':
    report('Conditional: required cuts only', scenario(minimal))
    for step in minimal:
        report('Conditional: omit '+step, scenario(set(minimal)-{step}))
    report('Conditional: joint plus S11 (after S10b)', scenario(joint+['S11']))
    for step in ('S4b','S5b','S8b','S9','S10b','S11'):
        report('Conditional: required cuts plus '+step, scenario(minimal+[step]))
elif mode == 'cuts':
    controls = cuts | {'graphshell-host->'+pkg for pkg in host_moves} | names('''
        mere-provider->gemot mere-provider->gemot-site mere-provider->gemot-site-host
        mere-provider->release-gateway identity-policy->cambium-dialog blob-custody->mere-transport
        blob-custody->mere-provider compute-endpoint->mere-provider micron-carriage->site-provider
        djinn->mere-provider djinn->graphshell-door djinn->graphshell-host djinn->chirograph
        djinn->castellan-client djinn->mere-registry''')
    for pair in sorted(controls):
        groups = loops(scenario(joint, 'split', restore=pair))
        print(f"Conditional restore {pair} : {len(groups)} loop(s) {'; '.join(','.join(g) for g in groups)}")
elif mode == 'first-stretch' or (mode == 'steps' and order == 'optimal'):
    sequence()
else:
    historical()
'@ | & $python -B - @options
if ($LASTEXITCODE) { throw "Repository graph $Mode failed (exit $LASTEXITCODE)" }
