//! 桌面界面：初始化引擎、建索引、以图搜图。

use crate::constants::SCORE_GREEN;
use crate::engine::{SearchEngine, SearchHit};
use crate::image_io::load_rgb;
use crate::thumbs;
use eframe::egui::{self, Color32, ColorImage, TextureHandle, TextureOptions};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::thread;

enum WorkerMsg {
    Log(String),
    EngineReady(Result<Arc<SearchEngine>, String>),
    IndexDone(Result<crate::engine::IndexStats, String>),
    SearchDone(Result<Vec<SearchHit>, String>),
    Cleared(Result<(), String>),
}

/// 主窗口状态。
pub struct SearchApp {
    db_path: String,
    status: String,
    stats: String,
    engine: Option<Arc<SearchEngine>>,
    query_path: Option<PathBuf>,
    query_tex: Option<TextureHandle>,
    results: Vec<ResultRow>,
    busy: bool,
    rx: Receiver<WorkerMsg>,
    tx: Sender<WorkerMsg>,
}

struct ResultRow {
    hit: SearchHit,
    tex: Option<TextureHandle>,
}

impl SearchApp {
    /// 创建界面状态。
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        setup_fonts(&cc.egui_ctx);
        let (tx, rx) = mpsc::channel();
        Self {
            db_path: "image_index_rust.db".to_string(),
            status: "未初始化 · 先点「初始化引擎」".to_string(),
            stats: "当前索引: 0 张".to_string(),
            engine: None,
            query_path: None,
            query_tex: None,
            results: Vec::new(),
            busy: false,
            rx,
            tx,
        }
    }

    /// 消化后台线程消息。
    fn poll_worker(&mut self, ctx: &egui::Context) {
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                WorkerMsg::Log(text) => {
                    self.status = text;
                }
                WorkerMsg::EngineReady(result) => {
                    self.busy = false;
                    match result {
                        Ok(engine) => {
                            self.stats = format!("当前索引: {} 张", engine.count());
                            self.engine = Some(engine);
                            self.status = "引擎就绪".to_string();
                        }
                        Err(err) => {
                            self.status = format!("初始化失败: {err}");
                        }
                    }
                }
                WorkerMsg::IndexDone(result) => {
                    self.busy = false;
                    match result {
                        Ok(stats) => {
                            if let Some(engine) = &self.engine {
                                self.stats = format!("当前索引: {} 张", engine.count());
                            }
                            self.status = format!(
                                "索引完成，新写入 {}，跳过 {}，失败 {}，{} ms",
                                stats.indexed, stats.skipped, stats.failed, stats.elapsed_ms
                            );
                        }
                        Err(err) => self.status = format!("索引失败: {err}"),
                    }
                }
                WorkerMsg::SearchDone(result) => {
                    self.busy = false;
                    match result {
                        Ok(hits) => {
                            self.results = hits
                                .into_iter()
                                .map(|hit| ResultRow { hit, tex: None })
                                .collect();
                            self.status = format!("搜索完成，返回 {} 条", self.results.len());
                        }
                        Err(err) => self.status = format!("搜索失败: {err}"),
                    }
                }
                WorkerMsg::Cleared(result) => {
                    self.busy = false;
                    match result {
                        Ok(()) => {
                            self.results.clear();
                            self.stats = "当前索引: 0 张".to_string();
                            self.status = "索引已清空".to_string();
                        }
                        Err(err) => self.status = format!("清空失败: {err}"),
                    }
                }
            }
            ctx.request_repaint();
        }
        if self.busy {
            ctx.request_repaint();
        }
    }
}

