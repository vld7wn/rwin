/* SPDX-License-Identifier: GPL-3.0-or-later */
#include "nautilus-win32-drive-model.h"
#include <stdio.h>
#include <stdlib.h>

static unsigned passed, failed;

static void
expect (const char *label, uint32_t actual, uint32_t expected)
{
    if (actual != expected)
    {
        fprintf (stderr, "%s: expected %08x, got %08x\n", label,
                 (unsigned) expected, (unsigned) actual);
        ++failed;
    }
    else
        ++passed;
}

int
main (void)
{
    const struct { const char *path; uint32_t mask; } examples[] = {
        {NULL, 0},
        {"", 0},
        {"C", 0},
        {"C:", 0},
        {"C:relative", 0},
        {"C:\\folder", 0},
        {"C:/folder", 0},
        {"C://", 0},
        {"C:?", 0},
        {"0:\\", 0},
        {"[:\\", 0},
        {"/", 0},
        {"\\\\server\\share", 0},
        {"\\\\?\\UNC\\server\\share", 0},
        {"\\\\.\\C:\\", 0},
        {"file:///C:/", 0},
        {"C:\\", UINT32_C (1) << 2},
        {"c:/", UINT32_C (1) << 2},
        {"\\\\?\\C:\\", UINT32_C (1) << 2},
        {"\\\\?\\z:\\", UINT32_C (1) << 25},
        {"\\\\?\\C:\\folder", 0},
    };
    for (size_t i = 0; i < sizeof examples / sizeof examples[0]; ++i)
        expect ("root example", nautilus_win32_drive_root_mask (examples[i].path), examples[i].mask);

    for (unsigned int i = 0; i < NAUTILUS_WIN32_DRIVE_COUNT; ++i)
    {
        char root[4] = {0};
        char extended[8] = "\\\\?\\A:\\";
        uint32_t bit = UINT32_C (1) << i;
        expect ("valid index", (uint32_t) nautilus_win32_drive_root (i, root), 1);
        expect ("root NUL terminated", (uint32_t) (root[3] == '\0'), 1);
        expect ("generated root decodes", nautilus_win32_drive_root_mask (root), bit);
        root[0] = (char) ('a' + i);
        root[2] = '/';
        expect ("lowercase slash decodes", nautilus_win32_drive_root_mask (root), bit);
        extended[4] = (char) ('A' + i);
        expect ("extended root decodes", nautilus_win32_drive_root_mask (extended), bit);
        expect ("unrepresented assigned drive", nautilus_win32_missing_drives (bit, 0), bit);
        expect ("GIO suppresses fallback", nautilus_win32_missing_drives (bit, bit), 0);
        expect ("different represented mask", nautilus_win32_missing_drives (bit, ~bit), bit);
        expect ("unassigned excluded", nautilus_win32_missing_drives (0, bit), 0);
    }
    char root[4] = "XYZ";
    expect ("invalid index", (uint32_t) nautilus_win32_drive_root (26, root), 0);
    expect ("invalid index preserves buffer", (uint32_t) (strcmp (root, "XYZ") == 0), 1);
    expect ("large index", (uint32_t) nautilus_win32_drive_root (UINT32_MAX, root), 0);
    expect ("null destination", (uint32_t) nautilus_win32_drive_root (0, NULL), 0);
    expect ("mask range", nautilus_win32_missing_drives (UINT32_MAX, 0), NAUTILUS_WIN32_DRIVE_MASK);
    expect ("all represented", nautilus_win32_missing_drives (NAUTILUS_WIN32_DRIVE_MASK, UINT32_MAX), 0);
    expect ("C and F, GIO represents C", nautilus_win32_missing_drives (0x24, 0x04), 0x20);
    expect ("unassigned high bits", nautilus_win32_missing_drives (0xfc000000u, 0), 0);

    printf ("Drive model: %u passed, %u failed\n", passed, failed);
    return failed ? EXIT_FAILURE : EXIT_SUCCESS;
}
