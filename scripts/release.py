#!/usr/bin/env python3
"""The release archive: dist/sturnus-<version>.tar.gz and its .sha256.

    scripts/release.py                    from a clean checkout whose HEAD is tagged v<version> (VERSION names it)
    scripts/release.py --snapshot         from any clean commit: the same archive, to try it (its version is the
                                          program's, whatever VERSION says)
    scripts/release.py --snapshot --only darwin-arm64,linux-x86_64     fewer programs (a snapshot only)
    scripts/release.py --sign "Developer ID Application: NAME (TEAM)" --notary PROFILE
                                          the two macOS programs signed by that identity of the keychain and
                                          notarized by Apple (PROFILE: a keychain profile of `xcrun notarytool`)

What it holds, under sturnus-<version>/:

    sturnus                     the small Python file the versions before 0.45 run to upgrade (the tree's own sturnus)
    native/<platform>/sturnus   the program, one for each kind of machine
    VERSION README.md LICENSE zellij-jump.wasm web/ teams/      what an install takes beside the program

Unpack it anywhere and run native/<platform>/sturnus install --from . there (or: python3 sturnus install --from .).

Plain files and folders only, inside the one folder: the upgrade of every version refuses an archive that holds
anything else. Names in order, the commit's time, no owner; and no program names a folder of the machine it was
built on (the paths the compiler would write into it are renamed, and a program that still holds one is refused).

A macOS program as the compiler leaves it is signed by the linker alone. It runs where it was fetched by `sturnus
upgrade` or by curl; fetched by a browser, the archive is marked by macOS, the mark is passed on by tar to what is
unpacked, and the system refuses the program ("Apple could not verify…"). Signed with a Developer ID and notarized,
it runs there too. Without --sign a release says so when it is made. (--sign - signs with no identity: a trial of
the steps, good for nothing else.)

All four programs are built on a Mac: the two for macOS by its own toolchain, the two for Linux by cargo-zigbuild
(`brew install zig`, `cargo install cargo-zigbuild`, and the targets below through `rustup target add`), linked
with musl and with nothing left to find on the machine they run on.
"""
import gzip
import hashlib
import io
import json
import os
import re
import struct
import subprocess
import sys
import tarfile
import tempfile
import zipfile

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))

# platform (as Python names it: platform.system().lower() - platform.machine()) -> (Rust target, cargo's command)
TARGETS = {
    'darwin-arm64': ('aarch64-apple-darwin', 'build'),
    'darwin-x86_64': ('x86_64-apple-darwin', 'build'),
    'linux-x86_64': ('x86_64-unknown-linux-musl', 'zigbuild'),
    'linux-aarch64': ('aarch64-unknown-linux-musl', 'zigbuild'),
}
SHIM = 'sturnus'  # (the small file at the top of the tree; in the archive: sturnus)
BESIDE = ['VERSION', 'README.md', 'LICENSE', 'zellij-jump.wasm']  # (single files, taken as they are)
FOLDERS = ['web', 'teams']  # (every file git tracks under them)
MACOS_FROM = '11.0'  # (the oldest macOS the programs run on)
IDENTIFIER = 'com.giomni.sturnus'  # (what a signed macOS program calls itself: the same in every version)


class Refused(Exception):
    pass


def sh(argv, **kw):
    return subprocess.run(argv, cwd=ROOT, capture_output=True, text=True, **kw)


def kind(data):
    """What a program's first bytes say it is: (platform, None), or (None, why it is not one a release holds)."""
    if data[:4] == b'\xcf\xfa\xed\xfe':  # (Mach-O, 64-bit, this byte order)
        cpu, _sub, filetype = struct.unpack_from('<III', data, 4)
        if filetype != 2:
            return None, 'a Mach-O file that is not a program'
        return {0x0100000c: ('darwin-arm64', None), 0x01000007: ('darwin-x86_64', None)}.get(cpu, (None, f'a Mach-O program for cpu {cpu:#x}'))
    if data[:4] == b'\x7fELF':
        if data[4] != 2 or data[5] != 1:
            return None, 'an ELF file that is not 64-bit little-endian'
        machine = struct.unpack_from('<H', data, 18)[0]
        phoff, = struct.unpack_from('<Q', data, 32)
        phentsize, phnum = struct.unpack_from('<HH', data, 54)
        for i in range(phnum):  # (a program that names an interpreter needs that machine's C library: not ours)
            if struct.unpack_from('<I', data, phoff + i * phentsize)[0] == 3:
                return None, 'an ELF program that needs a C library of the machine it runs on (it is not static)'
        return {62: ('linux-x86_64', None), 183: ('linux-aarch64', None)}.get(machine, (None, f'an ELF program for machine {machine}'))
    return None, 'not a program'


