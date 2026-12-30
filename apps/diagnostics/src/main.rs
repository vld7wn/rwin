#![forbid(unsafe_code)]

use std::process::ExitCode;

use rwin_core::modules::{CATALOG, ModuleId, dependency_plan};
use rwin_core::target::{TargetAssessment, assess_target};
use rwin_integration::{AcceptanceEvidence, GateAssessment, assess_gate};
use rwin_platform::probe_host;
use rwin_ui::{Motion, Quality, Theme, ThemeMode};

const HELP: &str = "RWin diagnostics — read-only foundation
Usage:
  rwin-diagnostics status
  rwin-diagnostics modules
  rwin-diagnostics plan <module> [<module> ...]
  rwin-diagnostics theme [light|dark] [high|balanced|solid] [standard|reduced]
  rwin-diagnostics --help
  rwin-diagnostics --version

No command installs RWin, redirects an application, or changes Windows.";

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("Error: {message}\nUse --help for usage.");
            ExitCode::from(2)
        }
    }
}

fn run(args: &[String]) -> Result<(), String> {
    match args.first().map(String::as_str) {
        None | Some("--help" | "-h" | "help") if args.len() <= 1 => {
            println!("{HELP}");
        }
        Some("--version" | "-V") if args.len() == 1 => {
            println!("rwin-diagnostics {}", env!("CARGO_PKG_VERSION"));
        }
        Some("status") if args.len() == 1 => print_status(&[ModuleId::Shell]),
        Some("modules") if args.len() == 1 => print_modules(),
        Some("plan") if args.len() >= 2 => {
            let ids = args[1..]
                .iter()
                .map(|arg| arg.parse::<ModuleId>())
                .collect::<Result<Vec<_>, _>>()?;
            let ordered = dependency_plan(CATALOG, &ids).map_err(|error| error.to_string())?;
            println!("Dependency-first dry-run plan (no changes):");
            for (index, id) in ordered.iter().enumerate() {
                println!("{:02}. {}", index + 1, id);
            }
            print_status(&ids);
        }
        Some("theme") if args.len() <= 4 => {
            let mode = match args.get(1).map(String::as_str).unwrap_or("dark") {
                "light" => ThemeMode::Light,
                "dark" => ThemeMode::Dark,
                other => return Err(format!("unknown theme: {other}")),
            };
            let quality = match args.get(2).map(String::as_str).unwrap_or("balanced") {
                "high" => Quality::High,
                "balanced" => Quality::Balanced,
                "solid" => Quality::Solid,
                other => return Err(format!("unknown quality: {other}")),
            };
            let motion = match args.get(3).map(String::as_str).unwrap_or("standard") {
                "standard" => Motion::Standard,
                "reduced" => Motion::Reduced,
                other => return Err(format!("unknown motion: {other}")),
            };
            print_theme(Theme::new(mode, quality, motion));
        }
        _ => return Err("invalid command or arguments".into()),
    }
    Ok(())
}

fn print_status(modules: &[ModuleId]) {
    let host = probe_host();
    println!("Host: {:?}", host.os);
    println!("Process architecture: {}", host.process_architecture);
    println!(
        "Native architecture: {}",
        host.native_architecture
            .map(|arch| arch.to_string())
            .unwrap_or_else(|| "not observed".into())
    );
    if let Some(windows) = &host.windows {
        println!(
            "Windows edition ID: {}",
            windows.edition_id.as_deref().unwrap_or("unavailable")
        );
        println!(
            "Windows version: {}",
            windows.display_version.as_deref().unwrap_or("unavailable")
        );
    }
    let target = assess_target(&host);
    match target {
        TargetAssessment::CandidateUnverified(candidate) => {
            println!("Target: candidate, unverified ({candidate})");
        }
        TargetAssessment::Blocked(reason) => println!("Target: blocked ({reason})"),
    }
    let mut observed = std::collections::BTreeSet::new();
    for &module in modules {
        if !observed.insert(module) {
            continue;
        }
        match assess_gate(module, target, &AcceptanceEvidence::default()) {
            GateAssessment::Blocked(blockers) => {
                println!("Integration gate: blocked ({module})");
                for blocker in blockers {
                    println!(" - {blocker}");
                }
            }
            GateAssessment::ReadyForReview => {
                println!("Integration gate: review required ({module})");
            }
        }
    }
    println!("Read-only: no system changes.");
}

fn print_modules() {
    for spec in CATALOG {
        let dependencies = spec
            .dependencies
            .iter()
            .map(|id| id.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        println!(
            "{} [{}] — {} (depends on: {})",
            spec.id,
            spec.stage,
            spec.purpose,
            if dependencies.is_empty() {
                "none"
            } else {
                &dependencies
            }
        );
    }
}

fn print_theme(theme: Theme) {
    println!("Provisional RWin design tokens (not rendered):");
    println!("Mode: {:?}; quality: {:?}", theme.mode, theme.quality);
    println!("Background: {}", theme.palette.background);
    println!("Opaque surface: {}", theme.palette.solid_surface);
    println!("Text: {}", theme.palette.text);
    println!("Secondary text: {}", theme.palette.secondary_text);
    println!("Accent: {}", theme.palette.accent);
    println!("Accent text: {}", theme.palette.on_accent);
    println!("Border: {}", theme.palette.border);
    println!("Focus: {}", theme.palette.focus);
    println!(
        "Material: blur={} dp, opacity={:.2}, highlights={:.2}, refraction={}",
        theme.material.blur_dp,
        theme.material.surface_opacity,
        theme.material.highlight_opacity,
        theme.material.refraction_enabled
    );
    println!("Spacing: {:?}", theme.layout.spacing_dp);
    println!("Radii: {:?}", theme.layout.radius_dp);
    println!("Type sizes: {:?}", theme.layout.type_sizes_dp);
    println!("Motion: {:?}", theme.motion);
    println!(
        "Opaque text contrast: {:.2}:1",
        theme.palette.text.contrast_ratio(theme.palette.solid_surface)
    );
}
