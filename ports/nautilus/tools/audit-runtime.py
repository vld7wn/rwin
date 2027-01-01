#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Inventory loaded PE import closure without copying or redistributing runtime DLLs."""
import argparse
import hashlib
import json
import os
import pathlib
import re
import subprocess
import sys

IMPORT = re.compile(r'^\s*DLL Name:\s*([A-Za-z0-9_.-]+\.dll)\s*$', re.I | re.M)
API_SET = re.compile(r'^(api|ext)-ms-win-[a-z0-9-]+\.dll$', re.I)


def run(*args):
    p = subprocess.run(args, check=True, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                       encoding='utf-8', errors='replace')
    return p.stdout.strip()


def imports(path):
    output = run('objdump', '-p', str(path))
    # objdump's PE import table can list regular and delay-load dependencies.
    return sorted(set(n.lower() for n in IMPORT.findall(output)))


def directory_index(directory):
    entries = {}
    for p in directory.iterdir():
        if p.is_file():
            name = p.name.lower()
            if name in entries and p != entries[name]:
                raise ValueError(f'Case-insensitive collision in {directory}: {p.name}')
            entries[name] = p
    return entries


def closure(roots, app, runtime, system, inspect=imports):
    pending = [('application', p) for p in roots]
    seen = {}
    unresolved = set()
    while pending:
        origin, path = pending.pop()
        name = path.name.lower()
        if name in seen:
            if seen[name]['path'] != path:
                raise ValueError(f'Conflicting DLLs for {name}')
            continue
        deps = inspect(path)
        seen[name] = {'path': path, 'origin': origin, 'imports': deps}
        for dep in deps:
            if dep in app:
                if dep in system or API_SET.fullmatch(dep):
                    raise ValueError(f'Application ships a reserved Windows DLL: {dep}')
                pending.append(('application', app[dep]))
            elif API_SET.fullmatch(dep) or dep in system:
                # Windows API sets are contracts served by OS loaders. Do not copy.
                continue
            elif dep in runtime:
                pending.append(('ucrt64', runtime[dep]))
            else:
                unresolved.add((name, dep))
    return seen, sorted(unresolved)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--preview', type=pathlib.Path, required=True)
    parser.add_argument('--runtime', type=pathlib.Path, required=True)
    parser.add_argument('--out', type=pathlib.Path, required=True)
    args = parser.parse_args()
    if os.name != 'nt':
        parser.error('Run with native UCRT64 Python on Windows.')
    app = directory_index(args.preview.resolve() / 'bin')
    runtime = directory_index(args.runtime.resolve() / 'bin')
    system = directory_index(pathlib.Path(os.environ['SystemRoot']) / 'System32')
    roots = [p for n, p in app.items() if n.endswith(('.dll', '.exe'))]
    if 'rustexplorer.exe' not in app:
        parser.error('missing linked RustExplorer.exe')
    seen, missing = closure(roots, app, runtime, system)
    packages = {}
    records = []
    for name, value in sorted(seen.items()):
        p = value['path']
        origin = value['origin']
        rec = {'file': p.name, 'origin': origin, 'imports': value['imports'],
               'sha256': hashlib.sha256(p.read_bytes()).hexdigest()}
        if origin == 'ucrt64':
            # pacman is a MSYS executable; convert the native path before querying.
            owner = run('pacman', '-Qoq', run('cygpath', '-u', str(p)))
            if not owner.startswith('mingw-w64-ucrt-x86_64-') or '\n' in owner:
                raise ValueError(f'Unexpected package ownership: {p.name}: {owner}')
            rec['package'] = owner
            if owner not in packages:
                packages[owner] = run('pacman', '-Q', owner).split(maxsplit=1)[1]
        records.append(rec)
    data = {}
    for path in ('share/icons/Adwaita/index.theme', 'share/icons/hicolor/index.theme',
                 'share/mime/mime.cache', 'share/glib-2.0/schemas/gschemas.compiled',
                 'lib/gdk-pixbuf-2.0', 'lib/gio/modules', 'share/glycin-loaders',
                 'libexec/glycin-loaders'):
        data[path] = (args.runtime / path).exists()
    inventory = {'scope': 'PE import closure only; runtime-loaded plugins and data need GUI testing.',
                 'files': records, 'packages': packages, 'runtime_data_paths': data,
                 'unresolved': missing}
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(inventory, ensure_ascii=False, indent=2) + '\n', encoding='utf-8')
    print(f'PE import audit: {len(records)} application/runtime images, {len(packages)} runtime packages, {len(missing)} unresolved imports')
    for pair in missing:
        print(f'Unresolved: {pair[0]} -> {pair[1]}', file=sys.stderr)
    return bool(missing)


if __name__ == '__main__':
    sys.exit(main())
