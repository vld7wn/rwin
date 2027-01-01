#!/usr/bin/env python3
"""Stage linked application plus source; runtime packages are NOT redistributed."""
# SPDX-License-Identifier: GPL-3.0-or-later
import argparse
import hashlib
import json
import pathlib
import shutil
import struct
import tempfile

ROOT = pathlib.Path(__file__).resolve().parents[1]
AUTOAR_SHA256 = "838c5306fc38bfaa2f23abe24262f4bf15771e3303fb5dcb74f5b9c7a615dabe"


def require_x64_pe(path):
    # Reject missing, empty, non-PE and non-x64 outputs.
    with path.open("rb") as stream:
        if stream.read(2) != b"MZ":
            raise ValueError(f"Not a PE image: {path}")
        stream.seek(0x3c)
        offset, = struct.unpack("<I", stream.read(4))
        stream.seek(offset)
        if stream.read(4) != b"PE\0\0" or stream.read(2) != b"\x64\x86":
            raise ValueError(f"Not an x86-64 PE image: {path}")


def copy_file(source, dest):
    if not source.is_file():
        raise FileNotFoundError(source)
    dest.parent.mkdir(parents=True, exist_ok=True)
    shutil.copy2(source, dest)


def stage(build, autoar, dest):
    if dest.exists():
        raise FileExistsError(dest)
    pe_files = [
        build / "src/RustExplorer.exe",
        build / "libnautilus-extension/libnautilus-extension-4.dll",
        autoar / "build/gnome-autoar/libgnome-autoar-0-0.dll",
    ]
    for path in pe_files:
        require_x64_pe(path)
    original_autoar = autoar / "gnome-autoar-0.4.5.tar.xz"
    if hashlib.sha256(original_autoar.read_bytes()).hexdigest() != AUTOAR_SHA256:
        raise ValueError("Original Autoar SHA-256 mismatch")
    schema = build / "data/gschemas.compiled"
    if not schema.is_file():
        raise FileNotFoundError(schema)
    # Meson/Ninja's displayed translation target name can differ from the
    # actual file name (nautilus.mo). Use the install manifest first.
    translations = {}
    manifest = build / "meson-info/intro-installed.json"
    if manifest.is_file():
        for source, installed in json.loads(manifest.read_text(encoding="utf-8")).items():
            parts = pathlib.PurePosixPath(installed.replace("\\", "/")).parts
            if len(parts) >= 4 and parts[-3] != "locale" and parts[-4] == "locale" and parts[-2:] == ("LC_MESSAGES", "nautilus.mo"):
                candidate = pathlib.Path(source)
                if candidate.is_file():
                    translations[parts[-3]] = candidate
    for candidate in (build / "po").rglob("*.mo"):
        if candidate.parent.name == "LC_MESSAGES" and candidate.name.startswith("nautilus"):
            translations.setdefault(candidate.parent.parent.name, candidate)
    if "ru" not in translations:
        raise ValueError(f"Russian translation was not built; discovered {sorted(translations)}")
    dest.parent.mkdir(parents=True, exist_ok=True)
    # Construct atomically, publishing no incomplete package on errors.
    with tempfile.TemporaryDirectory(prefix="rustexplorer-stage-", dir=dest.parent) as tmp:
        stage_dir = pathlib.Path(tmp) / "preview"
        stage_dir.mkdir()
        for path in pe_files:
            copy_file(path, stage_dir / "bin" / path.name)
        copy_file(schema, stage_dir / "share/glib-2.0/schemas/gschemas.compiled")
        copy_file(ROOT / "upstream/data/org.gnome.nautilus.gschema.xml",
                  stage_dir / "source/original-schema.gschema.xml")
        for lang, path in sorted(translations.items()):
            copy_file(path, stage_dir / "share/locale" / lang / "LC_MESSAGES/nautilus.mo")
        shutil.copytree(ROOT / "upstream/data/icons/hicolor",
                        stage_dir / "share/icons/hicolor")
        # Include the complete original sources, exact port patches, license
        # and build tools; no unrelated RWin files. Autoar stays LGPL and its
        # original source archive plus applied patches accompany its DLL.
        shutil.copytree(ROOT, stage_dir / "source/nautilus-port",
                        ignore=shutil.ignore_patterns("__pycache__", ".git"))
        copy_file(original_autoar, stage_dir / "source/gnome-autoar-0.4.5.tar.xz")
        copy_file(ROOT / "LICENSE", stage_dir / "LICENSE-Nautilus.txt")
        (stage_dir / "README.txt").write_text(
            "RustExplorer / Nautilus 51.2 - linked Windows x64 development snapshot\n"
            "NOT a release, installer, portable runtime, or trusted-signed build.\n"
            "Requires the compatible existing MSYS2 UCRT64 runtime (GTK4, Libadwaita, "
            "Glycin, GLib, ICU, libarchive and their dependencies).\n"
            "Start bin/RustExplorer.exe from that UCRT64 environment only.\n"
            "The original Nautilus and Autoar sources and port modifications are in source/.\n"
            "No Windows Shell replacement, system settings or registry changes are performed.\n"
            "Не является готовым дистрибутивом: необходимые DLL MSYS2 не вложены.\n"
            "Не устанавливать системно; предназначено для разработки и проверок.\n",
            encoding="utf-8")
        manifests = []
        for path in sorted(stage_dir.rglob("*")):
            if path.is_file():
                digest = hashlib.sha256(path.read_bytes()).hexdigest()
                manifests.append(f"{digest}  {path.relative_to(stage_dir).as_posix()}")
        (stage_dir / "SHA256SUMS.txt").write_text("\n".join(manifests) + "\n", encoding="utf-8")
        stage_dir.rename(dest)
    print(f"Staged linked preview: {dest}; {len(translations)} locales")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--build", type=pathlib.Path, required=True)
    parser.add_argument("--autoar", type=pathlib.Path, required=True)
    parser.add_argument("--out", type=pathlib.Path, required=True)
    args = parser.parse_args()
    stage(args.build.resolve(), args.autoar.resolve(), args.out.resolve())


if __name__ == "__main__":
    main()
