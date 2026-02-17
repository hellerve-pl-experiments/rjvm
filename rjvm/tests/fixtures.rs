use std::path::{Path, PathBuf};
use std::process::Command;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("workspace root")
        .to_path_buf()
}

fn run_fixture(root: &Path, fixture_name: &str) {
    let fixture = root.join(format!("fixtures/{fixture_name}"));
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
    assert!(
        !srcs.is_empty(),
        "fixture must include at least one .java file"
    );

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
    let javac_status = javac.status().expect("failed to execute javac");
    assert!(javac_status.success(), "javac should succeed");

    let rjvm = env!("CARGO_BIN_EXE_rjvm");
    let mut cmd = Command::new(rjvm);
    cmd.arg("--cp").arg(&build_dir).arg("Main");
    let run_args_path = fixture.join("run_args.txt");
    if run_args_path.exists() {
        let args_text = std::fs::read_to_string(run_args_path).expect("read run args");
        for line in args_text.lines() {
            if !line.is_empty() {
                cmd.arg(line);
            }
        }
    }
    let output = cmd.output().expect("failed to run rjvm");

    let expected = std::fs::read_to_string(fixture.join("expected_exit_code.txt"))
        .expect("read expected")
        .trim()
        .parse::<i32>()
        .expect("parse expected exit code");

    assert_eq!(output.status.code(), Some(expected));

    let expected_stdout_path = fixture.join("expected_stdout.txt");
    if expected_stdout_path.exists() {
        let expected_stdout = std::fs::read_to_string(expected_stdout_path)
            .expect("read expected stdout")
            .trim_end()
            .to_string();
        let actual_stdout = String::from_utf8(output.stdout)
            .expect("stdout must be utf8")
            .trim_end()
            .to_string();
        assert_eq!(actual_stdout, expected_stdout);
    }
}

#[test]
fn runs_fixtures() {
    if Command::new("javac").arg("-version").output().is_err() {
        eprintln!("javac not found, skipping fixture test");
        return;
    }

    let root = repo_root();
    run_fixture(&root, "int_main");
    run_fixture(&root, "static_calls");
    run_fixture(&root, "objects_dispatch");
    run_fixture(&root, "exceptions");
    run_fixture(&root, "arrays_switches");
    run_fixture(&root, "hello_world");
    run_fixture(&root, "print_stream");
    run_fixture(&root, "gc_smoke");
    run_fixture(&root, "entry_args");
    run_fixture(&root, "class_init_once");
    run_fixture(&root, "casts_instanceof");
    run_fixture(&root, "stress_json_java");
    run_fixture(&root, "opcodes_numeric");
    run_fixture(&root, "opcodes_remaining");
    run_fixture(&root, "opcodes_non_reserved");
}
