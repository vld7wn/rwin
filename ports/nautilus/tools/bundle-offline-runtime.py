#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Build a private offline preview with the exact original official packages."""
import argparse
import hashlib
import pathlib
import re
import shutil
import subprocess
import time
import urllib.error
import urllib.parse
import urllib.request

TOOLS = pathlib.Path(__file__).resolve().parent
PACKAGE = re.compile(r'mingw-w64-ucrt-x86_64-[a-z0-9+._-]+')
ARCHIVE = re.compile(r'mingw-w64-ucrt-x86_64-[A-Za-z0-9+._~-]+\.pkg\.tar\.zst')
HEX = re.compile(r'[0-9a-f]{64}')
SOURCE_ROOT = 'https://repo.msys2.org/mingw/sources/'
BINARY_ROOT = 'https://repo.msys2.org/mingw/ucrt64/'


def digest(path):
    with path.open('rb') as f:
        return hashlib.file_digest(f, 'sha256').hexdigest()


def inventory(preview):
    result = {}
    for p in sorted(preview.rglob('*')):
        if p.is_file():
            name = p.relative_to(preview).as_posix()
            if name != 'SHA256SUMS.txt':
                result[name] = digest(p)
    return result


def verify_preview(preview):
    expected = {}
    for line in (preview / 'SHA256SUMS.txt').read_text(encoding='utf-8-sig').splitlines():
        sha, name = line.split('  ', 1)
        p = pathlib.PurePosixPath(name)
        if (not HEX.fullmatch(sha) or p.is_absolute() or p.as_posix() != name or
                '..' in p.parts or '\\' in name or ':' in name or name in expected):
            raise ValueError(f'Unsafe original preview manifest entry: {name}')
        expected[name] = sha
    if expected != inventory(preview):
        raise ValueError('Original preview inventory or checksum mismatch')
    return expected


def parse_downloads(text):
    rows = []
    names = set()
    archives = set()
    for line in text.splitlines():
        name, filename, sha, raw_size = line.split('|')
        if (not PACKAGE.fullmatch(name) or not ARCHIVE.fullmatch(filename) or
                not filename.startswith(name + '-') or not HEX.fullmatch(sha) or
                not raw_size.isdecimal() or not 0 < int(raw_size) < 1024**3 or
                name.casefold() in names or filename.casefold() in archives):
            raise ValueError(f'Invalid bundled runtime entry: {line}')
        names.add(name.casefold())
        archives.add(filename.casefold())
        rows.append((name, filename, sha, int(raw_size)))
    if not rows or sum(r[3] for r in rows) > 1024**3:
        raise ValueError('Empty or oversized runtime package plan')
    return rows


class HttpsOnly(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, req, fp, code, msg, headers, newurl):
        if urllib.parse.urlsplit(newurl).scheme != 'https':
            raise ValueError('Non-HTTPS package redirect')
        return super().redirect_request(req, fp, code, msg, headers, newurl)


def fetch_verified(opener, path, sha, size):
    temp = path.with_suffix(path.suffix + '.partial')
    try:
        with opener.open(BINARY_ROOT + urllib.parse.quote(path.name, safe='~+._-'), timeout=90) as response, temp.open('xb') as f:
            h = hashlib.sha256()
            count = 0
            while chunk := response.read(1024 * 1024):
                count += len(chunk)
                if count > size:
                    raise ValueError(f'Oversized package: {path.name}')
                h.update(chunk)
                f.write(chunk)
        if count != size or h.hexdigest() != sha:
            raise ValueError(f'Official package size or SHA-256 mismatch: {path.name}')
        temp.rename(path)
    finally:
        temp.unlink(missing_ok=True)


def pkginfo(path, expected_name):
    text = subprocess.run(['tar', '-xOf', str(path), '.PKGINFO'], check=True,
                          stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                          encoding='utf-8', errors='strict').stdout
    info = {}
    for line in text.splitlines():
        if ' = ' in line and not line.startswith('#'):
            k, v = line.split(' = ', 1)
            info.setdefault(k, []).append(v)
    if info.get('pkgname') != [expected_name]:
        raise ValueError(f'Package metadata mismatch: {path.name}')
    base, = info['pkgbase']
    version, = info['pkgver']
    if not re.fullmatch(r'[A-Za-z0-9+._-]+', base) or not re.fullmatch(r'[A-Za-z0-9+._:~-]+', version):
        raise ValueError('Unsafe source package identity')
    return base, version, ', '.join(info.get('license', ['see original package']))


