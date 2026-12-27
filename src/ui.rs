use crate::apps::{list_apps, AppEntry};
use crate::audio::{CaptureSource, RecordingSession};
use crate::config::{generate_output_path, AppConfig, OutputFormat};
use eframe::egui::{
    self, Color32, CornerRadius, FontId, Margin, Rect, RichText, Sense, Stroke, Vec2,
};
use std::path::Path;
use std::process::Command;

const BG_DARK: Color32 = Color32::from_rgb(0x12, 0x14, 0x1A);
const CARD_BG: Color32 = Color32::from_rgb(0x1B, 0x1F, 0x2A);
const CARD_BORDER: Color32 = Color32::from_rgb(0x2B, 0x31, 0x42);
const TEXT_PRIMARY: Color32 = Color32::from_rgb(0xF1, 0xF5, 0xF9);
const TEXT_MUTED: Color32 = Color32::from_rgb(0x94, 0xA3, 0xB8);
const ACCENT_RED: Color32 = Color32::from_rgb(0xE5, 0x39, 0x35);
const ACCENT_RED_DARK: Color32 = Color32::from_rgb(0x99, 0x1B, 0x1B);
const ACCENT_GREEN: Color32 = Color32::from_rgb(0x22, 0xC5, 0x5E);
const ACCENT_AMBER: Color32 = Color32::from_rgb(0xF5, 0x9E, 0x0B);
const ACCENT_BLUE: Color32 = Color32::from_rgb(0x3B, 0x82, 0xF6);

#[derive(Debug, Clone, PartialEq, Eq)]
enum SelectedSource {
    SystemAudio,
    App { pid: u32, exe_name: String, display: String },
}

pub struct RecorderApp {
    config: AppConfig,
    apps: Vec<AppEntry>,
    filter: String,
    selected: SelectedSource,
    session: Option<RecordingSession>,
    display_peak_l: f32,
    display_peak_r: f32,
    last_saved: Option<String>,
    last_saved_path: Option<std::path::PathBuf>,
    error_message: Option<String>,
}

impl RecorderApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        setup_vietnamese_font(&cc.egui_ctx);
        apply_dark_theme(&cc.egui_ctx);

        let config = AppConfig::load();
        let apps = list_apps();

        Self {
            config,
            apps,
            filter: String::new(),
            selected: SelectedSource::SystemAudio,
            session: None,
            display_peak_l: 0.0,
            display_peak_r: 0.0,
            last_saved: None,
            last_saved_path: None,
            error_message: None,
        }
    }

    fn refresh_apps(&mut self) {
        self.apps = list_apps();
        if let SelectedSource::App { pid, exe_name, .. } = &self.selected {
            // Keep selection aligned if PID changed for the same exe name
            if let Some(found) = self
                .apps
                .iter()
                .find(|a| a.pid == *pid)
                .or_else(|| {
                    self.apps
                        .iter()
                        .find(|a| a.exe_name.eq_ignore_ascii_case(exe_name))
                })
            {
                self.selected = SelectedSource::App {
                    pid: found.pid,
                    exe_name: found.exe_name.clone(),
                    display: found.display_name(),
                };
            }
        }
    }

    fn start_recording(&mut self) {
        self.error_message = None;
        self.last_saved = None;
        self.last_saved_path = None;

        let (source, label) = match &self.selected {
            SelectedSource::SystemAudio => {
                (CaptureSource::SystemAudio, "ToanBoHeThong".to_string())
            }
            SelectedSource::App { pid, exe_name, .. } => {
                (CaptureSource::Process { pid: *pid }, exe_name.clone())
            }
        };

        let output_path =
            generate_output_path(&self.config.output_dir, &label, self.config.format);

        match RecordingSession::start(
            source,
            self.config.include_mic,
            self.config.format,
            output_path,
        ) {
            Ok(session) => {
                self.session = Some(session);
                self.config.save();
            }
            Err(err) => {
                self.error_message = Some(err);
            }
        }
    }

    fn stop_recording(&mut self) {
        if let Some(session) = self.session.take() {
            match session.stop() {
                Ok(path) => {
                    self.last_saved = path
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string());
                    self.last_saved_path = Some(path);
                    self.error_message = None;
                }
                Err(err) => {
                    self.error_message = Some(err);
                }
            }
            self.display_peak_l = 0.0;
            self.display_peak_r = 0.0;
        }
    }

    fn open_folder(path: &Path) {
        let _ = std::fs::create_dir_all(path);
        let _ = Command::new("explorer.exe").arg(path).spawn();
    }

    fn open_file(path: &Path) {
        let _ = Command::new("explorer.exe")
            .arg(format!("/select,{}", path.display()))
            .spawn();
    }
}

