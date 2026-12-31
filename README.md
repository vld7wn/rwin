# RWin

Self-contained Windows 11 user environment — an open-source project written in Rust.
The target is direct, verified, reversible replacement of agreed Windows
user-facing components on Home and Pro, with an original Liquid Glass design
system. It is not a kernel replacement or an overlay on stock Explorer.

**Current state: v0.9.1 preview, not a Windows shell or installer.** The workspace
contains read-only host diagnostics, a module dependency model, original visual
tokens, a native process monitor with explicit guarded process control, and an integration review gate. No system replacement or configuration changes are implemented.

## Documentation

- [Technical specification v1.0 (Russian)](docs/spec/RWin_TZ_v1.0.md)
- [Stage 0 integration discovery](docs/integration/stage-0-discovery.md)
- [Foundation ADR](docs/adr/0001-portable-foundation.md)

- [Native monitor v0.3.0 ADR](docs/adr/0003-monitor-frame-and-control.md)
- [Native benchmark and optical glass v0.4.0 ADR](docs/adr/0004-benchmark-and-optical-glass.md)
- [Desktop Acrylic and task-monitor sections v0.5.0 ADR](docs/adr/0005-desktop-acrylic-and-tabs.md)
- [Clear glass and independent window chrome v0.5.1 ADR](docs/adr/0006-clear-glass.md)
- [Process tree v0.6.0 ADR](docs/adr/0007-process-tree.md)
- [Executable groups v0.7.0 ADR](docs/adr/0008-application-groups.md)
- [Responsive polling and verification v0.9.1 ADR](docs/adr/0011-responsive-polling.md)
- [Native Processes overview v0.9.0 ADR](docs/adr/0010-process-overview.md)
- [Windows file signature indicators v0.8.0 ADR](docs/adr/0009-signature-indicators.md)

## Development

Rust edition 2024; stable Rust >= 1.85. The initial workspace has no external
Cargo dependencies. Linux is supported as a development host, not as the target
operating system.

```sh
cargo test --workspace --locked
cargo run -p rwin-diagnostics --locked -- status
cargo run -p rwin-diagnostics --locked -- modules
cargo run -p rwin-diagnostics --locked -- plan shell explorer
cargo run -p rwin-diagnostics --locked -- theme dark balanced reduced
```

All diagnostic commands are read-only. The target probe uses documented
Win32 calls on Windows, not stock program execution. A candidate Home/Pro
build is always unverified until separately tested. The gate cannot activate
integration; it only describes missing evidence or eligibility for review.

