#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Build the original LGPL library, not an archive API stub. Runner or an
# existing UCRT64 development environment; nothing installed on the user's PC
# by invoking this script in CI. Requires existing gcc/meson/ninja/libarchive.
set -euo pipefail

if [[ ${MSYSTEM:-} != UCRT64 ]]; then
  printf '%s\n' 'Run only in an MSYS2 UCRT64 development environment.' >&2
  exit 1
fi
if pkg-config --exists gnome-autoar-0; then
  printf '%s\n' 'Refusing to overwrite an existing Autoar library. Use a clean CI environment.' >&2
  exit 1
fi

script_dir="$(cd -- "$(dirname -- "$0")" && pwd)"
work="${1:?Specify a new dependency build directory}"
mkdir -- "$work"
work="$(cd "$work" && pwd)"
cd "$work"

archive=gnome-autoar-0.4.5.tar.xz
curl --fail --location --retry 3 --output "$archive" \
  "https://download.gnome.org/sources/gnome-autoar/0.4/$archive"
printf '%s  %s\n' '838c5306fc38bfaa2f23abe24262f4bf15771e3303fb5dcb74f5b9c7a615dabe' "$archive" | sha256sum --check
tar -xf "$archive"
# This patch fixes an actual UCRT64 compiler error in the original library.
git -C gnome-autoar-0.4.5 init -q
fix="$script_dir/../dependency-patches/autoar-0001-win32-extractor-compile.patch"
git -C gnome-autoar-0.4.5 -c core.autocrlf=false apply --check "$fix"
git -C gnome-autoar-0.4.5 -c core.autocrlf=false apply "$fix"
fix="$script_dir/../dependency-patches/autoar-0002-win32-entry-validation.patch"
git -C gnome-autoar-0.4.5 -c core.autocrlf=false apply --check "$fix"
git -C gnome-autoar-0.4.5 -c core.autocrlf=false apply "$fix"
gcc -std=c11 -Wall -Wextra -Wpedantic -Werror -Ignome-autoar-0.4.5/gnome-autoar   "$script_dir/../tests/test-autoar-win32-path.c" -o test-autoar-win32-path.exe
./test-autoar-win32-path.exe

# The UCRT64 prefix here is the isolated CI runner environment. Use the
# original dynamic library with its own LGPL attribution and source.
meson setup build gnome-autoar-0.4.5 --prefix="$(cygpath -m "$MINGW_PREFIX")" \
  -Dgtk=false -Dintrospection=disabled -Dvapi=false -Dtests=false -Dgtk_doc=false \
  --buildtype=debugoptimized --wrap-mode=nodownload
meson compile -C build
meson install -C build
pkg-config --atleast-version=0.4.4 gnome-autoar-0
pkg-config --modversion gnome-autoar-0