impl eframe::App for RecorderApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Check if background capture encountered an error
        let mut bg_error = None;
        if let Some(session) = &self.session {
            if let Some(err) = session.metrics.take_error() {
                bg_error = Some(err);
            }
        }
        if let Some(err) = bg_error {
            self.session = None;
            self.error_message = Some(err);
            self.display_peak_l = 0.0;
            self.display_peak_r = 0.0;
        }

        let is_recording = self.session.is_some();
        let is_paused = self
            .session
            .as_ref()
            .map(|s| s.is_paused())
            .unwrap_or(false);

        // Smooth VU meter levels
        let (target_l, target_r, elapsed_secs, bytes_written) =
            if let Some(session) = &self.session {
                let (pl, pr) = session.metrics.peaks();
                (
                    pl,
                    pr,
                    session.metrics.duration_seconds(),
                    session.metrics.bytes_written(),
                )
            } else {
                (0.0, 0.0, 0.0, 0)
            };

        if target_l > self.display_peak_l {
            self.display_peak_l = target_l;
        } else {
            self.display_peak_l *= 0.86;
        }
        if target_r > self.display_peak_r {
            self.display_peak_r = target_r;
        } else {
            self.display_peak_r *= 0.86;
        }

        if is_recording {
            ctx.request_repaint_after(std::time::Duration::from_millis(33));
        }

        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(BG_DARK).inner_margin(Margin::same(16)))
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing = Vec2::new(8.0, 10.0);

                // Header
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Thu Âm Ứng Dụng")
                            .font(FontId::proportional(20.0))
                            .strong()
                            .color(TEXT_PRIMARY),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let (pill_text, pill_bg, pill_fg) = if is_recording && is_paused {
                            ("⏸ Tạm dừng", Color32::from_rgb(0x45, 0x30, 0x0B), ACCENT_AMBER)
                        } else if is_recording {
                            ("● Đang thu", Color32::from_rgb(0x45, 0x12, 0x12), ACCENT_RED)
                        } else {
                            ("Sẵn sàng", Color32::from_rgb(0x13, 0x2F, 0x1F), ACCENT_GREEN)
                        };

                        egui::Frame::new()
                            .fill(pill_bg)
                            .corner_radius(CornerRadius::same(12))
                            .inner_margin(Margin::symmetric(10, 4))
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new(pill_text)
                                        .size(12.0)
                                        .strong()
                                        .color(pill_fg),
                                );
                            });
                    });
                });

                // Card 1: Audio Source
                card_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("Nguồn âm thanh")
                                .strong()
                                .size(13.5)
                                .color(TEXT_PRIMARY),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add_enabled(
                                    !is_recording,
                                    egui::Button::new("↻ Làm mới").small(),
                                )
                                .clicked()
                            {
                                self.refresh_apps();
                            }
                        });
                    });

                    ui.add_enabled_ui(!is_recording, |ui| {
                        let selected_text = match &self.selected {
                            SelectedSource::SystemAudio => {
                                "🖥 Toàn bộ âm thanh hệ thống".to_string()
                            }
                            SelectedSource::App { display, .. } => display.clone(),
                        };

                        ui.add(
                            egui::TextEdit::singleline(&mut self.filter)
                                .hint_text("Tìm nhanh tên ứng dụng...")
                                .desired_width(f32::INFINITY),
                        );

                        let filter_lower = self.filter.trim().to_lowercase();

                        egui::ComboBox::from_id_salt("source_combo")
                            .selected_text(selected_text)
                            .width(ui.available_width())
                            .height(220.0)
                            .show_ui(ui, |ui| {
                                let is_sys = matches!(self.selected, SelectedSource::SystemAudio);
                                if ui
                                    .selectable_label(is_sys, "🖥 Toàn bộ âm thanh hệ thống")
                                    .clicked()
                                {
                                    self.selected = SelectedSource::SystemAudio;
                                }

                                ui.separator();

                                for app in &self.apps {
                                    let display = app.display_name();
                                    if !filter_lower.is_empty()
                                        && !display.to_lowercase().contains(&filter_lower)
                                        && !app.exe_name.to_lowercase().contains(&filter_lower)
                                    {
                                        continue;
                                    }

                                    let is_selected = matches!(
                                        &self.selected,
                                        SelectedSource::App { pid, .. } if *pid == app.pid
                                    );

                                    let label = if app.is_playing_audio {
                                        RichText::new(format!("● {}  [Đang phát]", display))
                                            .color(ACCENT_GREEN)
                                    } else {
                                        RichText::new(format!("   {}", display))
                                            .color(TEXT_PRIMARY)
                                    };

                                    if ui.selectable_label(is_selected, label).clicked() {
                                        self.selected = SelectedSource::App {
                                            pid: app.pid,
                                            exe_name: app.exe_name.clone(),
                                            display,
                                        };
                                    }
                                }
                            });

                        let mut mic = self.config.include_mic;
                        if ui
                            .checkbox(&mut mic, "Trộn thêm âm thanh Micro mặc định")
                            .changed()
                        {
                            self.config.include_mic = mic;
                            self.config.save();
                        }
                    });
                });

                // Card 2: Format & Output directory
                card_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(
                        RichText::new("Định dạng & Thư mục lưu")
                            .strong()
                            .size(13.5)
                            .color(TEXT_PRIMARY),
                    );

                    ui.add_enabled_ui(!is_recording, |ui| {
                        ui.horizontal(|ui| {
                            let mut fmt = self.config.format;
                            ui.radio_value(&mut fmt, OutputFormat::Mp3, OutputFormat::Mp3.label());
                            ui.add_space(10.0);
                            ui.radio_value(&mut fmt, OutputFormat::Wav, OutputFormat::Wav.label());
                            if fmt != self.config.format {
                                self.config.format = fmt;
                                self.config.save();
                            }
                        });
                    });

                    ui.horizontal(|ui| {
                        let path_str = self.config.output_dir.to_string_lossy().to_string();
                        ui.add(
                            egui::Label::new(
                                RichText::new(&path_str).size(11.5).color(TEXT_MUTED),
                            )
                            .truncate(),
                        );
                    });

                    ui.horizontal(|ui| {
                        if ui
                            .add_enabled(!is_recording, egui::Button::new("Chọn thư mục..."))
                            .clicked()
                        {
                            if let Some(folder) = rfd::FileDialog::new()
                                .set_directory(&self.config.output_dir)
                                .pick_folder()
                            {
                                self.config.output_dir = folder;
                                self.config.save();
                            }
                        }
                        if ui.button("Mở thư mục").clicked() {
                            Self::open_folder(&self.config.output_dir);
                        }
                    });
                });

                // Card 3: Live Monitor (VU Meter, Timer, Size)
                card_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());

                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format_duration(elapsed_secs))
                                .font(FontId::monospace(28.0))
                                .strong()
                                .color(if is_recording && !is_paused {
                                    TEXT_PRIMARY
                                } else {
                                    TEXT_MUTED
                                }),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.vertical(|ui| {
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Min),
                                    |ui| {
                                        ui.label(
                                            RichText::new(format_bytes(bytes_written))
                                                .font(FontId::monospace(14.0))
                                                .color(TEXT_PRIMARY),
                                        );
                                    },
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Min),
                                    |ui| {
                                        ui.label(
                                            RichText::new("Dung lượng file")
                                                .size(11.0)
                                                .color(TEXT_MUTED),
                                        );
                                    },
                                );
                            });
                        });
                    });

                    ui.add_space(4.0);
                    draw_vu_meter(ui, "L", self.display_peak_l);
                    draw_vu_meter(ui, "R", self.display_peak_r);
                });

                // Control buttons
                ui.add_space(2.0);
                if !is_recording {
                    let btn = egui::Button::new(
                        RichText::new("●  Bắt đầu thu")
                            .size(15.5)
                            .strong()
                            .color(Color32::WHITE),
                    )
                    .fill(ACCENT_RED)
                    .corner_radius(CornerRadius::same(10))
                    .min_size(Vec2::new(ui.available_width(), 44.0));
                    if ui.add(btn).clicked() {
                        self.start_recording();
                    }
                } else {
                    let half = (ui.available_width() - 8.0) / 2.0;
                    ui.horizontal(|ui| {
                        let pause_text = if is_paused {
                            "▶  Tiếp tục"
                        } else {
                            "⏸  Tạm dừng"
                        };
                        let pause_color = if is_paused {
                            ACCENT_BLUE
                        } else {
                            Color32::from_rgb(0x33, 0x41, 0x55)
                        };
                        let pause_btn = egui::Button::new(
                            RichText::new(pause_text)
                                .size(14.0)
                                .strong()
                                .color(Color32::WHITE),
                        )
                        .fill(pause_color)
                        .corner_radius(CornerRadius::same(10))
                        .min_size(Vec2::new(half, 44.0));
                        if ui.add(pause_btn).clicked() {
                            if let Some(session) = &self.session {
                                session.set_paused(!is_paused);
                            }
                        }

                        let stop_btn = egui::Button::new(
                            RichText::new("■  Dừng & Lưu")
                                .size(14.0)
                                .strong()
                                .color(Color32::WHITE),
                        )
                        .fill(ACCENT_RED_DARK)
                        .stroke(Stroke::new(1.0_f32, ACCENT_RED))
                        .corner_radius(CornerRadius::same(10))
                        .min_size(Vec2::new(half, 44.0));
                        if ui.add(stop_btn).clicked() {
                            self.stop_recording();
                        }
                    });
                }

                // Error banner or last saved info
                if let Some(err) = &self.error_message {
                    egui::Frame::new()
                        .fill(Color32::from_rgb(0x3B, 0x12, 0x12))
                        .stroke(Stroke::new(1.0_f32, ACCENT_RED))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::same(10))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(
                                RichText::new(format!("Lỗi: {}", err))
                                    .size(12.0)
                                    .color(Color32::from_rgb(0xFC, 0xA5, 0xA5)),
                            );
                        });
                } else if let Some(name) = &self.last_saved {
                    egui::Frame::new()
                        .fill(Color32::from_rgb(0x11, 0x28, 0x1B))
                        .stroke(Stroke::new(1.0_f32, Color32::from_rgb(0x1F, 0x51, 0x35)))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::same(10))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                ui.vertical(|ui| {
                                    ui.label(
                                        RichText::new("Đã lưu thành công:")
                                            .size(11.0)
                                            .color(ACCENT_GREEN),
                                    );
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(name)
                                                .size(12.0)
                                                .color(TEXT_PRIMARY),
                                        )
                                        .truncate(),
                                    );
                                });
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if let Some(p) = &self.last_saved_path {
                                            if ui.small_button("Hiện file").clicked() {
                                                Self::open_file(p);
                                            }
                                        }
                                    },
                                );
                            });
                        });
                }
            });
    }
}