[GitHub Actions](https://github.com/vld7wn/rwin/actions) builds and tests the
workspace on Linux and Windows and, after success, uploads both Windows
executables, the baseline collector, performance benchmark and SHA-256 checksums. The x64 MSVC
C runtime is statically linked and CI rejects dynamic CRT imports. These are standalone tools, not a replacement shell. Windows Server CI runners do not validate Windows
11 Home/Pro integration or GPU effects. The independent recovery and real
Windows integration gates remain mandatory.

## Native process monitor (preview)

Open `rwin-taskmgr.exe` directly on Windows x64. No web runtime or
third-party UI framework; the reusable glass backdrop uses a bounded scene
cache, with no desktop capture or continuous animation. Process and memory
metrics are sampled via documented Win32 query APIs with three requested
intervals: 250 ms (default), 50 ms (fast), or three seconds (eco). F4 cycles
the rates; `--fast` and `--eco` select them at launch. Timer delivery depends
on OS scheduling; actual intervals are not guaranteed. CPU and read/write I/O
are measured from real counters, not interpolated. Window topology is
refreshed at most once per 250 ms to reduce load. History remains sampled at
approximately one second (three seconds in eco). Sampling stops while minimized. The list
supports column sorting, text/PID filtering, scrolling, light/dark and
three material profiles (Glass, Crystal and Solid), a custom resizable caption, and bounded CPU/memory histories. Glass and Crystal use real per-pixel translucent cold-blue glass by default (Clear), with thin borders, rounded corners and a single custom caption. F7 requests documented Desktop Acrylic (DWM blur); Windows or a VM may return an opaque material. If the request fails, Clear is attempted. Clear itself does not blur or refract the desktop. No screen capture or continuous animation. The material cache is bounded at 640 × 420 × 4 bytes; Clear uses one full-size 32-bit DIB (up to 4,194,304 pixels) and a 64-row glyph mask; DWM uses the smaller striped surface. If presentation fails or exceeds the allocation cap, the opaque renderer is used. The footer displays the monitor's own working set
and CPU share. CPU values require two samples; inaccessible values are not
treated as zero. Working set includes shared pages and is not private memory.
**Overview (default):** groups observed desktop applications, background processes, images under the Windows directory (path only, not trust), and unclassified processes. Groups use exact executable paths. File descriptions and small resource icons are loaded asynchronously for visible image paths only, with bounded caching. Window counts are observed visible titled top-level windows, and one title is shown where space permits. Read/write I/O throughput includes all read/write I/O, not disk or network separately; unavailable counters remain dashes. Thin CPU/RAM indicators reflect actual fractions. Switch to `--list` for the previous lightweight flat mode; combine with `--no-signatures` for a minimal baseline.

**Process tree (F8):** on the Processes tab, cycle Overview / List / Tree / Applications or click the visible mode control. Click +/− to expand or collapse a parent. Sorting applies to siblings; filtering keeps ancestors visible and temporarily expands matching paths. Relationships require verified creation identities and an older parent. Tree metrics remain individual. Applications groups only identical verified executable paths, displays the sum of all members' CPU, working-set memory and threads, and leaves incomplete metrics unknown. Summed working sets may double-count shared pages. Groups are initially collapsed; synthetic group headers are never process-action targets. This is executable grouping, not a package/app-family classifier or signature validation. The Details tab remains flat.

**Windows file signature indicator (F9):** a small shield below a real process row appears only after local Authenticode verification of its executable on disk. RWin requires a canonical Windows-directory path, the Windows publisher certificate and Microsoft root public key, and a successful embedded or catalog signature verification with cache-only revocation checking. Missing APIs, inaccessible files, unverified identities, missing or inconclusive revocation data, and other signers never produce a shield. No process memory is attested; a shield is neither a malware verdict nor permission to terminate. The worker checks visible rows asynchronously, one outstanding request at a time; each completed result posts a coalesced window notification and immediately schedules the next visible job, independent of the metric timer. Metadata completion also wakes the window. Bounded expiring caches remain in use. F9 toggles display and scheduling; `--no-signatures` disables the worker at launch. Synthetic application group headers never carry a shield.

The prototype is unsigned; browser or SmartScreen reputation warnings may
still occur. Use the published CI artifact and compare its checksums.

Performance goals on the real test VM: working set at or below 20 MiB and
average CPU below 1% in eco mode. A user-provided 60-second-class v0.3.0
measurement on a modified Windows 11 Pro VM reported 0.285% average CPU,
16.79 MiB mean working set and 16.84 MiB sampled maximum. The polling/material
settings were not recorded. This is a useful historical reference, not a v0.5.0 result. The v0.4.0 Windows CI 10-second run observed 0.273% CPU and 15.94 MiB mean working set; it was not the same test VM.

**Native benchmark:** press F5 or click Test (Тест F5), leave the window open
and unchanged for 60 seconds, and read the results at the bottom of the window.
The existing polling timer collects current-process CPU time, working set
and private committed bytes through native APIs; no script, extra process,
administrator rights or system configuration changes are required. CPU/working set reports concern RWin only, not additional work in dwm.exe or GPU.
CPU is normalized across logical processors, and memory averages/maxima
are sampled, not lifetime peaks. Changing theme, material, polling interval,
moving/resizing, switching tab, minimizing or requesting process termination cancels an active
test. F5 cancels or starts a new test. For a second benchmark, switch to Eco
with F4 and wait for the UI to settle before starting F5 again. The optional
PowerShell script remains for independent external CI measurement.

Select a process row and press Delete or the End button to explicitly request
termination. Default confirmation is No. The operation rejects critical,
known shell/system, Windows-directory, same-PID and other-user/session
targets. OS permissions apply; no elevation or debug privilege is requested.
Unsaved data may be lost if the selected process is forcibly terminated.
The three working sections are Processes, Performance (live CPU and RAM
history, logical processors, thread/process counts, available physical
memory, uptime) and Details (PID, observed parent PID, CPU share, cumulative
CPU seconds, working set, private committed bytes, threads). Click a tab
or use F6. Private bytes and cumulative CPU are read from the same existing
process query; unavailable values remain dashes. Parent PID is informational,
not an identity token. Application history, Startup, Users, Services,
advanced GPU/disk/network metrics, accessibility, custom refraction of
actual desktop imagery and system replacement remain future work.

## License

MIT — see [LICENSE](LICENSE). Independently implemented; no WinRust/Argus code
is incorporated.

## О проекте (RU)

RWin — самостоятельная системная среда для Windows 11 Home и Pro. Цель:
собственный рабочий стол, панель задач, проводник, системные инструменты,
единый оригинальный дизайн Liquid Glass и прямая, проверяемая, обратимая
системная интеграция согласно ТЗ. Ядро Windows и защитные механизмы сохраняются.

Текущая версия — v0.9.1 preview, **не готовая оболочка и не установщик**.
Четыре библиотеки и диагностическое приложение собираются на Fedora без
сторонних Cargo-зависимостей; команды выше подходят для локальной проверки.
`status` читает сведения об окружении, `modules` показывает каталог модулей,
`plan` строит порядок зависимостей без изменений, `theme` показывает общие
дизайн-токены без графического рендеринга.

`rwin-taskmgr.exe` — первое нативное окно: монитор процессов, показатели ЦП
и оперативной памяти, графики истории, собственная рамка, сортировка,
фильтр, прокрутка, темы и три режима стеклянного материала. F2 — тема, F3 — Glass / Crystal / Solid, F4 переключает интервалы запроса: 250 мс (баланс), 50 мс (быстрый режим) и 3 с (экономичный). `--fast` и `--eco` выбирают режим запуска. Реальная частота зависит от планировщика Windows; топология окон обновляется не чаще одного раза в 250 мс, история — примерно раз в секунду (в Эко — раз в три секунды). При сворачивании опрос приостанавливается. Цель: не
более 20 МиБ рабочего набора и менее 1% ЦП в экономичном режиме;
в v0.3.0 на модифицированной Windows 11 Pro пользователь получил 0,285% ЦП,
16,79 МиБ среднего и 16,84 МиБ максимального измеренного рабочего набора.
Режим опроса и материал в том замере не зафиксированы.
В v0.4.0 тест запускается кнопкой «Тест F5» или клавишей F5, без PowerShell.
По истечении минуты внизу отображаются средняя загрузка ЦП, средний и
максимальный измеренный рабочий набор, а также private bytes. Для сравнения
режимов запускайте отдельный тест после переключения F3/F4 и не изменяйте окно.
В v0.5.1 Glass и Crystal используют собственное прозрачное стекло Clear:
холодная синяя тонировка, тонкие светлые кромки и скругления, без захвата
экрана. F7 переключает на системный Desktop Acrylic (размытие DWM), которое
зависит от Windows и драйвера и может выглядеть непрозрачным. Clear сам по себе
не размывает реальный фон. При ошибке используется непрозрачный резервный режим.
Повторный замер F5 необходим: Clear использует полноразмерный буфер окна.
F6 или щелчок по вкладке — «Процессы», «Производительность» и «Подробности».
**Обзор по умолчанию:** приложения с наблюдаемыми окнами, фоновые процессы, компоненты Windows по пути и неопределённые. Категория не подтверждает подлинность. Названия и иконки берутся из ресурсов исполняемых файлов в ограниченном фоновом задании; отображается число наблюдаемых окон и один заголовок. В/В показывает суммарное чтение и запись (не отдельные диск/сеть), неизвестные значения обозначены тире. `--list --no-signatures` — облегчённый режим без обзора и проверки подписей.

F8 (или кнопка «Обзор / Список / Дерево / Приложения F8») переключает представление
процессов; +/− раскрывают и сворачивают ветви. Поиск показывает цепочку
родителей найденных процессов, сортировка действует в пределах ветвей.
В дереве показатели относятся к отдельному процессу, а не сумме ветви.
В режиме «Приложения» объединяются только одинаковые подтверждённые пути EXE.
В заголовке показываются суммарные ЦП, рабочие наборы памяти и потоки;
неполные показатели отображаются прочерком. Сумма рабочих наборов может
повторно учитывать общие страницы. Группа не является целью завершения.
Маленький щит под именем реального процесса показывает подтверждённую локальную
Authenticode-подпись файла Windows на диске (встроенную или каталожную),
издателя Windows и корень Microsoft. Проверка отзыва использует только локальный
кэш: при ошибке, недоступном файле или неизвестном результате щит не рисуется.
Это не антивирусная проверка и не подтверждение памяти запущенного процесса.
Отсутствие щита не означает вредоносность; завершение защищённых процессов
по-прежнему запрещено. F9 включает/выключает проверки строк и двухстрочный
режим; `--no-signatures` отключает запуск фоновой проверки. Кэш ограничен,
результаты устаревают через 180 секунд; проверяются только видимые строки. С v0.9.1 подлинность обновляется по событию завершения проверки, а не по таймеру показателей, и сразу запускается следующая проверка. Время самой криптографической проверки зависит от файла, диска и локальной базы доверия.
Группировка по пути сама по себе не является доказательством доверия.
Раздел «Подробности» остаётся плоским списком.
Графики производительности показывают ЦП и память, подробности — PID, PPID,
накопленное время ЦП, рабочий набор, private bytes и потоки.
История приложений, автозагрузка, пользователи и службы будут добавляться
следующими итерациями. Собственное преломление реального рабочего стола
пока не реализовано: размытие выполняет DWM в отдельном режиме. Завершение выбранного обычного процесса требует
подтверждения; защищённые цели отклоняются. EXE не подписан: предупреждения
браузера возможны, контрольные суммы прилагаются к артефакту CI.

Настоящая Windows 11 Home/Pro обязательна для проверки полной замены и
аварийного восстановления. Сборка GitHub Actions не является доказательством
этой совместимости.
