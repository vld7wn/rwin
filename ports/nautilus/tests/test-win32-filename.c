/* SPDX-License-Identifier: GPL-3.0-or-later */
#include "nautilus-win32-filename.h"
#include <stdio.h>
#include <stdlib.h>

static unsigned passed, failed;

static void
expect (const char *label, const char *name, NautilusWin32FilenameResult expected)
{
    NautilusWin32FilenameResult actual = nautilus_win32_filename_check (name);
    if (actual != expected)
    {
        fprintf (stderr, "%s: expected %d, got %d\n", label, expected, actual);
        ++failed;
    }
    else
        ++passed;
}

int
main (void)
{
    const struct { const char *name; NautilusWin32FilenameResult expected; } cases[] = {
        {NULL, NAUTILUS_WIN32_FILENAME_INVALID},
        {"", NAUTILUS_WIN32_FILENAME_INVALID},
        {"report.txt", NAUTILUS_WIN32_FILENAME_OK},
        {"Документ.txt", NAUTILUS_WIN32_FILENAME_OK},
        {"测试文件.txt", NAUTILUS_WIN32_FILENAME_OK},
        {"😀.png", NAUTILUS_WIN32_FILENAME_OK},
        {".gitignore", NAUTILUS_WIN32_FILENAME_OK},
        {" leading space", NAUTILUS_WIN32_FILENAME_OK},
        {"a b.txt", NAUTILUS_WIN32_FILENAME_OK},
        {"a.", NAUTILUS_WIN32_FILENAME_TRAILING},
        {"a ", NAUTILUS_WIN32_FILENAME_TRAILING},
        {" ", NAUTILUS_WIN32_FILENAME_TRAILING},
        {".", NAUTILUS_WIN32_FILENAME_TRAILING},
        {"..", NAUTILUS_WIN32_FILENAME_TRAILING},
        {"a/b", NAUTILUS_WIN32_FILENAME_INVALID},
        {"a\\b", NAUTILUS_WIN32_FILENAME_INVALID},
        {"a:b", NAUTILUS_WIN32_FILENAME_INVALID},
        {"a*b", NAUTILUS_WIN32_FILENAME_INVALID},
        {"a?b", NAUTILUS_WIN32_FILENAME_INVALID},
        {"a\"b", NAUTILUS_WIN32_FILENAME_INVALID},
        {"a<b", NAUTILUS_WIN32_FILENAME_INVALID},
        {"a>b", NAUTILUS_WIN32_FILENAME_INVALID},
        {"a|b", NAUTILUS_WIN32_FILENAME_INVALID},
        {"a\x01" "b", NAUTILUS_WIN32_FILENAME_INVALID},
        {"a\x1f" "b", NAUTILUS_WIN32_FILENAME_INVALID},
        {"CON", NAUTILUS_WIN32_FILENAME_RESERVED},
        {"con.txt", NAUTILUS_WIN32_FILENAME_RESERVED},
        {"PrN.doc", NAUTILUS_WIN32_FILENAME_RESERVED},
        {"AUX .txt", NAUTILUS_WIN32_FILENAME_RESERVED},
        {"NUL.tar.gz", NAUTILUS_WIN32_FILENAME_RESERVED},
        {"COM1", NAUTILUS_WIN32_FILENAME_RESERVED},
        {"com9.txt", NAUTILUS_WIN32_FILENAME_RESERVED},
        {"LPT1.png", NAUTILUS_WIN32_FILENAME_RESERVED},
        {"lpt9", NAUTILUS_WIN32_FILENAME_RESERVED},
        {"COM¹.txt", NAUTILUS_WIN32_FILENAME_RESERVED},
        {"COM².txt", NAUTILUS_WIN32_FILENAME_RESERVED},
        {"LPT³.txt", NAUTILUS_WIN32_FILENAME_RESERVED},
        {"CONIN$", NAUTILUS_WIN32_FILENAME_RESERVED},
        {"conout$.txt", NAUTILUS_WIN32_FILENAME_RESERVED},
        {"COM10", NAUTILUS_WIN32_FILENAME_OK},
        {"LPT0", NAUTILUS_WIN32_FILENAME_OK},
        {"nulled.txt", NAUTILUS_WIN32_FILENAME_OK},
        {"CONSOLE", NAUTILUS_WIN32_FILENAME_OK},
        {"a ", NAUTILUS_WIN32_FILENAME_OK}, /* NBSP is not ASCII space */
        {"\x80", NAUTILUS_WIN32_FILENAME_INVALID},
        {"\xc0\xaf", NAUTILUS_WIN32_FILENAME_INVALID},
        {"\xe2\x82", NAUTILUS_WIN32_FILENAME_INVALID},
        {"\xed\xa0\x80", NAUTILUS_WIN32_FILENAME_INVALID},
        {"\xf4\x90\x80\x80", NAUTILUS_WIN32_FILENAME_INVALID},
        {"\xf0\x80\x80\x80", NAUTILUS_WIN32_FILENAME_INVALID},
    };
    for (size_t i = 0; i < sizeof cases / sizeof cases[0]; ++i)
        expect ("table case", cases[i].name, cases[i].expected);

    char ascii[257];
    memset (ascii, 'a', 256);
    ascii[255] = 0;
    expect ("255 ASCII units", ascii, NAUTILUS_WIN32_FILENAME_OK);
    ascii[255] = 'a';
    ascii[256] = 0;
    expect ("256 ASCII units", ascii, NAUTILUS_WIN32_FILENAME_TOO_LONG);

    char cyrillic[513];
    for (size_t i = 0; i < 256; ++i)
        memcpy (cyrillic + i*2, "\xd0\xb0", 2);
    cyrillic[510] = 0;
    expect ("255 Cyrillic units, 510 bytes", cyrillic, NAUTILUS_WIN32_FILENAME_OK);
    cyrillic[510] = (char) 0xd0;
    cyrillic[512] = 0;
    expect ("256 Cyrillic units", cyrillic, NAUTILUS_WIN32_FILENAME_TOO_LONG);

    char emoji[513];
    for (size_t i = 0; i < 128; ++i)
        memcpy (emoji + i*4, "\xf0\x9f\x98\x80", 4);
    emoji[508] = 'a';
    emoji[509] = 0;
    expect ("127 emoji + a = 255 units", emoji, NAUTILUS_WIN32_FILENAME_OK);
    memcpy (emoji + 508, "\xf0\x9f\x98\x80", 4);
    emoji[512] = 0;
    expect ("128 emoji = 256 units", emoji, NAUTILUS_WIN32_FILENAME_TOO_LONG);

    printf ("%u passed, %u failed\n", passed, failed);
    return failed ? EXIT_FAILURE : EXIT_SUCCESS;
}