fn card_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(CARD_BG)
        .stroke(Stroke::new(1.0_f32, CARD_BORDER))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::same(12))
}

fn draw_vu_meter(ui: &mut egui::Ui, label: &str, level: f32) {
    let clamped = level.clamp(0.0, 1.0);
    // Slightly boost low levels perceptually for smoother visual feedback
    let visual = clamped.sqrt();

    ui.horizontal(|ui| {
        ui.label(
            RichText::new(label)
                .font(FontId::monospace(11.0))
                .color(TEXT_MUTED),
        );
        let desired = Vec2::new(ui.available_width(), 12.0);
        let (rect, _) = ui.allocate_exact_size(desired, Sense::hover());
        let painter = ui.painter();

        painter.rect_filled(
            rect,
            CornerRadius::same(4),
            Color32::from_rgb(0x0E, 0x10, 0x16),
        );

        let segments = 32;
        let gap = 2.0;
        let seg_w = (rect.width() - gap * (segments as f32 - 1.0)) / segments as f32;
        let active = (visual * segments as f32).round() as usize;

        for i in 0..active {
            let x0 = rect.left() + i as f32 * (seg_w + gap);
            let seg_rect = Rect::from_min_max(
                egui::pos2(x0, rect.top() + 1.5),
                egui::pos2(x0 + seg_w, rect.bottom() - 1.5),
            );
            let frac = i as f32 / segments as f32;
            let color = if frac > 0.85 {
                ACCENT_RED
            } else if frac > 0.65 {
                ACCENT_AMBER
            } else {
                ACCENT_GREEN
            };
            painter.rect_filled(seg_rect, CornerRadius::same(2), color);
        }
    });
}

