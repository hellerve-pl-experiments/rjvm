use std::path::{Path, PathBuf};
use std::process::Command;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("workspace root")
        .to_path_buf()
}

fn compile_fixture(fixture: &Path) {
    let src_dir = fixture.join("src");
    let build_dir = fixture.join("build");
    std::fs::create_dir_all(&build_dir).expect("create build dir");

    let mut srcs = Vec::new();
    for entry in std::fs::read_dir(&src_dir).expect("read src dir") {
        let path = entry.expect("read src entry").path();
        if path.extension().and_then(|ext| ext.to_str()) == Some("java") {
            srcs.push(path);
        }
    }
    srcs.sort();
    assert!(!srcs.is_empty(), "fixture must include .java sources");

    let mut javac = Command::new("javac");
    javac
        .arg("-source")
        .arg("7")
        .arg("-target")
        .arg("7")
        .arg("-d")
        .arg(&build_dir);
    for src in &srcs {
        javac.arg(src);
    }
    let status = javac.status().expect("run javac");
    assert!(status.success(), "javac should succeed");
}

fn fixture_args(fixture: &Path) -> Vec<String> {
    let run_args_path = fixture.join("run_args.txt");
    if !run_args_path.exists() {
        return vec![];
    }
    std::fs::read_to_string(run_args_path)
        .expect("read run args")
        .lines()
        .filter(|line| !line.is_empty())
        .map(ToString::to_string)
        .collect()
}

fn run_hotspot(build_dir: &Path, args: &[String]) -> (Option<i32>, String, String) {
    let mut cmd = Command::new("java");
    cmd.arg("-cp").arg(build_dir).arg("Main");
    for arg in args {
        cmd.arg(arg);
    }
    let out = cmd.output().expect("run java");
    (
        out.status.code(),
        String::from_utf8(out.stdout).expect("stdout utf8"),
        String::from_utf8(out.stderr).expect("stderr utf8"),
    )
}

fn run_rjvm(build_dir: &Path, args: &[String]) -> (Option<i32>, String, String) {
    let rjvm = env!("CARGO_BIN_EXE_rjvm");
    let mut cmd = Command::new(rjvm);
    cmd.arg("--cp").arg(build_dir).arg("Main");
    for arg in args {
        cmd.arg(arg);
    }
    let out = cmd.output().expect("run rjvm");
    (
        out.status.code(),
        String::from_utf8(out.stdout).expect("stdout utf8"),
        String::from_utf8(out.stderr).expect("stderr utf8"),
    )
}

fn assert_fixture_matches_hotspot(root: &Path, fixture_name: &str) {
    let fixture = root.join(format!("fixtures/{fixture_name}"));
    let build_dir = fixture.join("build");
    compile_fixture(&fixture);
    let args = fixture_args(&fixture);

    let (java_code, java_out, java_err) = run_hotspot(&build_dir, &args);
    let (rjvm_code, rjvm_out, rjvm_err) = run_rjvm(&build_dir, &args);

    assert_eq!(
        rjvm_code, java_code,
        "exit code mismatch for {fixture_name}"
    );
    assert_eq!(
        rjvm_out.trim_end(),
        java_out.trim_end(),
        "stdout mismatch for {fixture_name}"
    );
    assert_eq!(
        rjvm_err.trim_end(),
        java_err.trim_end(),
        "stderr mismatch for {fixture_name}"
    );
}

#[test]
fn hotspot_and_rjvm_match_on_supported_void_main_fixtures() {
    if Command::new("javac").arg("-version").output().is_err()
        || Command::new("java").arg("-version").output().is_err()
    {
        eprintln!("java/javac not found, skipping differential test");
        return;
    }

    let root = repo_root();
    for fixture in [
        "entry_args",
        "hello_world",
        "print_stream",
        "gc_smoke",
        "class_init_once",
        "casts_instanceof",
        "opcodes_numeric",
        "opcodes_remaining",
        "stress_json_java",
    ] {
        assert_fixture_matches_hotspot(&root, fixture);
    }
}