def members(version, programs, files):
    """The archive's members in their order: [(name, mode, bytes or None for a folder)]. PROGRAMS: {platform: bytes};
    FILES: {path under the top folder: (bytes, runnable)}. Refused: a program that is not for the platform it is
    filed under, a name that would leave the folder."""
    top = f'sturnus-{version}'
    out = {}
    for which, data in programs.items():
        if which not in TARGETS:
            raise Refused(f'{which}: not a platform a release holds')
        got, why = kind(data)
        if got != which:
            raise Refused(f'native/{which}/sturnus is {why or "for " + got}')
        out[f'native/{which}/sturnus'] = (data, True)
    for name, (data, runnable) in files.items():
        parts = name.split('/')
        if name.startswith('/') or '' in parts or '.' in parts or '..' in parts or parts[0] == 'native':
            raise Refused(f'{name!r}: not a name inside the release')
        out[name] = (data, runnable)
    if 'sturnus' not in out or 'VERSION' not in out or 'web/index.html' not in out:
        raise Refused('a release holds sturnus, VERSION and web/index.html at least')
    if out['VERSION'][0].decode().strip() != version:
        raise Refused(f'VERSION says {out["VERSION"][0].decode().strip()!r}, the release is {version}')
    folders = {'/'.join(n.split('/')[:i]) for n in out for i in range(1, len(n.split('/')))}
    rows = [(top, 0o755, None)]
    rows += [(f'{top}/{d}', 0o755, None) for d in folders]
    rows += [(f'{top}/{n}', 0o755 if runnable else 0o644, data) for n, (data, runnable) in out.items()]
    return sorted(rows, key=lambda r: r[0])


def archive(rows, when):
    """The rows as a gzipped tar's bytes: no owner, WHEN (seconds) for every time, nothing of the machine it was made on."""
    raw = io.BytesIO()
    with tarfile.open(fileobj=raw, mode='w', format=tarfile.PAX_FORMAT) as t:
        for name, mode, data in rows:
            m = tarfile.TarInfo(name)
            m.mode, m.mtime, m.uid, m.gid, m.uname, m.gname = mode, when, 0, 0, '', ''
            if data is None:
                m.type = tarfile.DIRTYPE
                t.addfile(m)
            else:
                m.size = len(data)
                t.addfile(m, io.BytesIO(data))
    out = io.BytesIO()
    with gzip.GzipFile(filename='', fileobj=out, mode='wb', compresslevel=9, mtime=0) as z:
        z.write(raw.getvalue())
    return out.getvalue()


def acceptable(data, version):
    """Whether the upgrade of the versions before 0.45 takes this archive: its own check, word for word (`fetch_release`):
    only plain files and folders inside the one folder. The name it refuses, or None."""
    top = f'sturnus-{version}'
    with tarfile.open(fileobj=io.BytesIO(data), mode='r:gz') as t:
        for m in t.getmembers():
            parts = m.name.split('/')
            if parts[0] != top or '..' in parts or m.name.startswith('/') or not (m.isfile() or m.isdir()):
                return m.name
    return None


def tracked(folder):
    """Every file git tracks under FOLDER, with its mode: [(path, runnable)]. A link or a submodule is refused."""
    r = sh(['git', 'ls-files', '-s', '-z', '--', folder])
    out = []
    for row in filter(None, r.stdout.split('\0')):
        meta, path = row.split('\t', 1)
        mode = meta.split()[0]
        if mode not in ('100644', '100755'):
            raise Refused(f'{path} is not a plain file (git mode {mode}): a release holds plain files only')
        out.append((path, mode == '100755'))
    return out


def renamed(root, home, cargo_home, more=''):
    """The compiler's flags that keep this machine's folders out of a program: the paths it writes into one (where a
    panic says it happened) are renamed. The last that fits is the one applied: the widest first."""
    pairs = [(home, '/home'), (root, '/sturnus'), (os.path.join(home, '.rustup'), '/rustup'), (cargo_home, '/cargo')]
    return ' '.join(filter(None, [more, *(f'--remap-path-prefix={a}={b}' for a, b in pairs)]))


