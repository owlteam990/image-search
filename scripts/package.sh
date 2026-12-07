#!/usr/bin/env bash
# 把当前平台的 release 可执行文件打成可下载压缩包。
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

TARGET="${1:?usage: scripts/package.sh <rust-target> <os-arch> <tar.gz|zip>}"
PLATFORM="${2:?usage: scripts/package.sh <rust-target> <os-arch> <tar.gz|zip>}"
ARCHIVE="${3:?usage: scripts/package.sh <rust-target> <os-arch> <tar.gz|zip>}"

PYTHON_BIN="$(command -v python3 || command -v python || true)"
if [[ -z "$PYTHON_BIN" ]]; then
  echo "打包需要 python3 或 python" >&2
  exit 1
fi

VERSION="$("$PYTHON_BIN" - <<'PY'
import pathlib, re
text = pathlib.Path("Cargo.toml").read_text(encoding="utf-8")
match = re.search(r'^version\s*=\s*"([^"]+)"', text, re.M)
if not match:
    raise SystemExit("Cargo.toml 缺少 version")
print(match.group(1))
PY
)"

BIN_NAME="image-search"
if [[ "$TARGET" == *windows* ]]; then
  BIN_NAME="image-search.exe"
fi

TARGET_ROOT="${CARGO_TARGET_DIR:-target}"
BIN_PATH="${TARGET_ROOT}/${TARGET}/release/${BIN_NAME}"
if [[ ! -f "$BIN_PATH" ]]; then
  BIN_PATH="${TARGET_ROOT}/release/${BIN_NAME}"
fi
if [[ ! -f "$BIN_PATH" ]]; then
  BIN_PATH="target/${TARGET}/release/${BIN_NAME}"
fi
if [[ ! -f "$BIN_PATH" ]]; then
  BIN_PATH="target/release/${BIN_NAME}"
fi
if [[ ! -f "$BIN_PATH" ]]; then
  echo "找不到可执行文件: ${BIN_NAME}" >&2
  exit 1
fi

PKG="image-search-${VERSION}-${PLATFORM}"
STAGE="dist/${PKG}"
rm -rf "$STAGE"
mkdir -p "$STAGE"

cp "$BIN_PATH" "$STAGE/${BIN_NAME}"
if [[ -f .ort-src/lib/libonnxruntime.dylib ]]; then
  cp .ort-src/lib/libonnxruntime.dylib "$STAGE/libonnxruntime.dylib"
fi
cp README.md LICENSE "$STAGE/"
if [[ -f 使用指南.md ]]; then
  cp 使用指南.md "$STAGE/"
fi

chmod +x "$STAGE/${BIN_NAME}" || true

OUT="dist/${PKG}.${ARCHIVE}"
rm -f "$OUT"

if [[ "$ARCHIVE" == "zip" ]]; then
  if command -v zip >/dev/null 2>&1; then
    (cd dist && zip -r "${PKG}.zip" "$PKG")
  else
    "$PYTHON_BIN" - <<PY
import pathlib, zipfile
root = pathlib.Path("dist") / "${PKG}"
out = pathlib.Path("${OUT}")
with zipfile.ZipFile(out, "w", compression=zipfile.ZIP_DEFLATED) as zf:
    for path in root.rglob("*"):
        zf.write(path, path.relative_to(root.parent))
print(out)
PY
  fi
else
  tar -C dist -czf "$OUT" "$PKG"
fi

echo "$OUT"
