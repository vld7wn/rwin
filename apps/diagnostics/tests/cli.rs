use std::process::{Command, Output};

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rwin-diagnostics"))
        .args(args)
        .output()
        .expect("diagnostics binary should run")
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

#[test]
fn status_is_read_only_and_gate_is_blocked() {
    let output = run(&["status"]);
    assert!(output.status.success());
    let text = stdout(&output);
    assert!(text.contains("Integration gate: blocked"));
    assert!(text.contains("Read-only: no system changes."));
}

#[test]
fn plan_orders_dependencies_without_running_them() {
    let output = run(&["plan", "shell"]);
    assert!(output.status.success());
    let text = stdout(&output);
    assert!(text.contains("dry-run plan (no changes)"));
    assert!(text.contains("01. design"));
    assert!(text.contains("02. platform"));
    assert!(text.contains("03. recovery"));
    assert!(text.contains("04. integration"));
    assert!(text.contains("05. shell"));
}

#[test]
fn invalid_arguments_fail_without_changes() {
    for args in [
        vec!["plan", "invalid"],
        vec!["theme", "invalid"],
        vec!["activate"],
        vec!["status", "extra"],
    ] {
        let output = run(&args);
        assert_eq!(output.status.code(), Some(2));
        assert!(String::from_utf8_lossy(&output.stderr).contains("Error:"));
    }
}

#[test]
fn theme_solid_reduced_reports_no_blur() {
    let output = run(&["theme", "light", "solid", "reduced"]);
    assert!(output.status.success());
    let text = stdout(&output);
    assert!(text.contains("not rendered"));
    assert!(text.contains("blur=0 dp"));
    assert!(text.contains("fast_ms: 0"));
}
