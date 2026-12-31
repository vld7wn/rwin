#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
mod native;
#[cfg(any(windows, test))]
mod view;

fn main() -> std::process::ExitCode {
    #[cfg(windows)]
    {
        if std::env::args().nth(1).as_deref() == Some("--self-test") {
            return if native::self_test() { std::process::ExitCode::SUCCESS } else { std::process::ExitCode::FAILURE };
        }
        let mode = std::env::args().nth(1);
        let initial_mode=match mode.as_deref(){Some("--tree")=>view::ProcessMode::Tree,Some("--groups")=>view::ProcessMode::Applications,Some("--list")=>view::ProcessMode::List,_=>view::ProcessMode::Overview};
        if native::run(mode.as_deref() == Some("--ui-smoke"), mode.as_deref() == Some("--benchmark-smoke"), initial_mode, !std::env::args().any(|a|a=="--no-signatures")).is_ok() { std::process::ExitCode::SUCCESS } else { std::process::ExitCode::FAILURE }
    }
    #[cfg(not(windows))]
    {
        eprintln!("RWin Task Manager is a native Windows 11 application.");
        std::process::ExitCode::FAILURE
    }
}
