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

    def test_iso_aliases_are_copies_not_tar_entries(self):
        base = 'ucrt64/share/locale/ru/LC_MESSAGES/'
        files = [base + n for n in ('iso_3166.mo', 'iso_3166-1.mo', 'iso_639_3.mo', 'iso_639-3.mo', 'iso_4217.mo')]
        extract, copies = plan.split_archive_files(plan.ISO_CODES, files)
        self.assertEqual(extract, sorted([base + n for n in ('iso_3166-1.mo', 'iso_639-3.mo', 'iso_4217.mo')]))
        self.assertEqual(copies, [(base+'iso_3166-1.mo', base+'iso_3166.mo'), (base+'iso_639-3.mo', base+'iso_639_3.mo')])
        self.assertEqual(set(extract) | {dst for _, dst in copies}, set(files))

    def test_iso_alias_requires_canonical(self):
        with self.assertRaises(ValueError):
            plan.split_archive_files(plan.ISO_CODES, ['ucrt64/share/locale/ru/LC_MESSAGES/iso_639.mo'])

    def test_iso_aliases_only_for_iso_codes(self):
        files = ['ucrt64/share/locale/ru/LC_MESSAGES/iso_639.mo']
        self.assertEqual(plan.split_archive_files('other-package', files), (files, []))

    def test_iso_alias_paths_validated(self):
        for locale in ('..', 'ru space'):
            with self.assertRaises(ValueError):
                plan.split_archive_files(plan.ISO_CODES, [f'ucrt64/share/locale/{locale}/LC_MESSAGES/iso_639.mo'])

    def test_legacy_cli_receives_relative_runtime_paths(self):
        # Regression for tar -T and C++ filesystem conversion under a Unicode
        # parent. Windows CI additionally executes the script in that path.
        cmd = (TOOL.parent / 'Prepare-RustExplorerRuntime.cmd').read_text(encoding='ascii')
        self.assertIn(r'pushd "%DEST%" || goto fail', cmd)
        self.assertIn(r'set "FILELIST=..\runtime-file-lists\%PACKAGE%.txt"', cmd)
        self.assertIn(r'tar.exe" -xf "downloads\%FILENAME%" -T "%FILELIST%"', cmd)
        self.assertIn(r'--output "downloads\%FILENAME%"', cmd)
        self.assertIn(r'"ucrt64\bin\update-mime-database.exe" "ucrt64\share\mime"', cmd)
        self.assertIn('if defined IN_RUNTIME popd', cmd)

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
