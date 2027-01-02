/* SPDX-License-Identifier: GPL-3.0-or-later */
#include "nautilus-win32-type-icon.h"
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static unsigned passed, failed;
#define CHECK(expr) do { if (expr) passed++; else { failed++; \
    fprintf (stderr, "FAIL line %d: %s\n", __LINE__, #expr); } } while (0)

int
main (void)
{
    char ext[NAUTILUS_WIN32_ICON_EXTENSION_MAX + 1] = {0};
    CHECK (nautilus_win32_icon_extension ("Application.EXE", ext) && strcmp (ext, "exe") == 0);
    CHECK (nautilus_win32_icon_extension ("test.MsIxBuNdLe", ext) && strcmp (ext, "msixbundle") == 0);
    CHECK (nautilus_win32_icon_extension ("\xd1\x82\xd0\xb5\xd1\x81\xd1\x82.docx", ext));
    CHECK (nautilus_win32_icon_extension ("report.v2.XLSX", ext));
    CHECK (nautilus_win32_icon_extension ("link.LNK", ext));
    CHECK (!nautilus_win32_icon_extension ("photo.png", ext));
    CHECK (!nautilus_win32_icon_extension ("notes.txt", ext));
    CHECK (!nautilus_win32_icon_extension (".exe", ext));
    CHECK (!nautilus_win32_icon_extension ("file", ext));
    CHECK (!nautilus_win32_icon_extension ("file.exe.", ext));
    CHECK (!nautilus_win32_icon_extension ("file.exe ", ext));
    CHECK (!nautilus_win32_icon_extension ("file.exe.txt", ext));
    CHECK (!nautilus_win32_icon_extension ("C:\\folder\\file.exe", ext));
    CHECK (!nautilus_win32_icon_extension ("relative/file.exe", ext));
    CHECK (!nautilus_win32_icon_extension ("file:stream.exe", ext));
    CHECK (!nautilus_win32_icon_extension ("file.abcdefghijklmnopq", ext));
    CHECK (!nautilus_win32_icon_extension (NULL, ext));
    CHECK (!nautilus_win32_icon_extension ("file.exe", NULL));

    /* transparent, opaque, half-alpha, inverted legacy mask */
    uint8_t black[] = {0,0,0,9, 20,30,40,0, 64,32,8,0, 255,255,255,0};
    const uint8_t white[] = {255,255,255,9, 20,30,40,255, 191,159,135,255, 0,0,0,0};
    const uint8_t expected[] = {0,0,0,0, 20,30,40,255, 64,32,8,128, 255,255,255,255};
    CHECK (nautilus_win32_icon_composite (black, white, sizeof black, 2));
    CHECK (memcmp (black, expected, sizeof black) == 0);
    CHECK (!nautilus_win32_icon_composite (black, white, sizeof black-1, 2));
    CHECK (!nautilus_win32_icon_composite (black, white, sizeof black, 0));
    CHECK (!nautilus_win32_icon_composite (black, white, sizeof black, 257));
    CHECK (!nautilus_win32_icon_composite (black, black, sizeof black, 2));
    CHECK (!nautilus_win32_icon_composite (NULL, white, sizeof black, 2));
#ifdef _WIN32
    CHECK (nautilus_win32_icon_load ("../exe", 32) == NULL);
    CHECK (nautilus_win32_icon_load ("exe", 0) == NULL);
    CHECK (nautilus_win32_icon_load ("exe", 257) == NULL);
    for (unsigned size = 16; size <= 64; size *= 2)
    {
        uint8_t *pixels = nautilus_win32_icon_load ("exe", size);
        CHECK (pixels != NULL);
        if (pixels)
        {
            bool valid = true, nonempty = false;
            for (size_t i = 0; i < (size_t) size * size * 4; i += 4)
            {
                if (pixels[i] > pixels[i+3] || pixels[i+1] > pixels[i+3] ||
                    pixels[i+2] > pixels[i+3])
                    valid = false;
                nonempty |= pixels[i+3] != 0;
            }
            CHECK (valid && nonempty);
            free (pixels);
        }
    }
    if (!failed)
        puts ("Native Windows association icon extracted at 16/32/64px; no selected file opened");
#endif
    printf ("Type icon model: %u passed, %u failed\n", passed, failed);
    return failed ? EXIT_FAILURE : EXIT_SUCCESS;
}
