#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
import importlib.util
import pathlib
import unittest

TOOL = pathlib.Path(__file__).resolve().parents[1] / 'tools/audit-runtime.py'
spec = importlib.util.spec_from_file_location('audit_runtime', TOOL)
audit = importlib.util.module_from_spec(spec)
spec.loader.exec_module(audit)


class ClosureTests(unittest.TestCase):
    def setUp(self):
        self.app = {'rustexplorer.exe': pathlib.Path('/app/RustExplorer.exe'),
                    'own.dll': pathlib.Path('/app/own.dll')}
        self.runtime = {'libgtk.dll': pathlib.Path('/ucrt/bin/libgtk.dll'),
                        'libglib.dll': pathlib.Path('/ucrt/bin/libglib.dll')}
        self.system = {'kernel32.dll': pathlib.Path('/system32/KERNEL32.dll')}
        self.deps = {'rustexplorer.exe': ['own.dll', 'libgtk.dll', 'kernel32.dll', 'api-ms-win-crt-runtime-l1-1-0.dll'],
                     'own.dll': ['libglib.dll'], 'libgtk.dll': ['libglib.dll'],
                     'libglib.dll': ['libgtk.dll']}

    def run_closure(self):
        return audit.closure([self.app['rustexplorer.exe']], self.app, self.runtime,
                             self.system, lambda p: self.deps[p.name.lower()])

    def test_transitive_cycle(self):
        items, missing = self.run_closure()
        self.assertEqual(len(items), 4)
        self.assertFalse(missing)
        self.assertEqual(items['libgtk.dll']['origin'], 'ucrt64')

    def test_missing_dependency(self):
        del self.runtime['libglib.dll']
        _, missing = self.run_closure()
        self.assertEqual(missing, [('libgtk.dll', 'libglib.dll'), ('own.dll', 'libglib.dll')])

    def test_reject_os_shadow(self):
        self.app['kernel32.dll'] = pathlib.Path('/app/kernel32.dll')
        with self.assertRaises(ValueError):
            self.run_closure()

    def test_objdump_names(self):
        self.assertEqual(audit.IMPORT.findall('\tDLL Name: libGTK-4.dll\n  DLL Name: KERNEL32.dll\n'),
                         ['libGTK-4.dll', 'KERNEL32.dll'])


if __name__ == '__main__':
    unittest.main()
