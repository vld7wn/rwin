# RustExplorer: Windows-порт Nautilus 51.2
Дата: 01.01.2027. Контрольная точка исходников 0.7, не исполняемый релиз.

## Исходная база

- GNOME Nautilus 51.2, исходный тег 51.2, коммит
  e77b8eed669fa68aad6dc50d86e2f971fe591b67.
- Git-дерево 1e3295f38644947223c54c4df55aed07494c8cc3.
- Источник: официальный GitHub-зеркальный репозиторий GNOME/nautilus.
- Проверены 565/565 файлов (размер и Git blob SHA-1), включая po/ru.po,
  UI-ресурсы и оригинальные уведомления об авторстве.
- Ранее созданные на недоступном ноутбуке патчи не восстанавливались
  из памяти. Три патча 0.1 сохранены без изменений; четыре добавлены в 0.2.
- Оригинальный тег содержит подпись, но GitHub сообщает unknown_key;
  проверено совпадение содержимого с зафиксированным деревом, а не
  независимая криптографическая подлинность подписанта.

## Патчи 0.1 (сохранены)

1. 0001 — запуск и платформенные ограждения: убрать неиспользуемый
   GDesktopAppInfo из main; проверять getuid только вне Win32; не
   компилировать Linux autorun helper под Windows; не использовать
   pathconf/O_PATH/fstatfs для Linux autofs в Win32. Windows byte budget
   возвращает -1, поскольку пределы NTFS измеряются не в UTF-8 байтах.
2. 0002 — локальные имена Win32: недопустимые ASCII-символы, зарезервированные
   устройства (включая расширения и COM/LPT с надстрочными цифрами),
   концевые пробелы/точки, строгое UTF-8 и подсчёт UTF-16 (255 code units
   как верхняя граница NTFS/FAT для компонента). Ошибки переведены на русский.
   В Windows локальный валидатор не обрезает пробелы молча. Linux и
   нелокальные протоколы сохраняют прежнюю нормализацию. Реальный предел
   другого тома, полный путь и ACL проверяются I/O; пакетное переименование
   и конфликтное автогенерирование имён ещё требуют отдельной адаптации.
3. 0003 — адресная строка: обе формы разделителей Win32, сохранение
   разделителя при автодополнении, абсолютные пути и URI. Drive-relative
   C:relative, длинные пути, UNC и файловые URI требуют живых тестов.

## Новые патчи 0.2

4. 0004 — разделение GIO Unix / Windows:
   - gio-unix-2.0 требуется Meson только вне Windows.
   - В Windows удерживается GVolumeMonitor вместо GUnixMountMonitor.
   - GLib Unix SIGINT callback компилируется лишь вне Windows. Штатное
     закрытие GTK-окон сохранено. Windows console handler не реализован.
   - Linux-действие GNOME Disks в свойствах тома скрывается на Win32;
     нативный экран управления дисками ещё не подключён.
   - Убран неиспользуемый gdesktopappinfo.h из program-choosing;
     GIO/GTK chooser остался оригинальным.
5. 0005 — Windows Known Folders:
   - общий адаптер пропускает Linux-вызовы в GLib, на Windows использует
     SHGetKnownFolderPath (KF_FLAG_DONT_VERIFY, current user), освобождает
     Unicode-буфер CoTaskMemFree, преобразует UTF-16 в UTF-8.
   - Восемь прямых соответствий: Desktop, Documents, Downloads, Music,
     Pictures, Public, Templates, Videos. Для остальных типов, например
     Projects, сохранён GLib fallback. При ошибке прямого соответствия
     возвращается NULL, а не угаданный путь.
   - Пути кэшируются один раз на процесс; изменение перенаправления требует
     перезапуска. Никаких папок адаптер не создаёт. Сохранены штатные
     g_get_home_dir для Home, структура панели и пользовательские закладки.
   - Подключено к определению специальной папки, иконкам закладок,
     рабочему столу, шаблонам и LocalSearch. Не производится принудительное
     создание закладок в чужом GTK-профиле; добавление стандартного
     набора закладок Windows — отдельная задача.
   - Добавлены только Windows-библиотеки Shell32, Ole32, UUID.
6. 0006 — логические диски:
   - GetLogicalDrives возвращает маску букв A–Z. Оригинальные GIO-строки
     сохраняют название и возможности монтирования/извлечения.
   - Для отсутствующих букв добавляется навигационная строка в
     существующий раздел томов Nautilus. Дедупликация по точному корню
     диска (включая обе формы разделителя и расширенный корень).
     UNC-алиасы, разделы без букв и перепривязанные тома не сравниваются
     по уникальному идентификатору тома.
   - Fallback: буква и общий значок, без ложного обещания извлечения
     или переключения тома, без запроса метки/обращения к содержимому диска.
   - GIO volume/drive/mount signals сохраняются. Дополнительная
     коалесцированная проверка маски каждые 3 секунды на sidebar Windows:
     перестройка лишь при изменении ненулевой маски, нулевой ответ не
     стирает последний результат. Таймер очищается в dispose.
     Поведение hotplug на реальной системе не проверено.
7. 0007 — отделение XDG-порталов:
   - libgxdp (включая subproject), libportal и libportal-gtk4 требуются
     только вне Windows; XDG portal D-Bus codegen и portal sources
     также выключены на Windows.
   - Прямо объявлены GIO и GLib в зависимостях libnautilus.
   - NautilusAppChooser сохранён для Windows, Linux Flatpak-ветка
     с порталом не компилируется.
   - Убраны регистрация XDG-портала и Wayland setup только в native Win32.
     Предикат upstream is_sandboxed касается XDG/Flatpak, не Windows
     sandbox security.
   - Отправка почты с вложениями и смена обоев временно выключены
     на Windows до нативной реализации. Существующие UI templates
     скрывают отключённые действия; fallback сообщает о недоступности.
     Добавлена русская строка. Windows Shell и рабочий стол не меняются.
   - Остальные D-Bus-подсистемы Nautilus ещё требуют проверки.

## Проверки

