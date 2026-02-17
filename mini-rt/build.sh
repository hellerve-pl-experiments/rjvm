#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
OUT="$ROOT/out"
SRC="$ROOT/src"

rm -rf "$OUT"
mkdir -p "$OUT/classes"

if ! command -v javac >/dev/null 2>&1; then
  echo "javac not found"
  exit 1
fi
if ! command -v jar >/dev/null 2>&1; then
  echo "jar not found"
  exit 1
fi

# Placeholder build; full mini-rt packaging comes in Milestone F.
find "$SRC" -name '*.java' > "$OUT/sources.txt"
if [[ -s "$OUT/sources.txt" ]]; then
  javac -source 7 -target 7 -d "$OUT/classes" @"$OUT/sources.txt" || true
fi

jar --create --file "$OUT/mini-rt.jar" -C "$OUT/classes" . || true

echo "mini-rt placeholder build complete: $OUT/mini-rt.jar"
