#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
import importlib.util
import pathlib
import unittest

TOOL = pathlib.Path(__file__).resolve().parents[1] / 'tools/plan-local-runtime.py'
spec = importlib.util.spec_from_file_location('plan_local_runtime', TOOL)
plan = importlib.util.module_from_spec(spec)
spec.loader.exec_module(plan)


class PlanTests(unittest.TestCase):
    def test_selected_runtime_files(self):
        for p in ('ucrt64/bin/libgtk-4-1.dll', 'ucrt64/bin/glib-compile-schemas.exe',
                  'ucrt64/share/icons/Adwaita/index.theme', 'ucrt64/lib/gio/modules/libtest.dll',
                  'ucrt64/libexec/gst-plugin-scanner.exe', 'ucrt64/etc/fonts/fonts.conf',
                  'ucrt64/share/licenses/gtk4/COPYING'):
            self.assertTrue(plan.wanted(p), p)

    def test_development_only_files(self):
        for p in ('ucrt64/bin/gcc.exe', 'ucrt64/include/gtk-4/gtk.h', 'ucrt64/lib/libgtk-4.a',
                  'ucrt64/share/doc/gtk4/manual.html'):
            self.assertFalse(plan.wanted(p), p)

    def test_reject_unsafe_paths(self):
        for p in ('../escape', 'ucrt64/bin/../escape', 'ucrt64//bin/f.dll',
                  'ucrt64/bin/C:evil.dll', 'ucrt64/bin/f\\evil.dll', 'ucrt64/bin/f\n.dll', '/ucrt64/bin/f.dll'):
            with self.assertRaises(ValueError, msg=p):
                plan.wanted(p)

    def test_reject_bad_package(self):
        good = 'mingw-w64-ucrt-x86_64-gtk4|4.24.2-1|mingw-w64-ucrt-x86_64-gtk4-4.24.2-1-any.pkg.tar.zst|' + 'a'*64 + '|1000|ucrt64'
        self.assertEqual(len(plan.parse_plan(good)), 1)
        self.assertEqual(len(plan.parse_plan(good.replace('4.24.2-1', '1~4.24.2-1'))), 1)
        for bad in (good.replace('|ucrt64','|mingw64'), good.replace('a'*64,'abc'),
                    good.replace('.pkg.tar.zst','.zip'), good.replace('|1000|','|0|'), good+'\n'+good):
            with self.assertRaises(ValueError):
                plan.parse_plan(bad)

if __name__ == '__main__':
    unittest.main()
