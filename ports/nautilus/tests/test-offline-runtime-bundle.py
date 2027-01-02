#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
import hashlib
import importlib.util
import io
import pathlib
import tempfile
import unittest

TOOL = pathlib.Path(__file__).resolve().parents[1] / 'tools/bundle-offline-runtime.py'
spec = importlib.util.spec_from_file_location('offline', TOOL)
offline = importlib.util.module_from_spec(spec)
spec.loader.exec_module(offline)
NAME = 'mingw-w64-ucrt-x86_64-gtk4'
FILE = NAME + '-4.24.2-1-any.pkg.tar.zst'
DATA = b'fixture archive bytes'
SHA = hashlib.sha256(DATA).hexdigest()
ROW = f'{NAME}|{FILE}|{SHA}|{len(DATA)}'


class MockOpener:
    def __init__(self, data):
        self.data = data
        self.urls = []

    def open(self, url, timeout):
        self.urls.append(url)
        return io.BytesIO(self.data)


class OfflineTests(unittest.TestCase):
    def test_exact_plan(self):
        self.assertEqual(offline.parse_downloads(ROW), [(NAME, FILE, SHA, len(DATA))])
        for bad in (ROW + '\n' + ROW, ROW.replace(FILE, '../test.pkg.tar.zst'),
                    ROW.replace(SHA, 'wrong'), ROW.replace('|'+str(len(DATA)), '|0')):
            with self.assertRaises(ValueError):
                offline.parse_downloads(bad)

    def test_verified_package(self):
        with tempfile.TemporaryDirectory() as tmp:
            p = pathlib.Path(tmp) / FILE
            client = MockOpener(DATA)
            offline.fetch_verified(client, p, SHA, len(DATA))
            self.assertEqual(p.read_bytes(), DATA)
            self.assertEqual(client.urls, [offline.BINARY_ROOT + FILE])

    def test_bad_package_never_published(self):
        with tempfile.TemporaryDirectory() as tmp:
            p = pathlib.Path(tmp) / FILE
            for data in (b'', DATA + b'!', bytes(len(DATA))):
                with self.assertRaises(ValueError):
                    offline.fetch_verified(MockOpener(data), p, SHA, len(DATA))
                self.assertEqual(list(pathlib.Path(tmp).iterdir()), [])

    def test_source_names(self):
        self.assertEqual(offline.source_candidates('mingw-w64-gtk4', '1:4.24.2-1'),
                         [offline.SOURCE_ROOT+'mingw-w64-gtk4-1~4.24.2-1.src.tar.zst',
                          offline.SOURCE_ROOT+'mingw-w64-gtk4-4.24.2-1.src.tar.zst'])

    def test_bootstrap_has_no_offline_download_fallback(self):
        cmd = (TOOL.parent / 'Prepare-RustExplorerRuntime.cmd').read_text(encoding='ascii')
        self.assertIn('if defined OFFLINE goto use_bundle', cmd)
        self.assertIn('goto verify_package\n:use_bundle', cmd)
        self.assertIn(r'set "EXTRACT_PATH=..\runtime-bundled\%FILENAME%"', cmd)
        self.assertIn('Missing bundled package:', cmd)
        self.assertIn('if not defined OFFLINE del /q', cmd)
        self.assertIn('if not defined OFFLINE if not exist', cmd)


if __name__ == '__main__':
    unittest.main()
