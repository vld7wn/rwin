#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
mod native;
#[cfg(any(windows, test))]
mod view;

fn main() -> std::process::ExitCode {
    #[cfg(windows)]
    {
        let args:Vec<_>=std::env::args().skip(1).collect();
        let has=|flag:&str|args.iter().any(|a|a==flag);
        if has("--self-test") {
            return if native::self_test() { std::process::ExitCode::SUCCESS } else { std::process::ExitCode::FAILURE };
        }
        let initial_mode=if has("--tree"){view::ProcessMode::Tree}else if has("--groups"){view::ProcessMode::Applications}else if has("--list"){view::ProcessMode::List}else{view::ProcessMode::Overview};
        let poll_rate=if has("--fast"){view::PollRate::Fast}else if has("--eco"){view::PollRate::Eco}else{view::PollRate::Balanced};
        if native::run(has("--ui-smoke"),has("--benchmark-smoke"),initial_mode,!has("--no-signatures"),poll_rate).is_ok() { std::process::ExitCode::SUCCESS } else { std::process::ExitCode::FAILURE }
    }
    #[cfg(not(windows))]
    {
        eprintln!("RWin Task Manager is a native Windows 11 application.");
        std::process::ExitCode::FAILURE
    }
}
