/* SPDX-License-Identifier: LGPL-2.1-or-later */
#include <stdio.h>
#include "autoar-win32-entry.h"

struct example { const char *path; bool directory; bool allowed; };

int main (void)
{
    const struct example cases[] = {
        {"file.txt", false, true}, {"folder/file.txt", false, true},
        {"./folder/файл.txt", false, true}, {"folder\\file.txt", false, true},
        {"folder/", true, true}, {".", true, true}, {"./", true, true},
        {"folder//file", false, false}, {"folder/", false, false},
        {".", false, false}, {"", false, false}, {NULL, false, false},
        {"/etc/thing", false, false}, {"\\absolute", false, false},
        {"C:\\file.txt", false, false}, {"C:file.txt", false, false},
        {"file.txt:secret", false, false}, {"../escape", false, false},
        {"folder/../escape", false, false}, {"folder/./file", false, false}, {"folder/.", false, false}, {"folder\\..\\escape", false, false},
        {"folder/.. /escape", false, false}, {"folder/name.", false, false},
        {"folder/name ", false, false}, {"folder/CON.txt", false, false},
        {"folder/NUL", false, false}, {"AUX .txt", false, false},
        {"com1.ext", false, false}, {"LPT9", false, false},
        {"COM¹.txt", false, false}, {"LPT²", false, false},
        {"CONIN$", false, false}, {"CONOUT$", false, false},
        {"CLOCK$", false, false}, {"name|value", false, false},
        {"name?value", false, false}, {"name*value", false, false},
        {"name<value", false, false}, {"name>value", false, false},
        {"name\"value", false, false}, {"name\tvalue", false, false},
        {"COM10", false, true}, {"LPT10.txt", false, true},
        {"conference.txt", false, true}, {"русский файл.txt", false, true}
    };
    unsigned failed = 0;
    for (size_t i = 0; i < sizeof cases / sizeof cases[0]; ++i) {
        if (autoar_win32_archive_path_valid(cases[i].path, cases[i].directory) != cases[i].allowed) {
            fprintf(stderr, "case %zu failed: %s\n", i, cases[i].path ? cases[i].path : "(null)");
            ++failed;
        }
    }
    printf("Autoar Windows archive paths: %zu passed, %u failed\n",
           sizeof cases / sizeof cases[0] - failed, failed);
    return failed != 0;
}