fn format_duration(secs: f64) -> String {
    let total = secs.max(0.0) as u64;
    let h = total / 3600;
    let m = (total % 3600) / 60;
    let s = total % 60;
    format!("{:02}:{:02}:{:02}", h, m, s)
}

fn format_bytes(bytes: u64) -> String {
    if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{:.2} MB", bytes as f64 / (1024.0 * 1024.0))
    }
}

fn apply_dark_theme(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.window_fill = BG_DARK;
    visuals.panel_fill = BG_DARK;
    visuals.widgets.noninteractive.bg_fill = CARD_BG;
    visuals.widgets.inactive.bg_fill = Color32::from_rgb(0x24, 0x29, 0x38);
    visuals.widgets.hovered.bg_fill = Color32::from_rgb(0x2E, 0x35, 0x48);
    visuals.widgets.active.bg_fill = Color32::from_rgb(0x3B, 0x44, 0x5C);
    visuals.selection.bg_fill = Color32::from_rgb(0x25, 0x63, 0xEB);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(6);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(6);
    visuals.widgets.active.corner_radius = CornerRadius::same(6);
    ctx.set_visuals(visuals);
}

fn setup_vietnamese_font(ctx: &egui::Context) {
    let candidates = [
        r"C:\Windows\Fonts\segoeui.ttf",
        r"C:\Windows\Fonts\arial.ttf",
        r"C:\Windows\Fonts\tahoma.ttf",
    ];
    for path in candidates {
        if let Ok(bytes) = std::fs::read(path) {
            let mut fonts = egui::FontDefinitions::default();
            fonts.font_data.insert(
                "win_vn".to_string(),
                egui::FontData::from_owned(bytes).into(),
            );
            fonts
                .families
                .entry(egui::FontFamily::Proportional)
                .or_default()
                .insert(0, "win_vn".to_string());
            ctx.set_fonts(fonts);
            break;
        }
    }
}