impl eframe::App for SearchApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.poll_worker(&ctx);

        egui::Panel::top("top").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label("数据库文件:");
                ui.add(egui::TextEdit::singleline(&mut self.db_path).desired_width(220.0));
                if ui
                    .add_enabled(!self.busy, egui::Button::new("① 初始化引擎"))
                    .clicked()
                {
                    self.start_init();
                }
                if ui
                    .add_enabled(!self.busy && self.engine.is_some(), egui::Button::new("② 建立索引..."))
                    .clicked()
                {
                    self.start_index();
                }
                if ui
                    .add_enabled(!self.busy && self.engine.is_some(), egui::Button::new("③ 搜索图片..."))
                    .clicked()
                {
                    self.start_search(&ctx);
                }
                if ui
                    .add_enabled(!self.busy && self.engine.is_some(), egui::Button::new("清空索引"))
                    .clicked()
                {
                    self.start_clear();
                }
            });
        });

        egui::Panel::bottom("bottom").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(&self.status);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(&self.stats);
                });
            });
        });

        egui::Panel::left("query")
            .resizable(false)
            .exact_size(300.0)
            .show(ui, |ui| {
                ui.heading("查询图");
                ui.add_space(8.0);
                if let Some(tex) = &self.query_tex {
                    ui.image(tex);
                } else {
                    ui.label("未选择查询图");
                }
                if let Some(path) = &self.query_path {
                    ui.add_space(8.0);
                    ui.label(path.display().to_string());
                }
            });

        egui::CentralPanel::default().show(ui, |ui| {
            ui.heading("搜索结果");
            ui.label("绿色 ≥ 90，蓝色 ≥ 75，橙色 ≥ 60。近重复图会折叠成一条。");
            ui.separator();
            egui::ScrollArea::vertical().show(ui, |ui| {
                if self.results.is_empty() {
                    ui.label("暂无结果");
                    return;
                }
                for row in &mut self.results {
                    if row.tex.is_none() {
                        if let Ok(img) = thumbs::load_or_create(
                            std::path::Path::new(&row.hit.file_path),
                            140,
                            90,
                        ) {
                            row.tex = Some(ctx.load_texture(
                                format!("thumb-{}", row.hit.file_path),
                                rgb_to_color_image(&img),
                                TextureOptions::LINEAR,
                            ));
                        }
                    }
                    ui.horizontal(|ui| {
                        if let Some(tex) = &row.tex {
                            ui.image(tex);
                        } else {
                            ui.label("(无法预览)");
                        }
                        ui.vertical(|ui| {
                            ui.label(egui::RichText::new(&row.hit.file_name).strong());
                            ui.colored_label(
                                score_color(row.hit.total),
                                format!(
                                    "总分 {:.1}   ·   CLIP {:.1}    颜色 {:.1}    哈希 {:.1}",
                                    row.hit.total, row.hit.clip, row.hit.color, row.hit.hash
                                ),
                            );
                            ui.label(&row.hit.file_path);
                            if ui.small_button("打开文件").clicked() {
                                let _ = open_path(&row.hit.file_path);
                            }
                        });
                    });
                    ui.separator();
                }
            });
        });
    }
}

impl SearchApp {
    /// 后台加载模型和数据库。
    fn start_init(&mut self) {
        self.busy = true;
        self.status = "正在加载 CLIP 模型...".to_string();
        let db = self.db_path.clone();
        let tx = self.tx.clone();
        thread::spawn(move || {
            let log_tx = tx.clone();
            let result = SearchEngine::open(&db, move |line| {
                let _ = log_tx.send(WorkerMsg::Log(line.to_string()));
            })
            .map(Arc::new)
            .map_err(|e| e.to_string());
            let _ = tx.send(WorkerMsg::EngineReady(result));
        });
    }

    /// 选择目录并建索引。
    fn start_index(&mut self) {
        let Some(engine) = self.engine.clone() else {
            self.status = "请先点 ① 初始化引擎".to_string();
            return;
        };
        let Some(dir) = rfd::FileDialog::new()
            .set_title("选择图片目录")
            .pick_folder()
        else {
            return;
        };
        self.busy = true;
        self.status = "扫描中...".to_string();
        let tx = self.tx.clone();
        thread::spawn(move || {
            let log_tx = tx.clone();
            let result = engine
                .build_index(&dir, move |line| {
                    let _ = log_tx.send(WorkerMsg::Log(line));
                })
                .map_err(|e| e.to_string());
            let _ = tx.send(WorkerMsg::IndexDone(result));
        });
    }

