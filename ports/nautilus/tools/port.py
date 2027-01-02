#!/usr/bin/env python3
"""Verify the frozen upstream tree, apply the port patches and run host tests."""
# SPDX-License-Identifier: GPL-3.0-or-later
import argparse
import hashlib
import json
import os
from pathlib import Path, PurePosixPath
import shutil
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
UPSTREAM = ROOT / "upstream"
MANIFEST = ROOT / "upstream-manifest.json"
PATCHES = (
    "0001-win32-startup-and-posix-guards.patch",
    "0002-win32-filename-validation.patch",
    "0003-win32-location-completion.patch",
    "0004-win32-gio-volume-monitor.patch",
    "0005-win32-known-folders.patch",
    "0006-win32-drive-discovery.patch",
    "0007-win32-xdg-portal-split.patch",
    "0008-win32-native-file-properties.patch",
    "0009-win32-persistent-favorites.patch",
    "0010-win32-shell-thumbnails.patch",
    "0011-win32-recycle-bin.patch",
    "0012-win32-preferences-startup.patch",
    "0013-blueprint-utf8.patch",
    "0014-glib-unsigned-types.patch",
    "0015-portable-test-fixtures.patch",
    "0016-portable-extension-search.patch",
    "0017-win32-archive-types-permission-tests.patch",
    "0018-win32-bookmark-monitor.patch",
    "0019-win32-native-symlinks.patch",
    "0020-win32-serialized-bookmark-writes.patch",
    "0021-win32-reparse-aware-link-tests.patch",
    "0022-win32-bookmark-sharing-retry.patch",
    "0023-win32-network-place-readiness.patch",
    "0024-win32-recycle-bin-native-adapter.patch",
    "0025-win32-recycle-bin-gio-view.patch",
    "0026-win32-recycle-bin-exact-name-monitor.patch",
    "0027-win32-recycle-operation-boundary.patch",
    "0028-win32-populated-trash-gui-fixture.patch",
    "0029-win32-canonical-recycle-capture.patch",
    "0030-win32-native-trash-undo-redo.patch",
    "0031-win32-session-bus-free-launch.patch",
    "0032-win32-native-type-icons.patch",
)
EXPECTED_COMMIT = "e77b8eed669fa68aad6dc50d86e2f971fe591b67"
EXPECTED_TREE = "1e3295f38644947223c54c4df55aed07494c8cc3"


def git_hash(kind, raw):
    return hashlib.sha1(f"{kind} {len(raw)}\0".encode("ascii") + raw).hexdigest()


def tree_hash(node):
    payload = bytearray()
    for name, value in sorted(node.items(), key=lambda e: (e[0] + ("/" if isinstance(e[1], dict) else "")).encode("utf-8")):
        if isinstance(value, dict):
            mode, digest = "40000", tree_hash(value)
        else:
            mode, digest = value
        payload.extend(f"{mode} {name}\0".encode("utf-8"))
        payload.extend(bytes.fromhex(digest))
    return git_hash("tree", payload)


def verify(upstream=UPSTREAM):
    manifest = json.loads(MANIFEST.read_text(encoding="utf-8"))
    if manifest["commit"] != EXPECTED_COMMIT or manifest["tree"] != EXPECTED_TREE:
        raise ValueError("unexpected upstream identity")
    files = manifest["files"]
    if len(files) != 565:
        raise ValueError("unexpected manifest file count")
    entries = {}
    tree = {}
    for entry in files:
        name = entry["path"]
        rel = PurePosixPath(name)
        if rel.is_absolute() or ".." in rel.parts or rel.as_posix() != name or name in entries:
            raise ValueError(f"unsafe or duplicate path: {name}")
        path = upstream.joinpath(*rel.parts)
        if path.is_symlink() or not path.is_file() or entry["mode"] not in ("100644", "100755"):
            raise ValueError(f"not a regular upstream blob: {name}")
        data = path.read_bytes()
        if len(data) != entry["size"] or git_hash("blob", data) != entry["sha"]:
            raise ValueError(f"upstream blob mismatch: {name}")
        entries[name] = entry
        node = tree
        for part in rel.parts[:-1]:
            node = node.setdefault(part, {})
        node[rel.name] = (entry["mode"], entry["sha"])
    actual = {p.relative_to(upstream).as_posix() for p in upstream.rglob("*") if p.is_file() or p.is_symlink()}
    if actual != set(entries):
        raise ValueError(f"upstream inventory mismatch: missing={set(entries)-actual}, extra={actual-set(entries)}")
    digest = tree_hash(tree)
    if digest != EXPECTED_TREE:
        raise ValueError(f"upstream tree mismatch: {digest}")
    print(f"Verified {len(entries)}/{len(entries)} upstream blobs; Git tree {digest}", flush=True)
    return entries