- Все Git blobs и Git tree совпадают, оригинальная копия не модифицирована.
- Все 7 патчей чисто применяются с нуля к повторно созданной копии.
- C11, GCC 14.2.0, -Wall -Wextra -Wpedantic -Werror:
  56/56 (Windows filename validator), 263/263 (logical drive model).
  Итого 319/319 проверок переносимой логики на Linux.
- ASan + UBSan: предыдущие 56/56 и новые 263/263 при
  ASAN_OPTIONS=detect_leaks=0 (LeakSanitizer в среде недоступен из-за ptrace).
- git diff --check: без ошибок whitespace.
- Тесты НЕ проверяют Windows API, GTK, GUI, NTFS, Shell Known Folders,
  реальное изменение букв дисков или выполнение оконных действий.
- Среда Linux x86_64. GCC и Python есть; Meson, Ninja, GTK4, GLib,
  Libadwaita и MinGW cross GCC отсутствуют. Ничего не установлено.
- Нативные DLL, GNU gettext и русские строки в запущенном GUI НЕ проверены.
- 0.2 — исходный архив восстановления и коммит 8fe559daf6a708162994f11cd34302b4b4026cb8 в отдельной ветке feature/rustexplorer-nautilus-51.2. Main не изменён.

## Конфигурация зависимостей

Из оригинального meson.build четыре Linux-specific зависимости теперь
условны: gio-unix-2.0, libgxdp, libportal, libportal-gtk4.
Это проверенное изменение конфигурации исходников, НЕ успешный Meson configure.

Остались обязательные:
- Meson >=0.60, Blueprint Compiler >=0.19.
- GLib/GIO/GModule >=2.89, GTK4 >=4.24, Libadwaita >=1.8.alpha.
- Glycin/Glycin GTK >=2, GNOME Desktop >=43, Autoar >=0.4.4,
  TinySPARQL >=3.8, ICU UC/I18N >=56.
- Windows SDK libraries Shell32, Ole32, UUID.

Опциональные SELinux/cloudproviders/расширения и introspection имеют
upstream Meson options; Windows configure ещё не делался.
Доступность конкретных пакетов MSYS2 UCRT64 и сквозной зависимости
не подтверждена. Команда установки — после проверки фактического
поддерживаемого набора. Не считать отключение функции её реализацией.

## Следующий этап

1. Разделить POSIX-учётные данные, владельца/группы и mode bits
   (nautilus-file.c, nautilus-file-private.h, nautilus-file.h, свойства,
   операции с файлами) и Windows ACL, не имитировать успешную смену прав.
2. Нативные ассоциации файлов и приложения, иконки и миниатюры:
   Glycin/GNOME Desktop, Win32 Shell/GIO, асинхронно.
3. TinySPARQL/LocalSearch: индекс и постоянное избранное с переносом
   идентичности при перемещении файлов; не отключать избранное навсегда.
4. Корзина, архивы, NTFS, поиск, файлы и пакетное переименование,
   тесты на реальных дисках, UNC, USB и съёмных носителях.
5. Конфигурация Windows UCRT64, компиляция, GUI, проверка русского языка
   и ресурсов; затем тесты производительности и автономной работы.
6. Подпись Authenticode и обратимая интеграция в RWin.
   Не обещать отсутствие предупреждений SmartScreen; не отключать Defender.

Документация Win32:
- https://learn.microsoft.com/windows/win32/api/shlobj_core/nf-shlobj_core-shgetknownfolderpath
- https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-getlogicaldrives

Никакая замена explorer.exe, системной оболочки или реестра не производится.

## Контрольная точка 0.3 — свойства Windows и POSIX-права

- Патч 0008: Win32 не интерпретирует unix::mode, uid/gid как Windows ACL.
  Существующие GIO owner/group строки могут отображаться, если предоставлены
  backend. Изменение POSIX владельца, группы и рекурсивных прав отклоняется;
  не имитируется успех. Unix-поведение сохранено.
- В оригинальном окне свойств для одного локального файла вместо POSIX-редактора
  доступна строка «Свойства Windows», открывающая штатный SHObjectProperties с
  Unicode-путём. Пользователь выбирает вкладку безопасности, если доступна.
  Не выполняется автоматическая смена ACL, повышение прав или изменение
  системных настроек. Ошибка открытия отображается в локализованном диалоге.
- Все 8 патчей применяются с нуля, 319/319 прежних переносимых проверок.
  Нативный вызов и GUI не проверены компиляцией или запуском.
- Документация: https://learn.microsoft.com/en-us/windows/win32/api/shlobj_core/nf-shlobj_core-shobjectproperties

## Контрольная точка 0.4 — избранное и отделение LocalSearch

- Патч 0009: новый backend оригинального интерфейса NautilusTagManager.
  GLib GFile ключи, версионированный favorites.ini в пользовательском data
  directory RustExplorer. Состояние в памяти публикуется только после
  успешной замены файла; повреждённый или слишком новый формат не
  перезаписывается. Dummy instance не пишет на диск.
- Сохранены исходные сигналы starred-changed, Undo/Redo, список и кнопки.
  Переименование/перемещение в Nautilus переводит также вложенные избранные
  пути, без префиксных совпадений соседней папки; коллизии объединяются.
  Устойчивый NTFS File ID и отслеживание внешних перемещений пока отсутствуют.
  Нет многопроцессной синхронизации, запись небольшой базы синхронна.
- Linux TinySPARQL и индекс LocalSearch сохранены без изменений на Linux.
  В Win32 — оригинальный простой поиск GIO по папке и модель/Recent;
  полнотекстовый индекс и медиа-метаданные пакетного переименования ещё не
  реализованы. Не считаем такой поиск полноценной заменой LocalSearch.
- 9 патчей применяются с нуля, 319/319 прежних тестов прошли.
  Два новых GLib-теста (restart, Unicode, duplicate, move, empty store,
  write failure, corruption) добавлены в CI, пока не проверены локально.
- GitHub Actions run 53124716684: Linux portable passed. Windows setup
  dependencies passed; preparation failed: MSYS Git removed the braces
  in FETCH_HEAD^{commit}. Fixed using tag object inspection and exact
  commit/tree verification, without removing integrity checks.

