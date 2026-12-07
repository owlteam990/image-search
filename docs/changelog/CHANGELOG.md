## 2026-12-07

### 模块：image-search（以图搜图）

**变动类型：** 新增 / 修复

**变动描述：**
- 背景：需要用 GitHub 流水线产出 macOS、Windows、Linux 可执行包，方便不装 Rust 的机器直接运行。
- 新增 `.github/workflows/release.yml`：在 `macos-15`、`macos-15-intel`、`windows-2022`、`ubuntu-24.04` 上编译 release 包，上传 artifact；打 `v*` 标签时发布到 GitHub Release。
- 新增 `scripts/package.sh`，把可执行文件、README、LICENSE 和 `使用指南.md` 打进 `tar.gz` / `zip`。
- Linux 包改在 Ubuntu 24.04 构建，避免 ONNX Runtime 预编译库依赖更新的 glibc / libstdc++ 符号。
- Intel Mac 包改为运行时加载随包分发的 ONNX Runtime 1.23.2 动态库，因为当前绑定不再提供该平台的 1.31 预编译库，且 GitHub 上的 ONNX Runtime 源码仓库当前无法拉取。
- 模型与缩略图缓存改为跨平台主目录，Windows 在没有 `HOME` 时回退到 `USERPROFILE`。
- 界面中文字体和「打开文件」补上 Windows / Linux 路径与系统命令。

**影响范围：**
- 流水线：GitHub Actions `Release packages`
- 产物：`image-search-3.0.0-macos-aarch64.tar.gz`、`image-search-3.0.0-macos-x86_64.tar.gz`、`image-search-3.0.0-windows-x86_64.zip`、`image-search-3.0.0-linux-x86_64.tar.gz`
- 代码：`src/paths.rs`、`src/model.rs`、`src/thumbs.rs`、`src/gui.rs`
- 文档：`README.md`

**变动人：** Auto
**审核人：**

## 2026-12-07

### 模块：image-search（以图搜图）

**变动类型：** 优化

**变动描述：**
- 背景：准备开源 Rust 版，需要把构建方式、功能优化和 Java 对照数据写进仓库说明。
- 重写 `README.md`，补充功能优化、Java 性能/召回对比、构建运行说明和限制。
- 新增 MIT `LICENSE`。
- `.gitignore` 排除构建产物、本地数据库、旧版 jar 和编辑器目录。
- 原仓库中的 Java 说明移到 `docs/java/`，避免开源 Rust 版后丢失旧文档。

**影响范围：**
- 文档：`README.md`、`LICENSE`、`.gitignore`

**变动人：** Auto
**审核人：**

## 2026-12-07

### 模块：image-search（以图搜图）

**变动类型：** 新增 / 优化

**变动描述：**
- 背景：旧版 Java 工具在缩小、裁边、提亮、弱机器建索引上不稳定或偏慢。本轮用 Rust 重写引擎，并按实测结论改检索算法。
- 新增 Rust 工程：并行建索引、SQLite 长连接批量写入、按文件大小和修改时间跳过未改图片、启动时把向量载入内存。
- 读图按 EXIF Orientation 转正。
- 颜色特征改为色相-饱和度直方图，降低亮度变化影响。
- 感知哈希改为先按原比例缩进画布再计算。
- 融合打分改为 CLIP 优先：CLIP ≥ 93 时总分跟随 CLIP，颜色和哈希只做微调。
- 查询图最短边小于 256 时补一次放大后的 CLIP。
- 搜索结果按感知哈希折叠近重复图。
- 界面缓存结果缩略图，避免搜索后再解码整图。
- 保留旧版 `image-search-gui.jar`，新程序为 `target/release/image-search`。

**影响范围：**
- 接口：图形界面、`index` / `search` / `eval` 命令行
- 表：新建 `image_index_v3`，默认库文件 `image_index_rust.db`
- 模型：继续使用 `~/.cache/image_search_tool/clip-vit-b32-vision.onnx`

**变动人：** Auto
**审核人：**

## 实测摘要（本机 Apple M4，24 张网上实拍图，61 次查询）

- 首次建索引 378 ms；再次建索引跳过 24 张，0 ms
- 单次搜索约 16–39 ms
- 61 次查询全部进入 Top-20，总分全部 ≥ 90
- 8 次未排到第 1，全部是猫图与其 EXIF 转正副本互相抢位；界面折叠近重复后只保留一条
