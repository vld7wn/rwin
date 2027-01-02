#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Plan an exact user-side MSYS2 download; never redistribute its binaries."""
import argparse
import hashlib
import json
import os
import pathlib
import re
import shutil
import subprocess
import tempfile

PACKAGE = re.compile(r'mingw-w64-ucrt-x86_64-[a-z0-9+._-]+')
ARCHIVE = re.compile(r'mingw-w64-ucrt-x86_64-[A-Za-z0-9+._~-]+\.pkg\.tar\.zst')
HEX = re.compile(r'[0-9a-f]{64}')
HELPERS = {'glib-compile-schemas.exe', 'gdk-pixbuf-query-loaders.exe', 'gio-querymodules.exe',
           'update-mime-database.exe', 'gtk4-update-icon-cache.exe', 'fc-cache.exe'}
LIBDIRS = {'gdk-pixbuf-2.0', 'gio', 'gstreamer-1.0', 'glycin-loaders', 'glycin'}
# Legacy iso-codes names are archive links, not independent translations.
ISO_CODES = 'mingw-w64-ucrt-x86_64-iso-codes'
ISO_ALIASES = {'iso_3166.mo': 'iso_3166-1.mo', 'iso_3166_2.mo': 'iso_3166-2.mo',
               'iso_639.mo': 'iso_639-2.mo', 'iso_639_3.mo': 'iso_639-3.mo',
               'iso_639_5.mo': 'iso_639-5.mo'}
SHAREDIRS = {'icons', 'mime', 'glib-2.0', 'locale', 'fontconfig', 'fonts', 'gstreamer-1.0',
             'glycin-loaders', 'glycin', 'themes', 'licenses', 'gtk-4.0', 'libadwaita', 'icu', 'pango'}


def run(*args):
    return subprocess.run(args, check=True, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                          encoding='utf-8', errors='strict').stdout.strip()


def validate_relative(name):
    # The archive selection is a tar -T list; refuse path traversal, control
    # characters, drive letters, backslashes, and any option-like file name.
    p = pathlib.PurePosixPath(name)
    if (not name.startswith('ucrt64/') or p.as_posix() != name or
            any(x in ('.', '..') for x in p.parts) or
            any(c in name for c in '\\:\r\n\x00') or any(ord(c) < 32 for c in name)):
        raise ValueError(f'Unsafe archive path: {name!r}')
    return p


def wanted(name):
    p = validate_relative(name)
    parts = p.parts
    if len(parts) < 3:
        return False
    top = parts[1]
    if top == 'bin':
        return len(parts) == 3 and (p.suffix.lower() == '.dll' or p.name.lower() in HELPERS)
    if top == 'lib':
        return parts[2] in LIBDIRS
    if top == 'share':
        return parts[2] in SHAREDIRS
    return top in ('libexec', 'etc')


def split_archive_files(package, files):
    """Materialize known iso-codes links as normal files without elevation."""
    if package != ISO_CODES:
        return sorted(files), []
    selected = set(files)
    copies = []
    for name in sorted(files):
        p = validate_relative(name)
        if (len(p.parts) != 6 or p.parts[:3] != ('ucrt64', 'share', 'locale') or
                p.parts[4] != 'LC_MESSAGES' or p.name not in ISO_ALIASES):
            continue
        if not re.fullmatch(r'[A-Za-z0-9_@.-]+', p.parts[3]) or p.parts[3] in ('.', '..'):
            raise ValueError(f'Unsupported locale identifier: {p.parts[3]}')
        target = p.with_name(ISO_ALIASES[p.name]).as_posix()
        if target not in selected:
            raise ValueError(f'Missing iso-codes canonical translation: {target}')
        copies.append((target, name))
    aliases = {alias for _, alias in copies}
    return sorted(selected - aliases), copies


def parse_plan(raw):
    rows = []
    seen = set()
    for line in raw.splitlines():
        name, version, filename, digest, size, repo = line.split('|')
        if (not PACKAGE.fullmatch(name) or not ARCHIVE.fullmatch(filename) or
                not filename.startswith(name + '-') or not HEX.fullmatch(digest) or
                not size.isdecimal() or not (0 < int(size) < 1024**3) or
                repo != 'ucrt64' or name in seen or not version):
            raise ValueError(f'Invalid sync package: {line}')
        seen.add(name)
        rows.append((name, version, filename, digest, int(size)))
    if not rows:
        raise ValueError('Empty runtime dependency plan')
    return rows


def seal_manifest(preview):
    manifest = preview / 'SHA256SUMS.txt'
    manifest.write_text(''.join(f'{hashlib.sha256(p.read_bytes()).hexdigest()}  {p.relative_to(preview).as_posix()}\n'
                                for p in sorted(preview.rglob('*')) if p.is_file() and p != manifest), encoding='utf-8')


