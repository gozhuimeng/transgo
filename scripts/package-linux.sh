#!/usr/bin/env bash
# Linux x64 发布打包：构建标准版与内嵌字体版 GUI，产出两个独立 tar.gz 发行包。
# 用法：scripts/package-linux.sh [--version X.Y.Z] [--out-dir DIR] [--skip-build]
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

VERSION=""
OUT_DIR="$ROOT/dist/release"
SKIP_BUILD=0
while [[ $# -gt 0 ]]; do
  case "$1" in
    --version) VERSION="$2"; shift 2 ;;
    --out-dir) OUT_DIR="$2"; shift 2 ;;
    --skip-build) SKIP_BUILD=1; shift ;;
    *) echo "unknown argument: $1" >&2; exit 2 ;;
  esac
done

if [[ -z "$VERSION" ]]; then
  VERSION="$(awk -F'"' '/^version = /{print $2; exit}' Cargo.toml)"
fi

if [[ "$SKIP_BUILD" -eq 0 ]]; then
  cargo build --release -p transgo-cli
fi
CLI_BIN="$ROOT/target/release/transgo"
if [[ ! -x "$CLI_BIN" ]]; then
  echo "missing CLI binary: $CLI_BIN (run without --skip-build)" >&2
  exit 1
fi

mkdir -p "$OUT_DIR"
STAGE="$OUT_DIR/.stage-linux"
rm -rf "$STAGE"
mkdir -p "$STAGE"

pack_variant() {
  local variant="$1"
  local label="$2"
  if [[ "$SKIP_BUILD" -eq 0 ]]; then
    if [[ "$variant" == "embedded-font" ]]; then
      cargo build --release -p transgo-gui --features embedded-font
    else
      cargo build --release -p transgo-gui
    fi
  fi
  local gui_bin="$ROOT/target/release/transgo-gui"
  if [[ ! -x "$gui_bin" ]]; then
    echo "missing GUI binary: $gui_bin (run without --skip-build)" >&2
    exit 1
  fi

  local dir="$STAGE/$variant"
  rm -rf "$dir"
  mkdir -p "$dir"
  cp "$CLI_BIN" "$dir/transgo"
  cp "$gui_bin" "$dir/transgo-gui"
  cp "$ROOT/packaging/linux/README.txt" "$dir/README.txt"
  chmod 755 "$dir/transgo" "$dir/transgo-gui"

  local files=(transgo transgo-gui README.txt)
  if [[ "$variant" == "embedded-font" ]]; then
    cp "$ROOT/crates/transgo-gui/assets/OFL.txt" "$dir/OFL.txt"
    files+=(OFL.txt)
  fi

  local archive="transgo-v${VERSION}-linux-x64-${variant}.tar.gz"
  tar -C "$dir" -czf "$OUT_DIR/$archive" "${files[@]}"
  echo "packaged $archive (${label})"
}

pack_variant standard "标准版"
pack_variant embedded-font "内嵌字体版"
rm -rf "$STAGE"
ls -lh "$OUT_DIR"/transgo-v"${VERSION}"-linux-x64-*.tar.gz