def source_candidates(base, version):
    # MSYS2 encodes epoch ':' as '~' in binary/source filenames. The
    # source index also makes the base package and exact version discoverable.
    return [SOURCE_ROOT + base + '-' + v + '.src.tar.zst'
            for v in dict.fromkeys((version.replace(':', '~'), version.split(':', 1)[-1]))]


def source_link(opener, base, version):
    for url in source_candidates(base, version):
        try:
            with opener.open(urllib.request.Request(url, method='HEAD'), timeout=20) as r:
                if r.status == 200:
                    return url
        except (urllib.error.URLError, TimeoutError, OSError):
            pass
    return SOURCE_ROOT


def bundle(preview):
    original = verify_preview(preview)
    rows = parse_downloads((preview / 'runtime-downloads.txt').read_text(encoding='ascii'))
    for item in ('runtime', 'runtime-bundled', 'runtime-offline.txt', 'THIRD-PARTY-SOURCES.txt'):
        if (preview / item).exists():
            raise ValueError(f'Unexpected pre-existing offline item: {item}')
    for name, *_ in rows:
        if not (preview / 'runtime-file-lists' / (name + '.txt')).is_file():
            raise ValueError(f'Missing runtime extraction list: {name}')
    out = preview / 'runtime-bundled'
    out.mkdir()
    opener = urllib.request.build_opener(HttpsOnly())
    provenance = ['RustExplorer offline edition: original, unmodified MSYS2 packages.',
                  'Each package retains its original metadata and license files.',
                  'License and source details: https://www.msys2.org/license/',
                  'Official source archive index: ' + SOURCE_ROOT,
                  'Source archive links are checked when the offline bundle is assembled.',
                  'The upstream source is not required for offline execution.', '',
                  'Package | Base source package | Version | License metadata | Binary URL | Source archive/index | SHA-256']
    source_cache = {}
    for name, filename, sha, size in rows:
        path = out / filename
        print(f'Bundling {name} ({size} bytes)', flush=True)
        for attempt in range(3):
            try:
                fetch_verified(opener, path, sha, size)
                break
            except (urllib.error.URLError, TimeoutError, OSError):
                if attempt == 2:
                    raise
                time.sleep(2 * (attempt + 1))
        base, version, licenses = pkginfo(path, name)
        key = (base, version)
        if key not in source_cache:
            source_cache[key] = source_link(opener, base, version)
        provenance.append(' | '.join((name, base, version, licenses, BINARY_ROOT + filename,
                                      source_cache[key], sha)))
    for helper in ('Prepare-RustExplorerRuntime.cmd', 'Start-RustExplorer.cmd'):
        shutil.copyfile(TOOLS / helper, preview / helper)
        shutil.copyfile(TOOLS / helper, preview / 'source/nautilus-port/tools' / helper)
    for name in ('bundle-offline-runtime.py',):
        shutil.copyfile(TOOLS / name, preview / 'source/nautilus-port/tools' / name)
    shutil.copyfile(TOOLS.parent / 'tests/test-offline-runtime-bundle.py',
                    preview / 'source/nautilus-port/tests/test-offline-runtime-bundle.py')
    (preview / 'THIRD-PARTY-SOURCES.txt').write_text('\n'.join(provenance) + '\n', encoding='utf-8')
    (preview / 'runtime-offline.txt').write_text('RustExplorer offline preview: bundled packages only.\n', encoding='ascii')
    with (preview / 'README.txt').open('a', encoding='utf-8') as stream:
        stream.write('\nOFFLINE EDITION: the complete pinned runtime package plan is included in runtime-bundled.\n'
                     'Extract the entire ZIP, run Start-RustExplorer.cmd and select Y to prepare locally.\n'
                     'No internet download, no MSYS2 installation, no privilege escalation. Missing or\n'
                     'modified packages fail closed; this edition never falls back to network downloads.\n'
                     'Keep runtime-bundled for offline re-preparation. Original packages and source details\n'
                     'are retained in THIRD-PARTY-SOURCES.txt and the package archives.\n')
    sealed = inventory(preview)
    for n in ('bin/RustExplorer.exe', 'runtime-downloads.txt', 'runtime-dll-sha256.txt', 'runtime-copy-aliases.txt'):
        if sealed[n] != original[n]:
            raise ValueError(f'Unexpected application/runtime plan modification: {n}')
    (preview / 'SHA256SUMS.txt').write_text(''.join(f'{h}  {n}\n' for n, h in sorted(sealed.items())), encoding='utf-8')
    print(f'Offline package inventory: {len(rows)} exact packages; {sum(r[3] for r in rows)} bytes; {len(sealed)} SHA-256 entries.')


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--preview', type=pathlib.Path, required=True)
    bundle(parser.parse_args().preview.resolve())
