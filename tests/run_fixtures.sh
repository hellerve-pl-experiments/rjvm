#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

if ! command -v javac >/dev/null 2>&1; then
  echo "javac not found; skipping fixture run"
  exit 0
fi

run_fixture() {
  local name="$1"
  local fix="$ROOT/fixtures/$name"
  local build="$fix/build"
  local src_dir="$fix/src"
  local exp_exit
  exp_exit="$(cat "$fix/expected_exit_code.txt")"
  local exp_out_file="$fix/expected_stdout.txt"
  local run_args_file="$fix/run_args.txt"

  mkdir -p "$build"
  local -a src_files=()
  while IFS= read -r file; do
    src_files+=("$file")
  done < <(find "$src_dir" -name '*.java' | sort)
  javac -source 7 -target 7 -d "$build" "${src_files[@]}"

  set +e
  local out
  local -a run_args=()
  if [[ -f "$run_args_file" ]]; then
    while IFS= read -r line; do
      if [[ -n "$line" ]]; then
        run_args+=("$line")
      fi
    done < "$run_args_file"
  fi
  if [[ ${#run_args[@]} -gt 0 ]]; then
    out="$(cargo run -q -p rjvm -- --cp "$build" Main "${run_args[@]}")"
  else
    out="$(cargo run -q -p rjvm -- --cp "$build" Main)"
  fi
  local status=$?
  set -e

  if [[ "$status" != "$exp_exit" ]]; then
    echo "$name failed: expected exit code $exp_exit, got $status"
    exit 1
  fi

  if [[ -f "$exp_out_file" ]]; then
    local expected_out
    expected_out="$(cat "$exp_out_file")"
    if [[ "$out" != "$expected_out" ]]; then
      echo "$name failed: stdout mismatch"
      echo "expected:"
      printf '%s\n' "$expected_out"
      echo "actual:"
      printf '%s\n' "$out"
      exit 1
    fi
  fi

  echo "$name: ok (exit=$status)"
}

run_fixture "int_main"
run_fixture "static_calls"
run_fixture "objects_dispatch"
run_fixture "exceptions"
run_fixture "arrays_switches"
run_fixture "hello_world"
run_fixture "print_stream"
run_fixture "gc_smoke"
run_fixture "entry_args"
run_fixture "class_init_once"
run_fixture "casts_instanceof"
run_fixture "stress_json_java"
run_fixture "opcodes_numeric"
run_fixture "opcodes_remaining"
run_fixture "opcodes_non_reserved"