def fetch():
    """Fetch only the pinned original source; verify every blob before publishing it."""
    if UPSTREAM.exists() or UPSTREAM.is_symlink():
        verify()
        return
    with tempfile.TemporaryDirectory(prefix="rustexplorer-fetch-", dir=ROOT) as tmp:
        repo = Path(tmp) / "repo"
        source = Path(tmp) / "source"
        subprocess.run(["git", "init", "-q", str(repo)], check=True)
        subprocess.run(["git", "-C", str(repo), "fetch", "--depth=1", "--no-tags",
                        "https://github.com/GNOME/nautilus.git", "refs/tags/51.2"], check=True)
        def git(*args):
            return subprocess.check_output(["git", "-C", str(repo), *args])
        # Avoid revision-peeling braces in argv: MSYS2 git invoked from a
        # native Windows Python can strip them during command-line conversion.
        fetched = git("rev-parse", "FETCH_HEAD").decode().strip()
        kind = git("cat-file", "-t", fetched).decode().strip()
        if kind == "tag":
            first_lines = git("cat-file", "-p", fetched).splitlines()[:2]
            if len(first_lines) != 2 or first_lines[1] != b"type commit" or not first_lines[0].startswith(b"object "):
                raise ValueError("unexpected upstream tag object")
            fetched = first_lines[0].split()[1].decode("ascii")
        elif kind != "commit":
            raise ValueError("unexpected upstream object type")
        if fetched != EXPECTED_COMMIT:
            raise ValueError("upstream tag does not resolve to the pinned commit")
        first_line = git("cat-file", "-p", fetched).splitlines()[0]
        if first_line != b"tree " + EXPECTED_TREE.encode("ascii"):
            raise ValueError("upstream Git tree differs from the pinned tree")
        source.mkdir()
        # Read names from the verified Git tree, and bytes directly from Git,
        # without checkout filters or CRLF conversion.
        for item in git("ls-tree", "-r", "-z", EXPECTED_COMMIT).split(b"\0"):
            if not item:
                continue
            meta, raw_name = item.split(b"\t", 1)
            mode, kind, oid = meta.decode("ascii").split()
            name = raw_name.decode("utf-8")
            rel = PurePosixPath(name)
            if kind != "blob" or mode not in ("100644", "100755") or rel.is_absolute() or ".." in rel.parts:
                raise ValueError(f"unexpected upstream tree entry: {name}")
            target = source.joinpath(*rel.parts)
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_bytes(git("cat-file", "blob", oid))
            if os.name != "nt":
                target.chmod(0o755 if mode == "100755" else 0o644)
        verify(source)
        if UPSTREAM.exists() or UPSTREAM.is_symlink():
            raise FileExistsError(f"Refusing to overwrite: {UPSTREAM}")
        source.rename(UPSTREAM)
        print(f"Fetched verified upstream: {UPSTREAM}", flush=True)