def names_this_machine(data, home):
    """Whether a program's bytes hold a path under this person's folder."""
    return home.encode() in data


def build(which, say=lambda line: print(line, flush=True)):
    """The program for a platform, built from this tree as it is locked: its bytes."""
    target, how = TARGETS[which]
    say(f'building {which} ({target})')
    home = os.path.expanduser('~')
    flags = renamed(ROOT, home, os.environ.get('CARGO_HOME') or os.path.join(home, '.cargo'), os.environ.get('RUSTFLAGS', ''))
    env = {**os.environ, 'MACOSX_DEPLOYMENT_TARGET': MACOS_FROM, 'RUSTFLAGS': flags}
    jobs = ['-j', os.environ['STURNUS_BUILD_JOBS']] if os.environ.get('STURNUS_BUILD_JOBS') else []
    r = subprocess.run(['cargo', how, '--release', '--locked', '-p', 'sturnus', '--target', target, *jobs], cwd=ROOT, env=env)
    if r.returncode != 0:
        raise Refused(f'the build for {which} failed')
    with open(os.path.join(ROOT, 'target', target, 'release', 'sturnus'), 'rb') as f:
        data = f.read()
    if names_this_machine(data, home):
        raise Refused(f'the program for {which} holds a path under {home}: not released')
    return data


def sign_argv(identity, path):
    """codesign's words for a macOS program at PATH: the hardened runtime and Apple's time stamp, which notarizing
    asks for. With '-' (no identity: a trial) there is no time stamp to ask for."""
    if identity == '-':
        return ['codesign', '--force', '--timestamp=none', '--identifier', IDENTIFIER, '--sign', '-', path]
    return ['codesign', '--force', '--options', 'runtime', '--timestamp', '--identifier', IDENTIFIER, '--sign', identity, path]


def signed(which, data, identity, run=subprocess.run):
    """A macOS program's bytes signed by IDENTITY (codesign signs a file: a copy in a folder of its own), and seen
    to be whole after."""
    with tempfile.TemporaryDirectory(prefix='sturnus-sign-') as d:
        path = os.path.join(d, 'sturnus')
        with open(path, 'wb') as f:
            f.write(data)
        os.chmod(path, 0o755)
        for argv, what in ((sign_argv(identity, path), 'was not signed'), (['codesign', '--verify', '--strict', path], 'is not whole after signing')):
            r = run(argv, capture_output=True, text=True)
            if r.returncode != 0:
                raise Refused(f'the program for {which} {what}: {(r.stderr or r.stdout).strip()[-300:]}')
        with open(path, 'rb') as f:
            return f.read()


def notarized(programs, profile, run=subprocess.run):
    """Apple's notary asked about the signed macOS PROGRAMS ({platform: bytes}), all in one zip, by `xcrun notarytool`
    with the keychain profile PROFILE; waits for the answer and returns the submission's id. Refused unless the
    answer is Accepted. (Nothing is stapled: a bare program has no place for the ticket, the system asks Apple.)"""
    with tempfile.TemporaryDirectory(prefix='sturnus-notary-') as d:
        path = os.path.join(d, 'sturnus-macos.zip')
        with zipfile.ZipFile(path, 'w', zipfile.ZIP_DEFLATED) as z:
            for which in sorted(programs):
                info = zipfile.ZipInfo(f'{which}/sturnus')
                info.external_attr = 0o100755 << 16
                z.writestr(info, programs[which])
        r = run(['xcrun', 'notarytool', 'submit', path, '--keychain-profile', profile, '--wait', '--output-format', 'json'], capture_output=True, text=True)
    try:
        said = json.loads(r.stdout)
    except ValueError:
        said = {}
    if not isinstance(said, dict):
        said = {}
    if r.returncode != 0 or said.get('status') != 'Accepted':
        why = said.get('status') or (r.stderr or r.stdout).strip()[-300:] or f'exit {r.returncode}'
        more = f'; `xcrun notarytool log {said["id"]} --keychain-profile {profile}` says why' if said.get('id') else ''
        raise Refused(f"Apple's notary did not accept the macOS programs ({why}){more}")
    return said.get('id') or ''


def signing(argv):
    """What the command line asks of signing: (identity or None, notary profile or None)."""
    def after(flag):
        if flag not in argv:
            return None
        at = argv.index(flag) + 1
        if at >= len(argv) or argv[at].startswith('--'):
            raise Refused(f'{flag} takes a value')
        return argv[at]
    identity, profile = after('--sign'), after('--notary')
    if profile and not identity:
        raise Refused('--notary goes with --sign: Apple notarizes what a Developer ID signed')
    if profile and identity == '-':
        raise Refused('--notary needs an identity: a program signed with none (--sign -) is not one Apple notarizes')
    return identity, profile


