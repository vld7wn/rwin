/* SPDX-License-Identifier: GPL-3.0-or-later */
#include <gio/gio.h>
#include <glib/gstdio.h>
#include "nautilus-win32-star-store.h"

static void
test_persistence_and_move (void)
{
    g_autoptr (GError) error = NULL;
    g_autofree char *dir = g_dir_make_tmp ("rustexplorer-stars-XXXXXX", &error);
    g_assert_no_error (error);
    g_autofree char *path = g_build_filename (dir, "favorites.ini", NULL);
    g_autoptr (NautilusWin32StarStore) store = nautilus_win32_star_store_new (path, &error);
    g_assert_no_error (error);
    g_assert_nonnull (store);

    g_autoptr (GFile) root = g_file_new_for_path (dir);
    g_autoptr (GFile) source = g_file_get_child (root, "Папка");
    g_autoptr (GFile) child = g_file_get_child (source, "a; #.txt");
    g_autoptr (GFile) sibling = g_file_get_child (root, "Папка-old");
    g_autoptr (GFile) dest = g_file_get_child (root, "Новое имя");
    g_autoptr (GFile) dest_child = g_file_get_child (dest, "a; #.txt");
    g_autoptr (GPtrArray) items = g_ptr_array_new ();
    g_ptr_array_add (items, source);
    g_ptr_array_add (items, child);
    g_ptr_array_add (items, child); /* duplicate */
    g_ptr_array_add (items, sibling);
    g_ptr_array_add (items, dest_child); /* collision */
    g_autoptr (GPtrArray) changed = NULL;
    g_assert_true (nautilus_win32_star_store_set (store, items, TRUE, &changed, &error));
    g_assert_no_error (error);
    g_assert_cmpuint (changed->len, ==, 4);
    g_clear_pointer (&changed, g_ptr_array_unref);

    g_clear_pointer (&store, nautilus_win32_star_store_free);
    store = nautilus_win32_star_store_new (path, &error);
    g_assert_no_error (error);
    g_assert_true (nautilus_win32_star_store_contains (store, child));
    g_assert_true (nautilus_win32_star_store_move (store, source, dest, &changed, &error));
    g_assert_no_error (error);
    g_assert_cmpuint (changed->len, ==, 4);
    g_assert_false (nautilus_win32_star_store_contains (store, source));
    g_assert_false (nautilus_win32_star_store_contains (store, child));
    g_assert_true (nautilus_win32_star_store_contains (store, dest));
    g_assert_true (nautilus_win32_star_store_contains (store, dest_child));
    g_assert_true (nautilus_win32_star_store_contains (store, sibling));

    g_clear_pointer (&store, nautilus_win32_star_store_free);
    store = nautilus_win32_star_store_new (path, &error);
    g_assert_no_error (error);
    g_autoptr (GPtrArray) list = nautilus_win32_star_store_list (store);
    g_assert_cmpuint (list->len, ==, 3);
    g_assert_true (nautilus_win32_star_store_set (store, list, FALSE, NULL, &error));
    g_assert_no_error (error);
    g_clear_pointer (&store, nautilus_win32_star_store_free);
    store = nautilus_win32_star_store_new (path, &error);
    g_assert_no_error (error);
    g_autoptr (GPtrArray) empty = nautilus_win32_star_store_list (store);
    g_assert_cmpuint (empty->len, ==, 0);
    g_assert_cmpint (g_remove (path), ==, 0);
    g_assert_cmpint (g_rmdir (dir), ==, 0);
}

static void
test_failure_preserves_state (void)
{
    g_autoptr (GError) error = NULL;
    g_autofree char *dir = g_dir_make_tmp ("rustexplorer-stars-XXXXXX", &error);
    g_assert_no_error (error);
    g_autofree char *path = g_build_filename (dir, "favorites.ini", NULL);
    g_autoptr (NautilusWin32StarStore) store = nautilus_win32_star_store_new (path, &error);
    g_assert_no_error (error);

    /* A directory in place of the storage file forces an atomic-write failure. */
    g_assert_cmpint (g_mkdir (path, 0700), ==, 0);
    g_autoptr (GFile) root = g_file_new_for_path (dir);
    g_autoptr (GPtrArray) items = g_ptr_array_new ();
    g_ptr_array_add (items, root);
    g_assert_false (nautilus_win32_star_store_set (store, items, TRUE, NULL, &error));
    g_assert_nonnull (error);
    g_clear_error (&error);
    g_assert_false (nautilus_win32_star_store_contains (store, root));
    g_assert_cmpint (g_rmdir (path), ==, 0);

    g_assert_true (g_file_set_contents (path, "[Stars]\nVersion=999\nUris=\n", -1, &error));
    g_assert_no_error (error);
    g_autoptr (NautilusWin32StarStore) corrupt = nautilus_win32_star_store_new (path, &error);
    g_assert_null (corrupt);
    g_assert_nonnull (error);
    g_clear_error (&error);
    g_autofree char *data = NULL;
    g_assert_true (g_file_get_contents (path, &data, NULL, &error));
    g_assert_no_error (error);
    g_assert_cmpstr (data, ==, "[Stars]\nVersion=999\nUris=\n");
    g_assert_cmpint (g_remove (path), ==, 0);
    g_assert_cmpint (g_rmdir (dir), ==, 0);
}

int
main (int argc, char **argv)
{
    g_test_init (&argc, &argv, NULL);
    g_test_add_func ("/rustexplorer/favorites/persistence-and-move", test_persistence_and_move);
    g_test_add_func ("/rustexplorer/favorites/failure-preserves-state", test_failure_preserves_state);
    return g_test_run ();
}
