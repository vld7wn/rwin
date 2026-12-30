# RWin

Self-contained Windows 11 user environment — an open-source project written in Rust.
The target is direct, verified, reversible replacement of agreed Windows
user-facing components on Home and Pro, with an original Liquid Glass design
system. It is not a kernel replacement or an overlay on stock Explorer.

**Current state: foundation, not a Windows shell or installer.** The workspace
contains read-only host diagnostics, a module dependency model, original visual
tokens, and an integration review gate. No system changes are implemented.

## Documentation

- [Technical specification v1.0 (Russian)](docs/spec/RWin_TZ_v1.0.md)
- [Stage 0 integration discovery](docs/integration/stage-0-discovery.md)
- [Foundation ADR](docs/adr/0001-portable-foundation.md)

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
workspace on Linux and Windows and, after success, uploads
`rwin-diagnostics.exe` as a build artifact. This is a diagnostic program,
not a replacement shell. Windows Server CI runners do not validate Windows
11 Home/Pro integration or GPU effects. The independent recovery and real
Windows integration gates remain mandatory.

## License

MIT — see [LICENSE](LICENSE). Independently implemented; no WinRust/Argus code
is incorporated.

## О проекте (RU)

RWin — самостоятельная системная среда для Windows 11 Home и Pro. Цель:
собственный рабочий стол, панель задач, проводник, системные инструменты,
единый оригинальный дизайн Liquid Glass и прямая, проверяемая, обратимая
системная интеграция согласно ТЗ. Ядро Windows и защитные механизмы сохраняются.

Текущая версия — фундамент, **не готовая оболочка и не установщик**.
Четыре библиотеки и диагностическое приложение собираются на Fedora без
сторонних Cargo-зависимостей; команды выше подходят для локальной проверки.
`status` читает сведения об окружении, `modules` показывает каталог модулей,
`plan` строит порядок зависимостей без изменений, `theme` показывает общие
дизайн-токены без графического рендеринга.

Настоящая Windows 11 Home/Pro обязательна для проверки полной замены и
аварийного восстановления. Сборка GitHub Actions не является доказательством
этой совместимости.