## Контрольная точка 0.5 — Windows Shell thumbnails

- Патч 0010: GNOME Desktop (только Windows) больше не обязателен. Сохранены
  оригинальная очередь, объединение запросов, отмена callback, контроль mtime
  и fallback изображения в Nautilus. Windows COM IShellItemImageFactory
  запрашивает именно thumbnail, не обычную иконку, в фоновом GTask.
- До двух выполняющихся запросов, 256 px Shell thumbnail для локальных
  image/video/PDF, проверка mtime после извлечения, освобождение COM,
  HBITMAP и HDC. Используется RGB (альфа BI_RGB не гарантирована).
  Windows Shell cache используется штатно; путь к вымышленному PNG не
  формируется. 128 записей исходного кэша Nautilus (~32 МиБ для 256px RGBA,
  не лимит полного RSS). Не проверены реальные форматы, сторонние thumbnail
  handlers, прозрачность, HiDPI, latency и память.
- Все 10 патчей применяются с нуля, 319/319 прежних тестов прошли.
  Нативный COM код ещё не компилировался.
- https://learn.microsoft.com/windows/win32/api/shobjidl_core/nf-shobjidl_core-ishellitemimagefactory-getimage

## Контрольная точка 0.6 — корзина и сборка Autoar

- Патч 0011: Windows не компилирует POSIX openat/unlinkat-обход
  freedesktop .Trash при извлечении диска. Никаких операций по предполагаемым
  путям .Trash или $Recycle.Bin на Windows не выполняется.
- Запрос состояния корзины через SHQueryRecycleBinW в GTask раз в 5 секунд,
  один запрос одновременно и сохранение последнего состояния при ошибке.
  SHEmptyRecycleBinW после прежнего подтверждения; иначе оставляется
  нативное подтверждение. Отмена/ошибка не считаются успехом. Не проводилось
  реальное удаление. Оригинальный GIO trash остаётся для перемещения
  отдельного файла в корзину. Отдельный Windows backend списка/восстановления
  элементов корзины и Undo Trash ещё не реализован.
- CI: скрипт исходной LGPL-библиотеки gnome-autoar 0.4.5 (динамическая
  линковка), если пакет отсутствует. Официальный tar.xz закреплён SHA-256
  838c5306fc38bfaa2f23abe24262f4bf15771e3303fb5dcb74f5b9c7a615dabe.
  libarchive из UCRT64. Штатные Autoar API и UI Nautilus сохранены.
  Windows-сборка библиотеки и безопасная обработка архивов не подтверждены.
- 11 патчей применяются с нуля, 319/319 прежних тестов прошли.
- https://download.gnome.org/sources/gnome-autoar/0.4/gnome-autoar-0.4.5.sha256sum
- https://learn.microsoft.com/en-us/windows/win32/api/shellapi/nf-shellapi-shqueryrecyclebinw
- https://learn.microsoft.com/en-us/windows/win32/api/shellapi/nf-shellapi-shemptyrecyclebinw

## CI correction after run 53125212741

- Linux: 565/565 source blobs, 319/319 portable checks, 2/2 GLib favorites
  cases (including restart, Unicode, duplicate, folder move, persistence
  and failed write/corruption) all passed.
- Windows: original source fetch now passes all 565 hash checks; applying
  first patch failed on checkout line endings. New directory-scoped
  .gitattributes prevents CRLF conversions for patches and shell scripts.
  Tested locally with core.autocrlf=true; all 11 patch files retain exact
  bytes. Next Windows run will verify the correction directly.

## Контрольная точка 0.7 — старт приложения и настройки

- Патч 0012: Windows GSettings использует собственный keyfile backend
  RustExplorer/settings.ini в каталоге пользовательской конфигурации,
  не Windows registry и не общие настройки GTK filechooser. Сохранены
  оригинальные Nautilus schema IDs/keys; добавлены собственные два ключа
  показа скрытых файлов и сортировки папок. Linux-схемы не подменены.
- GNOME lockdown/interface/privacy и Tracker3 schema не требуются при
  Win32 старте. Нативный пользовательский LOCALE_ITIME и locale GLib
  вместо gdesktop-enums.h. Автоочистка корзины не приписывается приложению.
- Windows exe называется RustExplorer.exe; каталог локализации и schema
  могут определяться относительно установленного exe (bin/share layout).
  GNOME D-Bus регистраторы, Sushi preview и сторонние расширения не
  подключаются на Windows в этом предварительном порте.
- Проверен XML: glib-compile-schemas --strict --dry-run, без ошибок.
  12 патчей чисто применяются, 319/319 переносимых проверок прошли.
  Win32 runtime, русская локализация запущенного окна и GUI не проверены.

## CI: первый фактический compile dependency на Windows (run 53125795552)

- Windows UCRT64: 565/565 blob hashes, все 11 патчей, 319/319 переносимых
  проверок и 2/2 GLib scenarios прошли, подготовка source завершена.
- Meson Autoar 0.4.5: GLib/GIO/GObject 2.90.3 и libarchive 3.8.12 найдены.
  Компиляция дошла до autoar-extractor.c:1145; переменная r объявлялась
  только при наличии POSIX link/mknod/mkfifo, хотя используется и для обычных
  данных архива. Добавлен отдельный LGPL-compatible source patch
  dependency-patches/autoar-0001-win32-extractor-compile.patch.
  Он применяется после SHA-256 проверки оригинального архива.
  Повторная сборка ещё должна подтвердить исправление.
- Не считаем безопасную распаковку на NTFS завершённой до проверки путей,
  reparse points, ADS и устройств; текущая сборка только development.

## Autoar dependency patch 0002 — initial NTFS entry safety

- Separate LGPL-2.1-or-later path policy for ordinary file/directory entries,
  reject absolute paths, traversal, NTFS ADS, forbidden characters,
  device aliases, trailing spaces/dots and invalid Unicode/UTF-16 length.
  Hard links, symbolic links and special files are explicitly unsupported
  until their native extraction is audited. Validate at both scan and extraction.
- Check existing destination and parents with GetFileAttributesW to reject
  reparse points, and recheck before writing or deleting conflict destination.
  Conservative user-mode check, not a TOCTOU-proof sandbox.