def prepare(destination):
    entries = verify()
    if destination.is_symlink():
        raise FileExistsError(f"Refusing to overwrite: {destination}")
    destination = destination.resolve()
    if destination.exists() or destination.is_symlink():
        raise FileExistsError(f"Refusing to overwrite: {destination}")
    if destination == ROOT or ROOT in destination.parents:
        # Keep the frozen source and delivered patch set free of build output.
        raise ValueError("Choose an output path outside ports/nautilus")
    destination.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="rustexplorer-prepare-", dir=destination.parent) as tmp:
        work = Path(tmp) / "source"
        shutil.copytree(UPSTREAM, work)
        if os.name != "nt":
            for entry in entries.values():
                (work / entry["path"]).chmod(0o755 if entry["mode"] == "100755" else 0o644)
        subprocess.run(["git", "init", "-q", str(work)], check=True)
        for patch in PATCHES:
            path = ROOT / "patches" / patch
            if b"\r\n" in path.read_bytes():
                raise ValueError(f"Patch line endings were converted to CRLF: {path}; restore exact Git blob (LF)")
            subprocess.run(["git", "-C", str(work), "-c", "core.autocrlf=false", "apply", "--check", str(path)], check=True)
            subprocess.run(["git", "-C", str(work), "-c", "core.autocrlf=false", "apply", str(path)], check=True)
            print(f"Applied {patch}", flush=True)
        shutil.rmtree(work / ".git")
        if destination.exists() or destination.is_symlink():
            raise FileExistsError(f"Refusing to overwrite: {destination}")
        work.rename(destination)
    return destination


def test(compiler):
    with tempfile.TemporaryDirectory(prefix="rustexplorer-test-") as tmp:
        source = prepare(Path(tmp) / "source")
        for name in ("test-win32-filename", "test-win32-drive-model"):
            binary = Path(tmp) / (name + (".exe" if os.name == "nt" else ""))
            subprocess.run([compiler, "-std=c11", "-Wall", "-Wextra", "-Wpedantic", "-Werror",
                            "-I" + str(source / "src"),
                            str(ROOT / "tests" / (name + ".c")),
                            "-o", str(binary)], check=True)
            subprocess.run([str(binary)], check=True)
        binary = Path(tmp) / ("test-win32-type-icon.exe" if os.name == "nt" else "test-win32-type-icon")
        libs = ["-lshell32", "-lole32", "-luuid", "-lgdi32", "-luser32"] if os.name == "nt" else []
        subprocess.run([compiler, "-std=c11", "-Wall", "-Wextra", "-Wpedantic", "-Werror",
                        "-I" + str(source / "src"),
                        str(source / "src" / "nautilus-win32-type-icon.c"),
                        str(ROOT / "tests" / "test-win32-type-icon.c"),
                        *libs, "-o", str(binary)], check=True)
        subprocess.run([str(binary)], check=True)


def test_glib(compiler):
    import shlex
    with tempfile.TemporaryDirectory(prefix="rustexplorer-glib-test-") as tmp:
        source = prepare(Path(tmp) / "source")
        flags = shlex.split(subprocess.check_output(["pkg-config", "--cflags", "gio-2.0"], text=True))
        libs = shlex.split(subprocess.check_output(["pkg-config", "--libs", "gio-2.0"], text=True))
        binary = Path(tmp) / ("test-stars.exe" if os.name == "nt" else "test-stars")
        subprocess.run([compiler, "-std=c11", "-Wall", "-Wextra", "-Wpedantic", "-Werror",
                        "-I" + str(source / "src"), *flags,
                        str(source / "src" / "nautilus-win32-star-store.c"),
                        str(ROOT / "tests" / "test-win32-star-store.c"), *libs,
                        "-o", str(binary)], check=True)
        subprocess.run([str(binary)], check=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    subs = parser.add_subparsers(dest="command", required=True)
    subs.add_parser("verify")
    subs.add_parser("fetch")
    p = subs.add_parser("prepare")
    p.add_argument("--out", type=Path, required=True)
    t = subs.add_parser("test")
    t.add_argument("--cc", default=os.environ.get("CC", "gcc"))
    t = subs.add_parser("test-glib")
    t.add_argument("--cc", default=os.environ.get("CC", "gcc"))
    args = parser.parse_args()
    if args.command == "verify":
        verify()
    elif args.command == "fetch":
        fetch()
    elif args.command == "prepare":
        print(f"Patched source: {prepare(args.out)}")
    elif args.command == "test":
        test(args.cc)
    else:
        test_glib(args.cc)


if __name__ == "__main__":
    main()
