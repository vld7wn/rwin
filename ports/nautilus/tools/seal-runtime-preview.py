#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Attach independently verified runtime inventory to the linked preview."""
import argparse
import hashlib
import json
import pathlib
import re
import shutil

TOOL_DIR = pathlib.Path(__file__).resolve().parent
DLL = re.compile(r'[A-Za-z0-9._-]+\.dll', re.I)
PACKAGE = re.compile(r'mingw-w64-ucrt-x86_64-[a-z0-9+._-]+')


def seal(preview, audit):
    info = json.loads(audit.read_text(encoding='utf-8'))
    if info['unresolved']:
        raise ValueError('Unresolved import(s) prevent sealing a runtime preview.')
    libraries = sorted({f['file'] for f in info['files'] if f['origin'] == 'ucrt64'}, key=str.lower)
    packages = info['packages']
    if not libraries or any(not DLL.fullmatch(n) for n in libraries):
        raise ValueError('Invalid native runtime closure')
    if not packages or any(not PACKAGE.fullmatch(n) for n in packages):
        raise ValueError('Invalid native runtime package inventory')
    if any(f['package'] not in packages for f in info['files'] if f['origin'] == 'ucrt64'):
        raise ValueError('Runtime file owner missing from package inventory')
    # Verify the original stage before extending its manifest. No runtime DLLs are copied.
    manifest = preview / 'SHA256SUMS.txt'
    listed = set()
    for line in manifest.read_text(encoding='utf-8').splitlines():
        digest, name = line.split('  ', 1)
        rel = pathlib.PurePosixPath(name)
        if rel.is_absolute() or '..' in rel.parts or name in listed:
            raise ValueError('Unsafe original manifest path')
        if hashlib.sha256((preview / rel).read_bytes()).hexdigest() != digest:
            raise ValueError(f'Original preview checksum mismatch: {name}')
        listed.add(name)
    actual = {p.relative_to(preview).as_posix() for p in preview.rglob('*') if p.is_file()}
    if actual != listed | {'SHA256SUMS.txt'}:
        raise ValueError('Original preview inventory mismatch')
    for f in info['files']:
        if f['origin'] == 'application':
            name = f['file']
            if pathlib.PureWindowsPath(name).name != name or '/' in name:
                raise ValueError('Unsafe executable filename')
            if hashlib.sha256((preview / 'bin' / name).read_bytes()).hexdigest() != f['sha256']:
                raise ValueError(f'Application changed after audit: {name}')
    shutil.copyfile(TOOL_DIR / 'Start-RustExplorer.cmd', preview / 'Start-RustExplorer.cmd')
    shutil.copyfile(audit, preview / 'runtime-audit.json')
    (preview / 'runtime-dlls.txt').write_text('\n'.join(libraries) + '\n', encoding='ascii')
    # These are the observed owners, not an assurance of future package ABI compatibility.
    lines = ['Installed UCRT64 packages owning all statically imported runtime DLLs:', '']
    lines.extend(f'{name} {version}' for name, version in sorted(packages.items()))
    lines.extend(['', 'Install only if needed, in an existing MSYS2 UCRT64 terminal:',
                  'pacman -S --needed ' + ' '.join(sorted(packages)), '',
                  'Version names may change. Dynamic loader/resource dependencies are not proven by PE imports.',
                  'Do not mix MINGW64 or CLANG64 packages with UCRT64.'])
    (preview / 'runtime-packages.txt').write_text('\n'.join(lines) + '\n', encoding='utf-8')
    with (preview / 'README.txt').open('a', encoding='utf-8') as stream:
        stream.write('\nLauncher: Start-RustExplorer.cmd uses C:\\msys64\\ucrt64 by default.\n'
                     'For an alternate existing installation set RUSTEXPLORER_UCRT64 for the current process.\n'
                     'The exact observed package versions and dependency command are in runtime-packages.txt.\n'
                     'No installation or global PATH change is performed by the launcher.\n')
    checksums = []
    for p in sorted(preview.rglob('*')):
        if p.is_file() and p != manifest:
            checksums.append(f'{hashlib.sha256(p.read_bytes()).hexdigest()}  {p.relative_to(preview).as_posix()}')
    manifest.write_text('\n'.join(checksums) + '\n', encoding='utf-8')
    print(f'Sealed development preview: {len(libraries)} runtime DLL names, {len(packages)} package owners; no redistributed runtime DLLs.')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--preview', type=pathlib.Path, required=True)
    parser.add_argument('--audit', type=pathlib.Path, required=True)
    args = parser.parse_args()
    seal(args.preview.resolve(), args.audit.resolve())


if __name__ == '__main__':
    main()