- Windows ignores archived POSIX owner/group/mode instead of mapping into ACL.
- 46/46 pure C path cases passed locally, also wired into Windows CI.
  Full real malicious-archive corpus and filesystem operations unverified.
  CI always compiles the pinned hardened source; does not silently select
  an unpatched Autoar package.

## CI run 53126479375 — first successful Windows configure

- Autoar 0001 compiled and installed on the isolated Windows runner.
- Nautilus Meson configure succeeded without GNOME Desktop or TinySPARQL.
  Native compilation started (314 Ninja targets). Original Blueprint
  compiler 0.22.2 failed with UnicodeDecodeError in cp1252, not with missing UI.
- Patch 0013 sets PYTHONUTF8=1 for the Blueprint custom target. All original
  33 Blueprint files remain intact, preserving the original GUI and locale.
  Full native link/startup still pending.
- https://github.com/vld7wn/rwin/actions/runs/53126479375

## CI run 53126923219 — Autoar hardened validation

- All 46 archive path cases passed under Windows UCRT64.
- Actual extractor compilation found missing direct include of the validated
  header in autoar-extractor.c. Added explicit Win32-only windows.h and
  autoar-win32-entry.h includes to dependency patch 0002. Rebuild pending.
- https://github.com/vld7wn/rwin/actions/runs/53126923219

## CI run 53127222926 — main C compiler compatibility

- Hardened Autoar 0.4.5 compiled and installed on Windows; 46/46 archive path checks passed.
- Original Blueprint UI compilation advanced after UTF-8 fix; Windows C compile encountered BSD `uint` typedef unavailable under UCRT64.
- Patch 0014 replaces all twelve uses of uint in the C source/header files with GLib guint (same underlying unsigned int). No functional or UI changes.
- Ninja CI now collects all independent compiler failures instead of stopping at the first one.
- https://github.com/vld7wn/rwin/actions/runs/53127222926

## Portable upstream test fixtures (0015)

- Preserve the original test suite, use portable guint and GLib g_rmdir.
- Seeded GLib test PRNG instead of Linux getrandom syscall for synthetic file fixtures; require full writes.
- Accept both platform directory separators via G_IS_DIR_SEPARATOR in fixture code.
- No production randomness/security policy or actual application behavior changed.
- Upstream Windows test execution still requires the complete native link.

## CI run 53133493194 — full independent compiler diagnostics

- Autoar builds and all original UI resources generate on Windows UCRT64.
- Ninja reached 294/314 tasks; three compile failures: GNU memrchr in the main filename helper, Linux sys/random.h in test utilities, and BSD uint in the bookmark test. The last two are covered by 0015.
- Patch 0016 replaces memrchr for the NUL-terminated string with equivalent ISO C strrchr, retaining initial dot/UTF-8/tar/whitespace semantics, and adds six test cases.
- Link and runtime tests not yet verified.
- https://github.com/vld7wn/rwin/actions/runs/53133493194

## Linked development snapshot retention

- CI stages only actually linked x64 PE outputs and requires Autoar original source SHA-256, compiled schema and Russian translation.
- Bundle: app/extension/Autoar binaries alongside full original sources, license, ordered port/dependency patches and tools; no redistributed MSYS2 runtime packages. This is a developer snapshot requiring compatible UCRT64 dependencies, not a release or standalone ZIP.
- CI captures version startup separately and retains compile/test diagnostics even if tests fail. It does not claim GUI success from a CLI version check.

## CI run 53134062777 — first native executable

- 314/314 Ninja tasks completed; RustExplorer.exe linked in Windows UCRT64 at 11:52:22 UTC.
- Native upstream tests: 13/17 suites passed (directory/file metadata, copy/move/rename/trash-or-delete, filename utilities, search models, UI utilities). Three failed, one timed out.
- POSIX permission assertions contradicted the intentional Win32 rejection; 0017 checks the actual error and preservation of existing mode instead. Real NTFS ACL editing remains through the native Properties API, not chmod.
- Native GIO Windows content types (.zip/.xz) differed from Linux MIME type assertions. 0017 adapts tests to that platform representation while retaining archive extract/undo/redo tests, and maps compound filename suffixes explicitly for Autoar recognition. Actual archive bytes must still pass libarchive.
- Links crashed in headless dialog error handling; external bookmark-change test timed out. Both remain under investigation.
- https://github.com/vld7wn/rwin/actions/runs/53134062777

## 0018 — Windows bookmark external-change monitoring

- External-change test now uses real temporary Windows paths converted by GFile to URIs, not hardcoded Unix /tmp URIs.
- Windows watches the bookmark parent directory for replacements and coalesces notifications with a single 150 ms debounce. Pending callbacks are cancelled on save/finalization; no polling or background timer when idle.
- Directories with archive-looking names are not advertised as archives.
- Native monitor behavior still requires CI verification.

## 0019 — native NTFS symbolic links and safe headless failure

- Win32 CreateSymbolicLinkW uses existing privileges/developer-mode capability, handles native file/directory paths and Win32 errors. No elevation, registry edits, or enablement of Developer Mode.
- Headless operation error dialog explicitly returns CANCEL when no GDK display is available, avoiding the observed access violation. Existing GUI dialog behavior remains.
- Native test probes actual symlink capability. If unavailable, it checks that the original operation reports failure and target stays intact, then explicitly skips success-path cases. If available, original link/undo/redo cases are retained. Actual Windows verification is pending.
- https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-createsymboliclinkw

## CI run 53134335174 — staging correction

- Native x64 executable linked again; 13 upstream suites passed, four known failures before 0017–0019.
- Preview staging correctly refused to produce a bundle because the Russian translation scan used the Ninja displayed target name rather than the actual installed filename. Scan now uses Meson intro-installed.json and recursive locale lookup instead.
- Link exists; no staged preview or CLI version check was delivered from that run.
- https://github.com/vld7wn/rwin/actions/runs/53134335174

## CI run 53135061688 — native regression improvement