    /// 选择查询图并搜索。
    fn start_search(&mut self, ctx: &egui::Context) {
        let Some(engine) = self.engine.clone() else {
            self.status = "请先点 ① 初始化引擎".to_string();
            return;
        };
        if engine.count() == 0 {
            self.status = "索引为空，请先建索引".to_string();
            return;
        }
        let Some(path) = rfd::FileDialog::new()
            .set_title("选择查询图片")
            .add_filter("图片", &["jpg", "jpeg", "png", "bmp", "gif", "webp", "tif", "tiff"])
            .pick_file()
        else {
            return;
        };
        if let Ok(img) = load_rgb(&path) {
            let preview = crate::image_io::thumbnail(&img, 280, 280);
            self.query_tex = Some(ctx.load_texture(
                "query-preview",
                rgb_to_color_image(&preview),
                TextureOptions::LINEAR,
            ));
        }
        self.query_path = Some(path.clone());
        self.busy = true;
        self.status = "搜索中...".to_string();
        let tx = self.tx.clone();
        thread::spawn(move || {
            let result = engine.search(&path, 20).map_err(|e| e.to_string());
            let _ = tx.send(WorkerMsg::SearchDone(result));
        });
    }

    /// 清空当前库。
    fn start_clear(&mut self) {
        let Some(engine) = self.engine.clone() else {
            return;
        };
        self.busy = true;
        let tx = self.tx.clone();
        thread::spawn(move || {
            let result = engine.clear().map_err(|e| e.to_string());
            let _ = tx.send(WorkerMsg::Cleared(result));
        });
    }
}

/// 启动原生窗口。
pub fn run() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1150.0, 760.0])
            .with_title("以图搜图 v3 · Rust (CLIP + 颜色 + 哈希)"),
        ..Default::default()
    };
    eframe::run_native(
        "以图搜图 v3 · Rust",
        options,
        Box::new(|cc| Ok(Box::new(SearchApp::new(cc)))),
    )
}

/// 加载系统中文字体，避免界面出现方框。
fn setup_fonts(ctx: &egui::Context) {
    let mut candidates = vec![
        "/System/Library/Fonts/PingFang.ttc".to_string(),
        "/System/Library/Fonts/Hiragino Sans GB.ttc".to_string(),
        "/System/Library/Fonts/STHeiti Light.ttc".to_string(),
        "/Library/Fonts/Arial Unicode.ttf".to_string(),
        "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc".to_string(),
        "/usr/share/fonts/truetype/noto/NotoSansCJK-Regular.ttc".to_string(),
        "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc".to_string(),
        "/usr/share/fonts/truetype/wqy/wqy-microhei.ttc".to_string(),
        "/usr/share/fonts/truetype/droid/DroidSansFallbackFull.ttf".to_string(),
    ];
    if let Ok(windir) = std::env::var("WINDIR") {
        let fonts_dir = std::path::PathBuf::from(windir).join("Fonts");
        candidates.extend([
            fonts_dir.join("msyh.ttc").to_string_lossy().into_owned(),
            fonts_dir.join("msyh.ttf").to_string_lossy().into_owned(),
            fonts_dir.join("simhei.ttf").to_string_lossy().into_owned(),
            fonts_dir.join("simsun.ttc").to_string_lossy().into_owned(),
        ]);
    }
    let mut fonts = egui::FontDefinitions::default();
    for path in candidates {
        if let Ok(bytes) = std::fs::read(&path) {
            fonts
                .font_data
                .insert("cjk".to_owned(), egui::FontData::from_owned(bytes).into());
            if let Some(family) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
                family.insert(0, "cjk".to_owned());
            }
            if let Some(family) = fonts.families.get_mut(&egui::FontFamily::Monospace) {
                family.insert(0, "cjk".to_owned());
            }
            ctx.set_fonts(fonts);
            return;
        }
    }
}

/// RGB 图转 egui 纹理。
fn rgb_to_color_image(img: &image::RgbImage) -> ColorImage {
    let size = [img.width() as usize, img.height() as usize];
    let pixels = img
        .pixels()
        .map(|p| Color32::from_rgb(p[0], p[1], p[2]))
        .collect();
    ColorImage::new(size, pixels)
}

/// 按总分返回界面颜色。
fn score_color(score: f32) -> Color32 {
    if score >= SCORE_GREEN {
        Color32::from_rgb(27, 138, 58)
    } else if score >= 75.0 {
        Color32::from_rgb(11, 102, 184)
    } else if score >= 60.0 {
        Color32::from_rgb(184, 107, 0)
    } else {
        Color32::DARK_GRAY
    }
}

/// 用系统默认程序打开文件。
fn open_path(path: &str) -> std::io::Result<()> {
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open").arg(path).status()?;
    }
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("cmd")
            .args(["/C", "start", "", path])
            .status()?;
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        std::process::Command::new("xdg-open").arg(path).status()?;
    }
    Ok(())
}
