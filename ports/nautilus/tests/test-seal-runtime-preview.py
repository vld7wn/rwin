#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
import hashlib
import importlib.util
import json
import pathlib
import tempfile
import unittest

TOOL = pathlib.Path(__file__).resolve().parents[1] / 'tools/seal-runtime-preview.py'
spec = importlib.util.spec_from_file_location('seal_runtime_preview', TOOL)
seal = importlib.util.module_from_spec(spec)
spec.loader.exec_module(seal)


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


class SealTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = pathlib.Path(self.tmp.name)
        self.preview = self.root / 'preview'
        self.bin = self.preview / 'bin'
        self.bin.mkdir(parents=True)
        self.exe = self.bin / 'RustExplorer.exe'
        self.exe.write_bytes(b'fixture only, not a PE')
        self.readme = self.preview / 'README.txt'
        self.readme.write_text('Preview\n')
        self.manifest = self.preview / 'SHA256SUMS.txt'
        self.manifest.write_text(f'{digest(self.exe)}  bin/RustExplorer.exe\n{digest(self.readme)}  README.txt\n')
        self.info = {'unresolved': [], 'packages': {'mingw-w64-ucrt-x86_64-gtk4': '4.24.2-1'},
                     'files': [{'origin': 'application', 'file': self.exe.name, 'sha256': digest(self.exe)},
                               {'origin': 'ucrt64', 'file': 'libgtk-4-1.dll', 'package': 'mingw-w64-ucrt-x86_64-gtk4'}]}
        self.audit = self.root / 'audit.json'

    def seal(self):
        self.audit.write_text(json.dumps(self.info))
        seal.seal(self.preview, self.audit)

    def test_manifest_and_no_runtime_dll_redistribution(self):
        self.seal()
        self.assertEqual((self.preview / 'runtime-dlls.txt').read_text(), 'libgtk-4-1.dll\n')
        self.assertTrue((self.preview / 'Start-RustExplorer.cmd').is_file())
        self.assertFalse((self.bin / 'libgtk-4-1.dll').exists())
        names = set()
        for line in self.manifest.read_text().splitlines():
            h,n = line.split('  ',1)
            self.assertEqual(digest(self.preview / n),h)
            names.add(n)
        self.assertEqual(names, {p.relative_to(self.preview).as_posix() for p in self.preview.rglob('*') if p.is_file()} - {'SHA256SUMS.txt'})

    def test_reject_unresolved(self):
        self.info['unresolved'] = [['RustExplorer.exe','missing.dll']]
        with self.assertRaises(ValueError):
            self.seal()
        self.assertFalse((self.preview / 'Start-RustExplorer.cmd').exists())

    def test_reject_original_file_change(self):
        self.exe.write_bytes(b'changed')
        with self.assertRaises(ValueError):
            self.seal()

    def test_reject_unsafe_dll(self):
        self.info['files'][1]['file'] = '..\\bad.dll'
        with self.assertRaises(ValueError):
            self.seal()


if __name__ == '__main__':
    unittest.main()
