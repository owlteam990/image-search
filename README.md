# 以图搜图

本地以图搜图工具。把图片目录建成 SQLite 索引，再用一张查询图找出最相似的结果。

当前实现是 Rust 版。检索仍使用 CLIP ViT-B/32 图像向量，同时保留颜色和感知哈希作为辅助信号。相对此前的 Java 版，这一版重点改了建索引速度、重复建索引、EXIF 方向、缩小/裁边/提亮后的召回，以及结果展示。

## 功能

- 图形界面：初始化引擎、选择目录建索引、选择查询图、查看 Top-20
- 命令行：`index` / `search` / `eval`
- 支持 `jpg` `jpeg` `png` `bmp` `gif` `tiff` `tif` `webp`
- 特征写入本地 SQLite，默认库文件 `image_index_rust.db`
- 界面按总分着色：绿色 ≥ 90，蓝色 ≥ 75，橙色 ≥ 60

## 功能优化

相对 Java 版，Rust 版做了这些改动。

### 建索引与搜索

| 项目 | Java 版 | Rust 版 |
| --- | --- | --- |
| 建索引 | 单线程逐张处理 | 线程池并行提特征，默认最多 4 路 CLIP 会话 |
| SQLite | 每张图打开、写入、关闭一次连接 | 长连接，批量事务写入 |
| 重复建索引 | 旧图也会重新提特征 | 按路径、文件大小、修改时间跳过未改文件 |
| 搜索 | 每次从 SQLite 全表读向量再打分 | 启动时把向量载入内存 |
| 结果预览 | 每条结果重新解码整图 | 缩略图写入 `~/.cache/image_search_tool/thumbs` |

### 读图与特征

| 项目 | Java 版 | Rust 版 |
| --- | --- | --- |
| 图片解码 | `ImageIO.read`，忽略 EXIF 方向 | 按 EXIF Orientation 转正后再提特征 |
| CLIP | ViT-B/32，最短边 224，中心裁剪 | 同一模型、同一预处理约定 |
| 颜色 | HSV 8×8×8 直方图，亮度变化会明显掉分 | 改为色相-饱和度 8×8 直方图 |
| 哈希 | 整图拉成正方形后算 pHash / dHash | 先按原比例缩进画布，再算哈希 |
| 小图查询 | 只跑一次 CLIP | 最短边小于 256 时，再补一次放大后的 CLIP |

### 打分与结果

Java 版固定权重：

```text
总分 = 70% CLIP + 20% 颜色 + 10% 哈希
CLIP 分 = clamp((余弦相似度 + 1) / 2) × 100
```

Rust 版改成 CLIP 优先：

```text
CLIP ≥ 93：总分 = 90% CLIP + 7% 颜色 + 3% 哈希
CLIP < 93：总分 = 75% CLIP + 15% 颜色 + 10% 哈希
```

这样做的原因是：裁边、加框、提亮之后，CLIP 往往还在 95 以上，真正把总分拖出绿色档的是颜色和哈希。CLIP 已经认定是近图时，辅助特征只做微调。

另外：

- 搜索结果按 pHash / dHash 折叠近重复图，同一张图的副本只保留得分更高的一条
- 命令行 `eval` 默认关闭折叠，方便核对原文件排名

## 与 Java 版的性能和召回对比

测试环境：Apple M4，10 核，CLIP 模型为 `clip-vit-b32-vision.onnx`，CPU 推理。  
图库：24 张 Wikimedia Commons 实拍图。  
查询：61 张由 6 张原图生成的变体，覆盖缩小、JPEG 重压缩、提亮、裁边、加框、96px 缩略图。

下面数字是同一台机器上重新跑出来的。建索引和搜索耗时都不含模型下载。Java 搜索是引擎初始化完成后的 `searchSimilar`；Rust 搜索是进程启动并载入索引之后的检索时间。

### 速度

| 项目 | Java 版 | Rust 版 | 对比 |
| --- | --- | --- | --- |
| 24 张首次建索引 | 1953 ms | 432 ms | 约 4.5 倍 |
| 24 张再次建索引 | 仍会重算全部图片 | 0 ms，24 张全部跳过 | 重复建索引接近只扫目录 |
| 搜索 `cat03` 缩小 50% | 52 ms，第 1 名 97.6 | 34 ms，近重复折叠后返回转正副本 99.2 | 更快，且保住绿色档 |
| 搜索迈阿密缩小后提亮 | 52 ms，第 1 名 86.1 | 18 ms，第 1 名 98.7 | 提亮后不再掉出绿色档 |
| 搜索披萨四边裁 18% | 55 ms，第 1 名 83.6 | 24 ms，第 1 名 92.9 | 裁边后回到绿色档 |
| 搜索披萨 96px 缩略图 | 51 ms，第 1 名 86.3 | 31 ms，第 1 名 93.0 | 小图查询回到绿色档 |
| 搜索猫图四边裁 18% | 56 ms，第 1 名是近重复副本 87.8 | 25 ms，折叠后第 1 名原图 95.8 | 近重复不再互相抢位 |

Java 版在这台机器上的单张特征耗时大约是：CLIP 推理 47 ms，JPEG 解码 13 ms，颜色和哈希各不到 2 ms。CLIP 仍是主耗时。Rust 版的加速主要来自并行提特征、更快解码、跳过未改文件，以及搜索时不再反复读库。换成 Rust 本身不会让同一份 CLIP 模型的单次推理突然快一个数量级。