- 314/314 targets linked; 15/17 upstream displayless suites pass.
- Archive operations and file permissions now pass with patch 0017; original copy/move/rename/trash and filename/search checks remain green.
- Link access violation and external bookmark timeout remain in this run because it predates patches 0018 and 0019.
- Stage script in this run still used the old translation name; the corrected script and all 19 patches are being tested in run 53135438115.
- https://github.com/vld7wn/rwin/actions/runs/53135061688

## CI run 53135438115 — linked development snapshot and version confirmed

- 314/314 native build targets completed; 15/17 upstream suites passed without timeout. Remaining failures: GIO reports a native symlink as regular file, and concurrent bookmark replacement hit Windows sharing denial.
- Staged actual x64 PE binary, extension DLL, Autoar DLL, compiled schemas, 124 locales (including Russian), original Nautilus/Autoar source and patches.
- Actual executable started in UCRT64 and printed GNOME nautilus 51.2 via --version. No claim that a window was opened.
- Development artifact, not standalone or signed: https://github.com/vld7wn/rwin/actions/runs/53135438115/artifacts/18399687859
- 0020 binds each bookmark object to a fixed GFile at construction and serializes Windows writes, coalescing latest state. Test waits for pending changes before temporary-directory cleanup. Native verification pending.

## 0021 — native link identity and reparse-aware deletion

- Win32 test verifies IO_REPARSE_TAG_SYMLINK and actual volume/file ID of link and target via Win32 handles, rather than expecting Unix-like GIO file type. Existing test still asserts originals present after link/undo/redo.
- Recursive delete and test cleanup remove the reparse object itself (RemoveDirectoryW/DeleteFileW); do not traverse it if removal fails. Check again before enumeration. Not a complete race-proof reparse audit; further NTFS copy/delete adversarial tests needed.
- Linked development artifact now retains hidden source files listed in its checksum manifest; original source is verified against pinned tree and no secrets are copied.

## CI run 53136495376 — all 17 native suites pass

- Windows: 314/314 native build targets, all 17 original displayless suites pass (bookmark external changes, native links/undo/redo, archive extraction, file operations and others). 319/319 portable checks, 2/2 GLib starred-store cases and 46/46 Autoar path checks pass.
- x64 preview with 124 locales and --version success, artifact 18401440341, SHA256 e08277b5eeec6cdd420d170b1690dcf544496b3a188e5ed7e96c1dcdd03717a1.
- https://github.com/vld7wn/rwin/actions/runs/53136495376/artifacts/18401440341
- Next: a separate GUI smoke test opens a uniquely named temporary directory and verifies a responsive native window and normal shutdown. Optional PrintWindow capture is actual window pixels only. No user system settings or real data touched. Full visual parity and performance not implied by this smoke test.

## Runtime dependency inventory

- Four portable tests of the PE import-closure audit pass (transitive graphs with loops, unresolved dependencies, OS-library shadowing and import name parsing).
- A dedicated Windows CI step will record recursive application/UCRT64 DLL dependencies, SHA-256, exact installed package ownership/version and known resource paths. This is diagnostic only; runtime DLLs are not redistributed. Runtime-loaded plug-ins and image loaders are not covered by the static import audit.
- The GUI smoke JSON is written only after normal shutdown, so it cannot report success before that final condition is checked.

## CI run 53166764012 — repeat detected a sharing violation

- All 314 build targets linked and the other 16 upstream suites passed. An intermittent permission-denied during the asynchronous bookmark test's read of the native replaced file failed the test. The GUI step was skipped, not passed.
- Patch 0022 bounds retries of transient Windows permission-denied/busy errors to eight 25 ms sleeps on worker threads and in the test polling helper. Persistent errors are not hidden; an unreadable original file is not overwritten on initial load. Linux behavior is unchanged.
- CI will repeat the actual bookmark suite before assessing stability; the GUI check runs on the successfully linked executable even when an independent test suite fails, producing diagnostic evidence without promoting a failed run to a release.

## Runtime launcher checkpoint

- Four seal logic tests pass, including manifest coverage, unresolved import rejection, tampered binary rejection and unsafe DLL-name rejection.
- `Start-RustExplorer.cmd` uses a verified existing MSYS2 UCRT64 prefix in its own PATH only; all runtime DLL names must be present. No registry, install or shell changes. A separate CI script tests rejection of a missing runtime and verifies `--version` from a clean caller PATH. Native GUI smoke now uses the same restricted runtime and data paths rather than inherited build tools.
- Sealing the development snapshot adds the observed runtime package inventory and exact install command, then regenerates its integrity manifest. It is not a standalone bundle or a trusted-signed release.

## CI run 53167193228 — actual Windows GTK window captured

- 17/17 original displayless suites pass on this repeat. A real 940x600 GTK window displayed the folder, sample text file, Cyrillic filename and native C:/D: drives in the original UI. The screenshot is in diagnostics artifact 18413580701; the GUI test nevertheless failed at the final shutdown check because PowerShell returned an empty exit code. This is not a full smoke pass.
- Static runtime audit: 73 application/runtime PE images, 47 UCRT64 package owners, 0 unresolved imports. The native runtime is not redistributed. Runtime resource paths for Adwaita/hicolor, MIME, schemas, GDK-Pixbuf and GIO modules exist on that runner; Glycin loader paths need separate verification.
- Patch 0023 skips a GVFS-only network mounting operation in the Windows readiness path. No network discovery claim; Windows mapped drives and UNC paths use native file paths. Next smoke uses an owned process handle and redirects output asynchronously; Russian-language GUI capture requested via LANGUAGE=ru.

## CI run 53167410623 — bookmark stability checkpoint

- 17/17 original displayless suites pass, then the native bookmark suite passes 10 consecutive serial repeats (0.25–0.29 s each). This is measured in Windows CI, not a proof of absence of all future races.
- The older GUI harness again reached the close/exit-code check; no complete smoke pass is claimed for this older run. Static runtime closure again: 73 images, 47 package owners, zero unresolved imports.
- The new sealing tool was independently exercised on the exact linked artifact and dependency audit from run 53167193228: 70 runtime DLL names, 47 package owners, all 742 final SHA-256 entries checked. That locally sealed validation copy is not a released package.

