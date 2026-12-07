#!/usr/bin/env bash
# 下载 Intel Mac 可用的 ONNX Runtime 动态库。
# 官方从 1.24 起不再提供 macOS x86_64 二进制，因此固定使用仍带该架构的 1.23.2。
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
OUT_DIR="$ROOT/.ort-src/lib"
WHEEL_URL="https://files.pythonhosted.org/packages/91/9d/a81aafd899b900101988ead7fb14974c8a58695338ab6a0f3d6b0100f30b/onnxruntime-1.23.2-cp312-cp312-macosx_13_0_x86_64.whl"
TMP_DIR="$(mktemp -d)"

cleanup() {
  rm -rf "$TMP_DIR"
}
trap cleanup EXIT

mkdir -p "$OUT_DIR"
if [[ -f "$OUT_DIR/libonnxruntime.dylib" ]]; then
  echo "使用已有 Intel ONNX Runtime 动态库: $OUT_DIR/libonnxruntime.dylib"
  exit 0
fi

curl -L --fail --retry 3 -o "$TMP_DIR/onnxruntime.whl" "$WHEEL_URL"
python3 - <<PY
import pathlib, zipfile
wheel = pathlib.Path("$TMP_DIR/onnxruntime.whl")
out = pathlib.Path("$OUT_DIR/libonnxruntime.dylib")
with zipfile.ZipFile(wheel) as zf:
    data = zf.read("onnxruntime/capi/libonnxruntime.1.23.2.dylib")
out.write_bytes(data)
print(out, out.stat().st_size)
PY
chmod +x "$OUT_DIR/libonnxruntime.dylib"
ls -lh "$OUT_DIR/libonnxruntime.dylib"