### 召回

| 项目 | Java 版 | Rust 版 |
| --- | --- | --- |
| 进入 Top-20 | 61 / 61 | 61 / 61 |
| 总分 ≥ 90 | 46 / 61 | 61 / 61 |
| 排到第 1 | 60 / 61 | 评测关闭折叠时 53 / 61 |

Rust 版有 8 次没排到第 1，全部是 `cat03.jpg` 和它的 EXIF 转正副本 `cat03_phone_exif.jpg`。两张图转正后几乎一样，分数经常只差零点几。图形界面会折叠近重复，只保留一条。

原先 Java 版容易掉档的几类查询：

| 查询 | Java 总分 | Rust 总分 |
| --- | --- | --- |
| 迈阿密缩小后提亮 | 86.1 | 98.7 |
| 披萨缩小后提亮 | 85.8 | 96.3 |
| 披萨四边裁 18% | 83.6 | 92.9 |
| 迈阿密四边裁 18% | 85.9 | 96.1 |
| 披萨宽 96px | 86.3 | 93.0 |
| 猫图宽 96px | 88.8 | 94.9 |
| 猫图四边裁 18% | 87.1，第 2 名 | 95.8，第 1 名 |

干净的 50% / 25% 缩小，两版通常都能认出来。Java 版掉档，更多是缩小同时叠加了提亮、裁边、加框，或者查询图本身已经很小。

## 环境要求

- Rust 1.95 或更高
- 首次编译需要能访问 crates.io，以及下载 ONNX Runtime 预编译库
- 首次运行如果本地没有模型，需要能访问 Hugging Face
- 图形界面需要本机窗口环境

模型和缓存默认位置：

```text
~/.cache/image_search_tool/clip-vit-b32-vision.onnx
~/.cache/image_search_tool/thumbs/
```

模型来源与旧版相同：

```text
https://huggingface.co/Qdrant/clip-ViT-B-32-vision/resolve/main/model.onnx
```

## 预编译包

GitHub Actions 会为 macOS、Windows、Linux 生成可执行包：

- `macos-aarch64`：Apple Silicon
- `macos-x86_64`：Intel Mac。当前 CLIP 绑定不再提供该平台的 ONNX Runtime 预编译库，流水线会在 Intel runner 上从源码编译后再打包
- `windows-x86_64`
- `linux-x86_64`：在 Ubuntu 24.04 上构建，需要较新的 glibc / libstdc++

推送到 `main` 或手动运行 `Release packages` 工作流后，可在 Actions 运行页下载对应 artifact。打 `v*` 标签时，同一批包会挂到 GitHub Release。

解压后直接运行包内的 `image-search`。Windows 文件名是 `image-search.exe`。首次运行仍会下载 CLIP 模型到 `~/.cache/image_search_tool/`。

Linux 图形界面需要系统自带 GTK3、X11 和中文字体，例如 Ubuntu：

```bash
sudo apt-get install -y libgtk-3-0 libxkbcommon0 libxcb1 fonts-noto-cjk
```

macOS 未签名包首次打开如果被系统拦截，可执行：

```bash
xattr -dr com.apple.quarantine image-search
```

## 构建

```bash
cargo build --release
```

如果本机 HTTPS 代理会导致 ONNX Runtime 下载失败，可以先关掉代理再编译：

```bash
env -u http_proxy -u https_proxy -u HTTP_PROXY -u HTTPS_PROXY cargo build --release
```

编译产物：

```text
target/release/image-search
```

## 运行

打开图形界面：

```bash
./target/release/image-search
```

命令行：

```bash
./target/release/image-search index /path/to/images --db image_index_rust.db
./target/release/image-search search /path/to/query.jpg --db image_index_rust.db --top 20
./target/release/image-search eval --gallery /path/to/gallery --queries /path/to/queries --db /tmp/eval.db
```

查看帮助：

```bash
./target/release/image-search help
```

图形界面使用顺序：

1. 确认数据库路径，点击「初始化引擎」
2. 点击「建立索引」，选择图片目录
3. 点击「搜索图片」，选择查询图

## 项目结构

```text
src/clip.rs        CLIP 预处理、会话池、推理
src/color.rs       色相-饱和度直方图
src/hash.rs        保比例感知哈希
src/image_io.rs    解码、EXIF 转正、目录扫描
src/score.rs       CLIP 优先融合
src/db.rs          SQLite 读写
src/engine.rs      并行建索引、内存检索、近重复折叠
src/thumbs.rs      结果缩略图缓存
src/gui.rs         桌面界面
src/main.rs        图形界面与命令行入口
```

## 限制

- 当前按全表向量扫描，适合个人或中小图库。图库到几十万张以后，需要再加近似最近邻索引。
- CLIP 仍在 CPU 上跑。弱机器建索引会比上面的 M4 数字更慢，但并行和跳过未改文件同样有效。
- 查询图过小、严重模糊或主体被裁掉太多时，CLIP 本身会下降，辅助特征补不回全部细节。
- 本仓库开源的是 Rust 实现。上面的 Java 数字来自此前的 `image-search-gui.jar` 对照测试。

## 许可证

本项目使用 [MIT License](LICENSE)。

CLIP 模型权重遵循其原始发布方的许可，不随本仓库分发。
