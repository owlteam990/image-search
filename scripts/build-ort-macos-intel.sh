#!/usr/bin/env bash
# 在 Intel Mac 上从源码编译 ONNX Runtime 静态库。
# pyke 不再提供 x86_64-apple-darwin 预编译包，ort-sys 需要 ORT_LIB_PATH 指向这些库。
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
ORT_VERSION="${ORT_VERSION:-1.31.0}"
SRC_DIR="$ROOT/.ort-src/onnxruntime"
LIB_DIR="$ROOT/.ort-src/lib"
JOBS="$(sysctl -n hw.ncpu 2>/dev/null || echo 4)"

mkdir -p "$LIB_DIR"

if ls "$LIB_DIR"/libonnxruntime*.a >/dev/null 2>&1 || ls "$LIB_DIR"/libonnxruntime.a >/dev/null 2>&1; then
  echo "使用已有 ONNX Runtime 静态库: $LIB_DIR"
  ls -lh "$LIB_DIR" | head
  exit 0
fi

if [[ ! -d "$SRC_DIR/.git" ]]; then
  rm -rf "$SRC_DIR"
  git clone --recursive --depth 1 --branch "v${ORT_VERSION}" \
    https://github.com/microsoft/onnxruntime.git "$SRC_DIR"
fi

cd "$SRC_DIR"
./build.sh \
  --config Release \
  --parallel "$JOBS" \
  --skip_tests \
  --compile_no_warning_as_error \
  --cmake_extra_defines CMAKE_OSX_ARCHITECTURES=x86_64 \
  --cmake_extra_defines onnxruntime_BUILD_UNIT_TESTS=OFF

FOUND=0
while IFS= read -r lib; do
  cp "$lib" "$LIB_DIR/"
  FOUND=1
done < <(find "$SRC_DIR/build" -name 'libonnxruntime*.a' -o -name 'libonnx.a' -o -name 'libonnx_proto.a' -o -name 'libprotobuf*.a' -o -name 'libre2.a' -o -name 'libnsync_cpp.a' -o -name 'libcpuinfo.a' -o -name 'libclog.a' -o -name 'libflatbuffers.a' -o -name 'libutf8_range.a' -o -name 'libutf8_validity.a')

if [[ "$FOUND" -ne 1 ]]; then
  echo "没有找到 ONNX Runtime 静态库" >&2
  find "$SRC_DIR/build" -name '*.a' | head -50 >&2
  exit 1
fi

echo "ONNX Runtime 静态库已输出到 $LIB_DIR"
ls -lh "$LIB_DIR"