## CI run 53168219178 — verified native GUI development snapshot

- Both portable and Windows jobs complete successfully. All 17 original displayless suites pass and the bookmark suite passes 10 consecutive repeats. Actual Russian-language GTK UI captured at 940x600 in disposable Windows CI, with native C:/D: drives and Unicode filename; no mock. The native directory window became responsive after 1207 ms, remained responsive, and exited with code 0. Working set at the smoke snapshot: 98,930,688 bytes (94.35 MiB); private bytes 78,176,256 (74.55 MiB). These are single CI-run observations, not idle/peak or real-hardware performance results.
- Clean runtime PATH GUI check passed. Recursive import audit: 73 PE images / 70 external UCRT64 DLL names / 47 package owners / 0 unresolved static imports. One-click launcher validates its existing UCRT64 runtime and returns a controlled error when absent, then verifies version 51.2 under clean caller PATH.
- Verified linked development ZIP (14,395,950 bytes), artifact 18414110856, SHA-256 `939a5e271ee77520fa9fccfd79b088201f641a45c73246e1e94363534509a624`; local verification of all 748 manifest entries succeeded. Complete corresponding original source, 23 patches, licenses, 124 locales, launch script, runtime package inventory and exact dependency command included. Runtime DLLs not bundled; no trusted Authenticode signature, no standalone or release claim.
- https://github.com/vld7wn/rwin/actions/runs/53168219178/artifacts/18414110856
- Diagnostics (actual window screenshot and smoke JSON): https://github.com/vld7wn/rwin/actions/runs/53168219178/artifacts/18412579253
- Preview acceptance: first native GUI startup/localization/normal close gate passes. Remaining Windows-specific functionality and full feature/real-machine resource acceptance are tracked in `windows-port-acceptance.md`.

## Native Recycle Bin adapter — patch 0024

- Windows Shell virtual known folder enumeration via IShellItem/IEnumShellItems, `System.Recycle.DeletedFrom`, `System.Recycle.DateDeleted`, `System.Size`; opaque SHA-256 identity from native parsing identity and deletion metadata. COM objects stay within their worker apartment. No raw PIDLs decoded from input and no direct reads/writes of private $Recycle.Bin locations.
- Restore searches fresh native items for the exact unique identity, refuses existing/inaccessible destination, uses Shell's canonical `undelete` command without suppressing confirmation, and verifies destination exists and token disappeared. Invalid and stale tokens fail closed. No UI integration claim yet.
- New native test is opt-in only on disposable GitHub Actions: two same-name Unicode files from distinct directories, occupied destination protection, exact restored bytes, stale token rejection, nested directory restore. Tests create unique own fixtures; never empty the Recycle Bin. Pending Windows compilation/runtime verification. Existing native GUI checkpoint remains the last confirmed whole-app build.
- API references: https://learn.microsoft.com/en-us/windows/win32/shell/knownfolderid ; https://devblogs.microsoft.com/oldnewthing/20110830-00/?p=9773%2F ; https://devblogs.microsoft.com/oldnewthing/20110901-00/?p=9753%2F ; https://learn.microsoft.com/en-us/windows/win32/api/shobjidl_core/nf-shobjidl_core-icontextmenu-invokecommand .

## Recycle Bin integration — patch 0025

- CI 53190374541 compiled patch 0024 on Windows; 17 original displayless suites passed, native Recycle Bin fixture test failed to find its exact original path. This is not a validated restore implementation.
- Patch 0025 registers a process-local GIO trash URI adapter for Nautilus's original directory view, not a second GUI. It uses opaque identities, typed metadata, bounded snapshot cache and a low-priority directory monitor; it routes the original restore action to the native adapter. Windows fuzzy trash undo is disabled until exact identities can be captured.
- No selected permanent delete, copying, opening contents of deleted folders or arbitrary move through the virtual backend yet. Failure is explicit. Added guarded diagnostics and virtual-root tests; Windows build and fixture results pending.

## Recycle Bin exact-name and monitor gates — patch 0026

- CI 53191719265 completed 318 Windows build tasks, 18/18 displayless suites (including the native recycle fixture suite), 10/10 bookmark repeats. Russian normal-directory window responded in 828 ms and closed with exit 0. Original testlog was overwritten by the repeated bookmark run; the full per-case log will be retained from patch 0026 onward.
- Patch 0026 forbids inferring missing extensions; an absent or ambiguous typed filename cannot restore. It adds same-name double-extension Unicode fixtures and monitor creation/removal checks, and preserves full first-run test logs. Workflow explicitly fails if the native fixture is skipped, separately opens original trash GUI in Russian and captures the actual window. Native verification pending.

## Exact recycle operation-boundary capture — patch 0027

- Patch 0027 uses IFileOperation with explicit recycle intent, native permanent-delete warning, and a per-item progress sink. PreDelete rejects callbacks without recycle intent or for a different object; PostDelete captures the actual item provided by the Shell. Verify its typed original path and token in a fresh native snapshot; no path/time guess or permanent-delete retry. Failure after the Shell begins may still have changed the filesystem, so this is not yet connected to UI.
- Guarded native CI test creates two generations of an identical Unicode path, requires distinct captured identities, restores the second first, protects the occupied destination, then restores the first and verifies original contents. No user files. CI pending.

## Verified native Recycle Bin milestone — CI 53192363803

- Both Linux and Windows jobs passed. Full native test log retained and checked: distinct same-name double-extension Unicode paths, typed virtual URI metadata, collision refusal with intact bytes, restored file/directory contents and stale token rejection, creation/removal monitor events. Native fixture was not skipped.
- Original Russian GTK Recycle Bin window title «Корзина», screenshot showed «Корзина пуста», responsive in 630 ms, working set 84,213,760 bytes, private 62,496,768 bytes, exit 0. No user system modification.
- Verified development artifact 18423400357 SHA-256 035138b6faf59dc339fd2f6a17bfaa3ac302ee9d82e0963fe37ce431fee382a0, 751 internal checksums; preserved in Library. This is not a standalone or signed distribution.

## Populated native trash GUI — patch 0028

