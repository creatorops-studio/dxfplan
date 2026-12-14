//! End-to-end CLI tests: run the real binary against the sample plans
//! in a temp directory and check the artifacts it produces.

use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

fn bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_dxfplan"))
}

fn tmpdir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("dxfplan-cli-{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn sample_plan() -> String {
    let out = Command::new(bin())
        .args(["template", "two-bed"])
        .output()
        .unwrap();
    assert!(out.status.success());
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn version_is_0_1_0() {
    let out = Command::new(bin()).arg("--version").output().unwrap();
    assert!(out.status.success());
    assert!(String::from_utf8(out.stdout).unwrap().contains("0.1.0"));
}

#[test]
fn validate_and_report_sample() {
    let dir = tmpdir("validate");
    let plan = dir.join("plan.json");
    std::fs::write(&plan, sample_plan()).unwrap();
    let out = Command::new(bin())
        .args(["validate", plan.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(String::from_utf8(out.stdout).unwrap().contains("0 errors"));
    let out = Command::new(bin())
        .args(["report", plan.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(out.status.success());
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.contains("Living"));
    assert!(text.contains("34.00"));
}

#[test]
fn build_produces_dxf_svg_png() {
    let dir = tmpdir("build");
    let plan = dir.join("plan.json");
    std::fs::write(&plan, sample_plan()).unwrap();
    let dxf = dir.join("out.dxf");
    let svg = dir.join("out.svg");
    let png = dir.join("out.png");
    let out = Command::new(bin())
        .args([
            "build",
            plan.to_str().unwrap(),
            "-o",
            dxf.to_str().unwrap(),
            "--svg",
            svg.to_str().unwrap(),
            "--png",
            png.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let dxf_text = std::fs::read_to_string(&dxf).unwrap();
    assert!(dxf_text.contains("AC1009"));
    assert!(dxf_text.contains("$INSUNITS"));
    assert_eq!(dxf_text.matches("\nLINE\n").count(), 70);
    assert_eq!(dxf_text.matches("\nARC\n").count(), 2);
    assert_eq!(dxf_text.matches("\nTEXT\n").count(), 6);
    let svg_text = std::fs::read_to_string(&svg).unwrap();
    assert!(svg_text.contains("<svg"));
    assert!(svg_text.contains("Living"));
    let png_bytes = std::fs::read(&png).unwrap();
    assert_eq!(&png_bytes[..8], b"\x89PNG\r\n\x1a\n");
    assert!(png_bytes.len() > 10_000);
}

#[test]
fn invalid_plan_is_refused_with_exit_2_and_no_output() {
    let dir = tmpdir("invalid");
    let bad = r#"{"name":"Bad","units":"mm",
        "rooms":[{"name":"A","x":0,"y":0,"w":5000,"h":4000},{"name":"B","x":4000,"y":0,"w":2000,"h":2000}],
        "walls":[],"doors":[],"windows":[],"dimensions":[]}"#;
    let plan = dir.join("bad.json");
    std::fs::write(&plan, bad).unwrap();
    let out = Command::new(bin())
        .args(["validate", plan.to_str().unwrap()])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(
        String::from_utf8(out.stdout)
            .unwrap()
            .contains("room-overlap")
    );
    let dxf = dir.join("out.dxf");
    let out = Command::new(bin())
        .args(["build", plan.to_str().unwrap(), "-o", dxf.to_str().unwrap()])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(!dxf.exists(), "invalid plan must not produce output");
}

#[cfg(unix)]
#[test]
fn build_refuses_symlinked_output() {
    let dir = tmpdir("symlink-out");
    let plan = dir.join("plan.json");
    std::fs::write(&plan, sample_plan()).unwrap();
    let victim = dir.join("victim.txt");
    std::fs::write(&victim, b"VICTIM-CONTENT-DO-NOT-DELETE").unwrap();
    let link = dir.join("outlink.dxf");
    std::os::unix::fs::symlink(&victim, &link).unwrap();
    let out = Command::new(bin())
        .args([
            "build",
            plan.to_str().unwrap(),
            "-o",
            link.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8(out.stderr).unwrap().contains("symlink"));
    assert_eq!(
        std::fs::read(&victim).unwrap(),
        b"VICTIM-CONTENT-DO-NOT-DELETE",
        "victim must be untouched"
    );
}

#[test]
fn validate_text_output_escapes_control_characters() {
    // A plan name with ESC sequences must not reach the terminal raw.
    let dir = tmpdir("ctrl");
    let plan = dir.join("ctrl.json");
    std::fs::write(
        &plan,
        "{\"name\":\"X\\u001b[2J\\u001b[31mRED\",\"units\":\"mm\",\"rooms\":[],\"walls\":[],\"doors\":[],\"windows\":[],\"dimensions\":[]}",
    )
    .unwrap();
    let out = Command::new(bin())
        .args(["validate", plan.to_str().unwrap()])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert!(!stdout.contains('\u{1b}'), "raw ESC must not reach stdout");
    assert!(stdout.contains("\\u{1b}"), "ESC should be shown escaped");
    assert!(stdout.contains("bad-text"));
}

#[test]
fn build_refuses_to_overwrite_its_input() {
    let dir = tmpdir("overwrite");
    let plan = dir.join("plan.json");
    std::fs::write(&plan, sample_plan()).unwrap();
    let out = Command::new(bin())
        .args([
            "build",
            plan.to_str().unwrap(),
            "-o",
            plan.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(
        String::from_utf8(out.stderr)
            .unwrap()
            .contains("refusing to overwrite")
    );
    // The input is untouched.
    assert!(
        std::fs::read_to_string(&plan)
            .unwrap()
            .contains("Two-bedroom apartment")
    );
}

#[test]
fn benchmark_reports_ratio_above_3() {
    let dir = tmpdir("bench");
    let plan = dir.join("plan.json");
    std::fs::write(&plan, sample_plan()).unwrap();
    let out = Command::new(bin())
        .args(["benchmark", plan.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let ratio = v["token_ratio"].as_f64().unwrap();
    assert!(ratio > 3.0, "ratio {ratio}");
    assert!(v["spec_tokens"].as_u64().unwrap() > 100);
    assert!(v["hand_dxf_tokens"].as_u64().unwrap() > v["spec_tokens"].as_u64().unwrap());
}

#[test]
fn mcp_serves_initialize_and_tools_list() {
    let mut child = Command::new(bin())
        .arg("mcp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let input = concat!(
        "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\",\"params\":{}}\n",
        "{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"tools/list\",\"params\":{}}\n",
    );
    child
        .stdin
        .as_mut()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    drop(child.stdin.take());
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.contains("\"dxfplan\""));
    assert!(text.contains("dxfplan_build"));
    assert!(text.contains("dxfplan_validate"));
    assert!(text.contains("dxfplan_benchmark"));
}

#[test]
fn duplicate_preview_destination_refused_before_writing_dxf() {
    let dir = tmpdir("same-preview");
    std::fs::write(dir.join("plan.json"), sample_plan()).unwrap();
    let out = Command::new(bin())
        .current_dir(&dir)
        .args([
            "build",
            "plan.json",
            "-o",
            "out.dxf",
            "--svg",
            "preview",
            "--png",
            "./preview",
        ])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stderr).contains("distinct"));
    assert!(!dir.join("out.dxf").exists() && !dir.join("preview").exists());
}

#[test]
fn conflicting_input_preview_does_not_overwrite_existing_dxf() {
    let dir = tmpdir("input-preview");
    let original = sample_plan();
    std::fs::write(dir.join("plan.json"), &original).unwrap();
    std::fs::write(dir.join("out.dxf"), "previous").unwrap();
    let out = Command::new(bin())
        .current_dir(&dir)
        .args(["build", "plan.json", "-o", "out.dxf", "--png", "plan.json"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(
        std::fs::read_to_string(dir.join("plan.json")).unwrap(),
        original
    );
    assert_eq!(
        std::fs::read_to_string(dir.join("out.dxf")).unwrap(),
        "previous"
    );
}
