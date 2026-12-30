# RWin

Self-contained Windows 11 user environment — an open-source project written in Rust.
The target is direct, verified, reversible replacement of agreed Windows
user-facing components on Home and Pro, with an original Liquid Glass design
system. It is not a kernel replacement or an overlay on stock Explorer.

**Current state: v0.3.0 preview, not a Windows shell or installer.** The workspace
contains read-only host diagnostics, a module dependency model, original visual
tokens, a native process monitor with explicit guarded process control, and an integration review gate. No system replacement or configuration changes are implemented.

## Documentation

- [Technical specification v1.0 (Russian)](docs/spec/RWin_TZ_v1.0.md)
- [Stage 0 integration discovery](docs/integration/stage-0-discovery.md)
- [Foundation ADR](docs/adr/0001-portable-foundation.md)

- [Native monitor v0.3.0 ADR](docs/adr/0003-monitor-frame-and-control.md)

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
metrics are sampled via documented Win32 query APIs once per second
(three seconds in eco mode). Sampling stops while minimized. The list
supports column sorting, text/PID filtering, scrolling, light/dark and
three material profiles, a custom resizable caption, and bounded CPU/memory histories. The footer displays the monitor's own working set
and CPU share. CPU values require two samples; inaccessible values are not
treated as zero. Working set includes shared pages and is not private memory.
The prototype is unsigned; browser or SmartScreen reputation warnings may
still occur. Use the published CI artifact and compare its checksums.

Performance goals on the real test VM: working set at or below 20 MiB and
average CPU below 1% in eco mode. A v0.2.0 snapshot on the modified
Windows 11 Pro VM showed 16.2 MiB working set and 0.0% rounded instantaneous
CPU; this was not a minute-long benchmark and does not establish v0.3.0 usage.

To benchmark (one monitor instance running, PowerShell in the extracted folder):
    
    .\measure-rwin.ps1 -Mode normal
    .\measure-rwin.ps1 -Mode eco

Switch the app to Eco with F4 before the second run. The script reads CPU
time, working set and private bytes for 60 seconds; it does not change Windows.

Select a process row and press Delete or the End button to explicitly request
termination. Default confirmation is No. The operation rejects critical,
known shell/system, Windows-directory, same-PID and other-user/session
targets. OS permissions apply; no elevation or debug privilege is requested.
Unsaved data may be lost if the selected process is forcibly terminated.
System replacement, advanced GPU/disk/network metrics, accessibility
integration and desktop-backdrop refraction remain future work.

## License

MIT — see [LICENSE](LICENSE). Independently implemented; no WinRust/Argus code
is incorporated.

## О проекте (RU)

RWin — самостоятельная системная среда для Windows 11 Home и Pro. Цель:
собственный рабочий стол, панель задач, проводник, системные инструменты,
единый оригинальный дизайн Liquid Glass и прямая, проверяемая, обратимая
системная интеграция согласно ТЗ. Ядро Windows и защитные механизмы сохраняются.

Текущая версия — v0.3.0 preview, **не готовая оболочка и не установщик**.
Четыре библиотеки и диагностическое приложение собираются на Fedora без
сторонних Cargo-зависимостей; команды выше подходят для локальной проверки.
`status` читает сведения об окружении, `modules` показывает каталог модулей,
`plan` строит порядок зависимостей без изменений, `theme` показывает общие
дизайн-токены без графического рендеринга.

`rwin-taskmgr.exe` — первое нативное окно: монитор процессов, показатели ЦП
и оперативной памяти, графики истории, собственная рамка, сортировка,
фильтр, прокрутка, темы и три режима стеклянного материала. F2 — тема, F3 — материал, F4 — экономичный опрос
раз в три секунды. При сворачивании опрос приостанавливается. Цель: не
более 20 МиБ рабочего набора и менее 1% ЦП в экономичном режиме;
в v0.2.0 наблюдались 16,2 МиБ и округлённые 0,0% в одном замере,\nа для v0.3.0 нужен минутный тест. Скрипт measure-rwin.ps1 только читает\nрабочий набор, private bytes и накопленное время ЦП. Завершение выбранного\nобычного процесса требует подтверждения; защищённые цели отклоняются. EXE не подписан: предупреждения
браузера возможны, контрольные суммы прилагаются к артефакту CI.

Настоящая Windows 11 Home/Pro обязательна для проверки полной замены и
аварийного восстановления. Сборка GitHub Actions не является доказательством
этой совместимости.