- CI-only helper creates exactly one unique profile folder, a Unicode-named file and nested directory, sends them to Windows Recycle Bin, confirms exact token metadata, then opens original Nautilus trash UI with the actual populated data. After capturing and closing the window, helper verifies tokens and restores only its own fixtures, validates bytes and cleans its own directory. Screenshot is mandatory for this smoke. Pending Windows verification.

## Native capture diagnostic and fix — patch 0029

- CI 53193021858 built successfully; 17/18 displayless suites passed. Recycle suite's original native listing/restore and monitor checks passed; new operation-boundary case failed. Callback HRESULT=0, aborted=0, post_count=1, delete_result=0x00270008, native_item=1; direct property lookup on returned representation lacked exact original identity. No user UI Undo was enabled.
- Patch 0029 matches the precise callback object's canonical parsing/filesystem identity against native virtual Shell enumeration, requires one matching entry with typed exact original path and deletion date, rather than choosing an item by similar name/time. No physical recycle storage reads. Full original basename displayed instead of full path/hiding extensions; adds explicit display assertion. Pending Windows verification.

## Verified native Recycle Bin and capture milestone — CI 53194262386

- Both Linux and Windows jobs completed successfully. 318/318 Windows build tasks, 18/18 displayless suites, 10/10 repeated bookmarks, 319/319 portable checks. Full test log explicitly confirms: two generations of the identical Unicode path captured as different native tokens and restored with their original bytes; collision protection; stale token rejection; exact monitor events; folder restore.
- Original populated Russian GTK Recycle Bin window: two real disposable objects, full names «Проверка-корзины.txt» and «Папка-проверки» visible; 678 ms to responsive window, 85,241,856 B working set, 62,787,584 B private, exit 0. Both GUI fixtures restored, checked byte-for-byte, and cleaned afterward. Normal directory window: 1461 ms, 98,725,888 B working set, 78,495,744 B private, exit 0. Measurements are Windows CI, not hardware acceptance.
- Runtime import audit: 73 PE images, 70 runtime DLL names, 47 package owners, 0 unresolved imports; process-local launcher checks passed. Artifact [18422824841](https://github.com/vld7wn/rwin/actions/runs/53194262386/artifacts/18422824841), SHA-256 `8ae045b8572bf6f54a11406242e2b7349304a811268efc4ae3b3dcf9bb02bcf5`, 754 internal hashes verified. ZIP and populated window screenshot retained in Library.
- The operation-boundary capture backend is now verified but not connected to the original Undo/Redo manager or ordinary trash operation. Selected permanent deletion, opening deleted contents and native icon coverage remain unimplemented; read-access emblem is deliberately accurate. This is a development preview, not Authenticode-signed or fully standalone. No main branch or Windows settings changed.

## Ordinary exact native Trash Undo/Redo — patch 0030

- Original Nautilus Windows trash jobs use checked native recycle capture and record exact per-file tokens and volume/file ID/creation-time identity. Undo uses exact native restore; redo preflights every recorded path, checks identity again at the Shell operation boundary, and records the new generation's token. No fuzzy restore, no permanent-deletion fallback after ambiguous capture, no transaction claim after partial failure. Native file operations only; unsupported locations fail explicitly.
- New opt-in Windows CI test calls ordinary Nautilus trash job and actual undo manager, verifies file and nested-directory bytes through Undo/Redo/Undo and checks redo refuses an externally replaced path without touching the remaining selection. Disposable unique fixtures only. Workflow requires both explicit assertions in full test log. Pending Windows compilation/runtime verification. Batch performance and GUI key interaction are not yet measured.

## Verified native ordinary Undo/Redo milestone — CI 53198347887

- Windows and Linux jobs succeeded: 318/318 build tasks, 18/18 displayless suites, 10/10 repeated bookmarks, 319/319 portable checks. Full native test log explicitly confirms ordinary Nautilus trash job published exact Undo, Redo and second Undo records; native Redo refused an externally replaced path before touching any selection. Tested file bytes and nested directory contents.
- Real Russian GTK window and populated trash window passed, normal exit 0. Normal folder responsive after 1546 ms, working set 98,418,688 B, private 78,274,560 B; trash 629 ms, working set 85,143,552 B, private 62,713,856 B. These are CI observations, not real-PC benchmarks.
- Verified development artifact [18425855120](https://github.com/vld7wn/rwin/actions/runs/53198347887/artifacts/18425855120), SHA-256 `6be26e3b07a79a4fc2ada78110657d327feb2296c5bce8f840f92bf92ec4eb8f`, all 755 internal checksums matched; ZIP and screenshot saved in Library. Native batch performance and GUI key interaction remain user-side acceptance; permanent selected deletion and opening deleted contents still open. No signed or standalone distribution claim.

## Stage 31 — first-run local runtime provisioning

- Real-PC user launch of verified stage 30 produced `Compatible UCRT64 runtime missing from "C:\msys64\ucrt64"`; the old preview intentionally shipped no MSYS2 runtime. Do not treat it as a directly launchable package on a clean Windows PC.
- New first-run option downloads exact official UCRT64 package archives directly to the application's new runtime directory. The plan resolves the transitive dependency graph from CI sync metadata; each package's version is checked against CI, archives are checked by size/SHA-256 and actual linking DLLs by SHA-256. It extracts only selected runtime/resource/license files, generates local schema and MIME caches, and sets process-local environment. No global installation, registry, Defender changes, elevation, or MSYS2 binaries redistributed in the preview ZIP. Internet needed once; package URLs are version-specific and can expire.
- New native CI gate provisions from a clean caller PATH in a separate preview path containing spaces, verifies launcher version and opens a real Russian GTK window using only the new local runtime. Pending native CI verification; do not call this autonomous/offline-ready before successful provisioning and launch.

## Stage 32 — standalone Windows launch without a GNOME session bus

- CI 53211876267 on clean Windows successfully downloaded and verified the local runtime and returned `GNOME nautilus 51.2` with exit 0 for both default and explicit runtime paths. However the strict GUI smoke aborted on a GLib critical from a failed GNOME D-Bus proxy (win32 session dbus binary not found). This is a genuine clean-PC GUI issue, not a missing static DLL.
- Patch 0031 avoids GNOME system/session service proxy initialization on Windows, retains safe unavailable-action records, guards bus proxy setup if the proxy/connection is missing, and sets Windows G_APPLICATION_NON_UNIQUE instead of requiring a session-bus daemon. Side effect: independent process launches on Windows until native single-instance IPC is implemented; Linux's original single-instance flags remain. Disks/Settings/Console Linux-specific actions remain unavailable. No D-Bus service or system changes installed.
- Added displayless gate for unavailable Windows GNOME service actions. Native clean runtime GUI and normal shutdown are still pending.

## Stage 32 — verified and synchronized to Fedora (2027-01-02)

- Both jobs of CI 53212607221 succeed at `e66756b5e9ea7bdd0c73f4baf965189b59f02622`.
- Artifact 18429904113 downloaded unchanged, outer SHA-256
  `55daa6cb52c525f69a26d9eceb9999b4b29ec851dcc629b310f85ac9c8415f47`;
  all 838 internal entries checked; its 56 port sources match Git (44 exact,
  12 Windows line endings only). Original 565/565 blob/tree verification and
  all 31 previous patches passed on actual Fedora 45. Portable model checks
  319/319 and 12 Python audit/sealing/runtime-plan checks passed.
- CI diagnostics: normal folder 1116 ms, trash 582 ms, local runtime 570 ms,
  all exit 0. First-run plan 74 official packages, 5146 selected files,
  173509911 download bytes. Not a real-PC manual test or trusted signature.
- Separate local clone created to preserve the historical laptop snapshot;
  main and the historical code were not changed. Fedora connection then
  became unavailable.

## Stage 33 — type-icon candidate; pending CI

- Patch 0032 adds a Windows-only native association icon path after the existing
  custom/thumbnail path and before themed fallback. Synthetic fixed extension
  names and Shell association lookups only; no selected executable or shortcut
  is loaded/executed, no settings changed. Fixed Windows-specific/Office
  allowlist preserves GNOME appearance for the other types.
- Bounded asynchronous queue: 2 active workers, 32 waiting entries, 64 cached
  entries, weak watchers; native pixels up to 256 px and two-background
  alpha reconstruction. No real-time association refresh; reopen app after
  association changes. Native per-file resources are not implemented.
- C tests run in portable and Windows CI, with actual 16/32/64px shell results
  required on Windows. The normal and user-local runtime GUI checks require
  logs proving EXE and DOCX type icons reached the GTK cache.
- New hunks inspected against the reconstructed target files after all 31
  preceding patches. Fedora disconnected before local build of this stage;
  do not call it a verified milestone until the new CI passes.


## Stage 33 — verified CI 53267382802

Both jobs succeeded at `9dded619562dce5c23fe51e7486c577fc241250c`, including
native Shell icon tests and icon-cache GUI smoke with a clean local runtime.
Actual Fedora clone subsequently fast-forwarded to the same commit, retaining
the existing prepared source as untracked. No real-PC success inferred.

## Stage 34 — real-PC first-run failure recovery (pending CI)

The stage 32 user log contains 465 `tar.exe` invalid-argument errors, all in
iso-codes legacy locale aliases. Comparing the exact stage 32 artifact shows
1174 selected iso-codes entries: 709 ordinary extraction targets and 465
aliases, each with a matching canonical translation in the same list. This
is consistent with archive-link creation failing on the Windows machine, not
a DLL download/hash failure. The installer will materialize aliases as
ordinary files, preserving translations and retaining archive and DLL checks.
Portable regression tests assert exact partition, missing canonical rejection,
package isolation and unsafe path rejection. CI now uses a Unicode + space
preview directory and checks alias bytes and absence of reparse points.
Windows runner privileges and real user account are not identical; wait for
native CI and real-PC retest before claiming comprehensive first-run success.


## Stage 35 — Unicode first-run paths (CI pending)

The second real-PC log confirms 74 downloaded packages and 465 ordinary
aliases, then a C++ filesystem character-conversion exception before the
completion marker. Windows CI 53270411520 independently fails earlier on
`tar.exe -T` because the Unicode preview path becomes question marks. This
is not another missing dependency. Provisioning now uses a native CMD directory
change into runtime and ASCII-relative paths for curl, tar (including its file
list), schema/MIME and GIO helpers. The PowerShell hash and alias checks retain
absolute Unicode environment paths; pixbuf loader directory remains absolute
for its cache. A paired popd restores the original working directory on success
and failure. Each post-download stage gets explicit diagnostic labels.
A clean Windows replay of the exact stage 34 linked artifact with only the
updated bootstrap, alongside the full native workflow, must pass before
claiming Unicode first-run support. Real-PC acceptance is still pending.


## Stage 35 — verified Unicode runtime replay

CI 53298173546 passed clean Windows provisioning under a path containing both
spaces and Cyrillic. All 465 copied aliases verified, GSettings/MIME/pixbuf cache
preparation completed, both version launches exited 0, real GTK window became
responsive in 802 ms with EXE/DOCX native type icons and closed normally. Exact
artifact 18465544537, SHA-256 `a0bbc400084aeedb2a529843585104f744496317f882b5172a88ee2c6b2ed14e`,
841/841 internal hashes verified on Fedora. User manually confirmed the preview
opened in a Windows VM when placed on C:. Corporate machine acceptance remains
open; user identified missing folders as ongoing functionality work.

## Stage 36 — offline runtime bundle (CI pending)

Corporate network restrictions motivate an offline preview containing original,
byte-verified official MSYS2 package archives (74 packages, about 166 MiB) in
`runtime-bundled`. Bootstrap selects bundled-only mode using an explicit marker
or directory; missing/corrupt packages fail rather than contacting the Internet.
Same package and DLL SHA-256 checks, no administrator privileges or system
installation. A dedicated replay CI packages the verified stage 35 executable,
tests offline missing-package failure, provisions in a Cyrillic directory with
unusable proxy environment, asserts every package came from the local bundle,
and checks GUI launch. Third-party source identities and licenses accompany the
untouched package archives; public distribution still requires license review.