def this_platform():
    import platform
    return f'{platform.system().lower()}-{platform.machine()}'


def compiled_version(text):
    """The version the program is compiled as: `version` of [workspace.package] in Cargo.toml's TEXT."""
    part = re.search(r'(?ms)^\[workspace\.package\]\n(.*?)(?=^\[|\Z)', text)
    m = part and re.search(r'(?m)^version\s*=\s*"([^"]+)"\s*$', part.group(1))
    if not m:
        raise Refused('Cargo.toml names no version under [workspace.package]')
    return m.group(1)


def main(argv):
    snapshot = '--snapshot' in argv
    identity, profile = signing(argv)
    only = argv[argv.index('--only') + 1].split(',') if '--only' in argv else list(TARGETS)
    if set(only) - set(TARGETS) or not only:
        raise Refused(f'--only takes: {", ".join(TARGETS)}')
    if only != list(TARGETS) and not snapshot:
        raise Refused('a release holds every platform; --only is for a --snapshot')
    with open(os.path.join(ROOT, 'Cargo.toml')) as f:
        version = compiled_version(f.read())
    with open(os.path.join(ROOT, 'VERSION')) as f:
        named = f.read().strip()
    if named != version and not snapshot:
        raise Refused(f'VERSION says {named}, the program is compiled as {version} (Cargo.toml): they must agree')
    if sh(['git', 'status', '--porcelain']).stdout.strip():
        raise Refused('uncommitted changes; release from a clean checkout')
    if not snapshot and sh(['git', 'describe', '--exact-match', '--tags', 'HEAD']).stdout.strip() != f'v{version}':
        raise Refused(f'HEAD is not tagged v{version}')
    when = int(sh(['git', 'log', '-1', '--format=%ct']).stdout.strip())

    programs = {which: build(which) for which in only}
    mine = this_platform()
    if mine in programs:  # (the one that runs here says which version it is)
        said = subprocess.run([os.path.join(ROOT, 'target', TARGETS[mine][0], 'release', 'sturnus'), 'version'], capture_output=True, text=True).stdout.strip()
        if said != version:
            raise Refused(f'the program built says it is {said!r}, not {version}')

    macs, note = sorted(w for w in programs if w.startswith('darwin-')), ''
    if identity and macs:
        for which in macs:
            print(f'signing {which}', flush=True)
            programs[which] = signed(which, programs[which], identity)
        note = 'macOS programs signed with no identity (a trial)' if identity == '-' else 'macOS programs signed'
        if profile:
            print("asking Apple's notary (some minutes)", flush=True)
            note += f', notarized (submission {notarized({w: programs[w] for w in macs}, profile)})'
    elif macs:
        note = 'macOS programs signed by the linker only: fetched by a browser, they will not run on a Mac'

    files = {}
    paths = [(SHIM, True)] + [(p, False) for p in BESIDE] + [row for d in FOLDERS for row in tracked(d)]
    for path, runnable in paths:
        with open(os.path.join(ROOT, path), 'rb') as f:
            files['sturnus' if path == SHIM else path] = (f.read(), runnable)
    files['VERSION'] = (f'{version}\n'.encode(), False)  # (the program's: a release's VERSION says the same; a snapshot's may not)
    data = archive(members(version, programs, files), when)
    no = acceptable(data, version)
    if no is not None:
        raise Refused(f'the archive holds {no!r}, which the older versions refuse')

    os.makedirs(os.path.join(ROOT, 'dist'), exist_ok=True)
    name = f'sturnus-{version}.tar.gz'
    with open(os.path.join(ROOT, 'dist', name), 'wb') as f:
        f.write(data)
    with open(os.path.join(ROOT, 'dist', name + '.sha256'), 'w') as f:
        f.write(f'{hashlib.sha256(data).hexdigest()}  {name}\n')
    print(f'dist/{name}  ({len(data) / 1e6:.1f} MB; {", ".join(only)})' + ('  [a snapshot: not a release]' if snapshot else ''))
    if note:
        print(note)


if __name__ == '__main__':
    try:
        main(sys.argv[1:])
    except Refused as e:
        sys.exit(f'release.py: {e}')