def plan(preview, runtime, audit):
    info = json.loads(audit.read_text(encoding='utf-8'))
    if info['unresolved']:
        raise ValueError('Unresolved PE imports')
    targets = sorted(set(info['packages']) | {'mingw-w64-ucrt-x86_64-' + suffix for suffix in
                     ('adwaita-icon-theme', 'hicolor-icon-theme', 'shared-mime-info')})
    if any(not PACKAGE.fullmatch(t) for t in targets):
        raise ValueError('Invalid runtime package target')
    # A fresh local database resolves transitive requirements even if the CI
    # image has already installed every dependency. Reuse trusted sync DBs.
    db_path = pathlib.Path(run('cygpath', '-w', run('pacman-conf', 'DBPath')))
    with tempfile.TemporaryDirectory(prefix='rustexplorer-pkg-plan-') as tmp:
        local_db = pathlib.Path(tmp)
        shutil.copytree(db_path / 'sync', local_db / 'sync')
        (local_db / 'local').mkdir()
        (local_db / 'cache').mkdir()
        rows = parse_plan(run('pacman', '--dbpath', run('cygpath', '-u', str(local_db)),
                              '--cachedir', run('cygpath', '-u', str(local_db / 'cache')),
                              '--noconfirm', '-Sp', '--print-format', '%n|%v|%f|%h|%s|%r', *targets))
    listed = {r[0] for r in rows}
    if not set(targets) <= listed:
        raise ValueError('Dependency plan omitted a required package')
    out = preview / 'runtime-file-lists'
    out.mkdir()
    all_files = set()
    downloads = []
    copy_aliases = []
    total = 0
    for name, version, filename, digest, size in rows:
        actual = run('pacman', '-Q', name).split(maxsplit=1)[1]
        if actual != version or (name in info['packages'] and info['packages'][name] != version):
            raise ValueError(f'Runtime version mismatch: {name}: sync {version}, installed {actual}')
        files = []
        for path in run('pacman', '-Qlq', name).splitlines():
            if not path.startswith('/ucrt64/') or path.endswith('/'):
                continue
            rel = path.lstrip('/')
            if wanted(rel) and (runtime.parent / pathlib.PurePosixPath(rel)).is_file():
                files.append(rel)
        if not files:
            # Devel-only/meta dependency not needed for this runtime selection.
            continue
        for f in files:
            if f.casefold() in all_files:
                raise ValueError(f'Case-insensitive duplicate runtime file: {f}')
            all_files.add(f.casefold())
        extract, aliases = split_archive_files(name, files)
        copy_aliases.extend(aliases)
        (out / (name + '.txt')).write_bytes(('\n'.join(extract) + '\n').encode('utf-8'))
        downloads.append(f'{name}|{filename}|{digest}|{size}')
        total += size
    required = {'ucrt64/bin/' + f['file'].lower() for f in info['files'] if f['origin'] == 'ucrt64'}
    required |= {'ucrt64/share/icons/adwaita/index.theme', 'ucrt64/share/icons/hicolor/index.theme',
                 'ucrt64/bin/glib-compile-schemas.exe', 'ucrt64/bin/update-mime-database.exe'}
    if not required <= all_files:
        raise ValueError(f'Runtime file plan incomplete: {sorted(required - all_files)}')
    (preview / 'runtime-copy-aliases.txt').write_bytes(''.join(f'{src}|{dst}\n' for src, dst in copy_aliases).encode('ascii'))
    (preview / 'runtime-downloads.txt').write_text('\n'.join(downloads) + '\n', encoding='ascii')
    (preview / 'runtime-download-size.txt').write_text(str((total + 1024**2 - 1) // 1024**2) + '\n', encoding='ascii')
    (preview / 'runtime-dll-sha256.txt').write_text(''.join(f"{f['sha256']}|{f['file']}\n" for f in info['files'] if f['origin'] == 'ucrt64'), encoding='ascii')
    shutil.copyfile(pathlib.Path(__file__).with_name('Prepare-RustExplorerRuntime.cmd'), preview / 'Prepare-RustExplorerRuntime.cmd')
    with (preview / 'README.txt').open('a', encoding='utf-8') as f:
        f.write('\nFIRST LAUNCH WITHOUT MSYS2: Start-RustExplorer.cmd offers an exact, SHA-256-checked\n'
                'download of official MSYS2 packages into this application folder only. Internet required once.\n'
                'No administrator, global installation or registry changes. After setup the same launcher runs offline.\n'
                'Do not delete or move the runtime subfolder separately. If URLs expire, request a newer CI build.\n'
                'Runtime packages are downloaded directly by the user from repo.msys2.org; none are redistributed in this ZIP.\n')
    seal_manifest(preview)
    print(f'Local runtime plan: {len(downloads)} official packages, {len(all_files)} selected files, '
          f'{len(copy_aliases)} ordinary-file aliases, {total} download bytes.')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ('preview', 'runtime', 'audit'):
        parser.add_argument('--' + name, type=pathlib.Path, required=True)
    args = parser.parse_args()
    plan(args.preview.resolve(), args.runtime.resolve(), args.audit.resolve())

if __name__ == '__main__':
    main()
