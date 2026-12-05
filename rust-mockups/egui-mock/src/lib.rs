// TileSmith interface mock-up in egui: the same screen as the Slint mock-up, for comparing the two toolkits.
// Not part of the app. Wide windows show three columns like today; under 900 px it stacks like the phone layout.
use eframe::egui::{self, Align2, Color32, CornerRadius, FontFamily, FontId, RichText, Sense, Stroke, Vec2};

const BG: Color32 = Color32::from_rgb(0xf1, 0xf3, 0xf5);
const PN: Color32 = Color32::WHITE;
const LN: Color32 = Color32::from_rgb(0xcf, 0xd5, 0xdb);
const TX: Color32 = Color32::from_rgb(0x16, 0x20, 0x2a);
const MU: Color32 = Color32::from_rgb(0x5d, 0x6b, 0x78);
const AC: Color32 = Color32::from_rgb(0x0b, 0x8a, 0xa6);
const AM: Color32 = Color32::from_rgb(0xc4, 0x7a, 0x00);

pub struct Tile {
    pub name: &'static str,
    pub px: u32,
    pub mm: f32,
    pub kg: f32,
    pub w: f32,
}
// example values for the mock-up
pub const TILES: [Tile; 3] = [
    Tile { name: "Unilumin UpadIV 2.6", px: 192, mm: 500.0, kg: 6.3, w: 120.0 },
    Tile { name: "ROE Black Pearl BP2v2", px: 176, mm: 500.0, kg: 9.35, w: 190.0 },
    Tile { name: "Absen PL2.5 Pro", px: 200, mm: 500.0, kg: 7.5, w: 150.0 },
];

pub struct App {
    tile: usize,
    cols: u32,
    rows: u32,
    labels: bool,
    data: bool,
    power: bool,
    zoom: f32,
    pattern: usize,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let mut f = egui::FontDefinitions::default();
        f.font_data.insert("jb".into(), egui::FontData::from_static(include_bytes!("../../fonts/JetBrainsMono-Regular.ttf")).into());
        f.font_data.insert("jbb".into(), egui::FontData::from_static(include_bytes!("../../fonts/JetBrainsMono-Bold.ttf")).into());
        f.families.get_mut(&FontFamily::Proportional).unwrap().insert(0, "jb".into());
        f.families.get_mut(&FontFamily::Monospace).unwrap().insert(0, "jb".into());
        f.families.insert(FontFamily::Name("bold".into()), vec!["jbb".into()]);
        cc.egui_ctx.set_fonts(f);
        cc.egui_ctx.set_visuals(egui::Visuals::light());
        cc.egui_ctx.global_style_mut(|s| {
            s.text_styles.insert(egui::TextStyle::Body, FontId::proportional(13.0));
            s.text_styles.insert(egui::TextStyle::Button, FontId::proportional(13.0));
            s.spacing.button_padding = Vec2::new(9.0, 6.0);
            s.spacing.item_spacing = Vec2::new(6.0, 7.0);
            s.spacing.interact_size.y = 30.0;
            let v = &mut s.visuals;
            v.panel_fill = PN;
            v.window_fill = PN;
            v.extreme_bg_color = PN;
            v.override_text_color = Some(TX);
            v.selection.bg_fill = AC;
            v.hyperlink_color = AC;
            for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.noninteractive, &mut v.widgets.open] {
                w.corner_radius = CornerRadius::same(4);
            }
            v.widgets.inactive.weak_bg_fill = Color32::from_rgb(0xf6, 0xf7, 0xf8);
            v.widgets.inactive.bg_fill = Color32::from_rgb(0xe3, 0xe7, 0xeb);
            v.widgets.inactive.bg_stroke = Stroke::new(1.0, LN);
            v.widgets.hovered.weak_bg_fill = Color32::from_rgb(0xea, 0xf5, 0xf8);
            v.widgets.hovered.bg_stroke = Stroke::new(1.0, AC);
            v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, LN);
        });
        App { tile: 0, cols: 6, rows: 4, labels: true, data: true, power: false, zoom: 0.46, pattern: 0 }
    }

    fn t(&self) -> &Tile {
        &TILES[self.tile]
    }

    fn head(&self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("TileSmith").family(FontFamily::Name("bold".into())).size(20.0));
            ui.label(RichText::new("egui mock-up").color(AM).size(11.0));
        });
        ui.label(RichText::new("LED Wall Pixel Map & Test Pattern Generator").color(MU));
    }

    fn left(&mut self, ui: &mut egui::Ui) {
        section(ui, "Canvases", true, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("▸ Canvas 1").family(FontFamily::Name("bold".into())));
                ui.label(RichText::new("1920×1080").color(MU));
            });
            ui.horizontal_wrapped(|ui| {
                let _ = ui.button("Add canvas");
                ui.add_enabled(false, egui::Button::new("Remove selected canvas"));
            });
        });
        section(ui, "Engineering", true, |ui| {
            ui.label(RichText::new("Tile model").color(MU));
            egui::ComboBox::from_id_salt("tile").width(ui.available_width() - 8.0).selected_text(self.t().name).show_ui(ui, |ui| {
                for (i, t) in TILES.iter().enumerate() {
                    ui.selectable_value(&mut self.tile, i, t.name);
                }
            });
            egui::Grid::new("cr").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
                ui.label(RichText::new("Columns").color(MU));
                ui.add(egui::DragValue::new(&mut self.cols).range(1..=40));
                ui.end_row();
                ui.label(RichText::new("Rows").color(MU));
                ui.add(egui::DragValue::new(&mut self.rows).range(1..=30));
                ui.end_row();
            });
            ui.checkbox(&mut self.labels, "Show tile labels");
        });
        section(ui, "Animation Options", false, |ui| {
            ui.label("…");
        });
        section(ui, "Output options", false, |ui| {
            ui.label("…");
        });
    }

    fn toolbar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            for b in ["New Project", "Save", "Open", "Undo ▾", "Show entire canvas", "Center canvas"] {
                let _ = ui.button(b);
            }
            toggle(ui, "Data", &mut self.data);
            toggle(ui, "Power", &mut self.power);
            if ui.button("Next pattern").clicked() {
                self.pattern = (self.pattern + 1) % 3;
            }
            for b in ["Start NDI®", "Export PNG", "Export PDF", "Start LED Build"] {
                let _ = ui.button(b);
            }
            ui.label(RichText::new("Zoom").color(MU).size(11.0));
            ui.add(egui::Slider::new(&mut self.zoom, 0.1..=1.0).show_value(false));
            ui.label(RichText::new(format!("{}% · still", (self.zoom * 100.0).round())).color(MU));
        });
    }

    fn wall(&self, ui: &mut egui::Ui, h: f32) {
        let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), h), Sense::hover());
        let p = ui.painter_at(r);
        p.rect_filled(r, 0.0, Color32::from_rgb(0xe9, 0xec, 0xef));
        // canvas 1920x1080 fitted into the area, scaled by zoom
        let s = (r.width() / 1920.0).min(r.height() / 1080.0) * (0.55 + self.zoom * 0.45);
        let cv = egui::Rect::from_center_size(r.center(), Vec2::new(1920.0 * s, 1080.0 * s));
        p.rect_filled(cv.translate(Vec2::new(0.0, 6.0)).expand(6.0), 8.0, Color32::from_black_alpha(18));
        p.rect_filled(cv, 0.0, Color32::from_rgb(5, 6, 8));
        let tp = self.t().px as f32 * s;
        let pal = [
            [Color32::from_rgb(0x3f, 0x7f, 0x80), Color32::from_rgb(0x9e, 0xc6, 0xc6)],
            [Color32::from_rgb(0x8a, 0x3f, 0x80), Color32::from_rgb(0xd4, 0xa6, 0xcf)],
            [Color32::from_rgb(0x44, 0x5a, 0x8f), Color32::from_rgb(0xa9, 0xb8, 0xdc)],
        ][self.pattern];
        let fs = (tp * 0.11).clamp(6.0, 13.0);
        for row in 0..self.rows {
            for c in 0..self.cols {
                let tr = egui::Rect::from_min_size(cv.min + Vec2::new(c as f32 * tp, row as f32 * tp), Vec2::splat(tp));
                if !cv.intersects(tr) {
                    continue;
                }
                let tr = tr.intersect(cv);
                p.rect_filled(tr, 0.0, pal[((c + row) % 2) as usize]);
                p.rect_stroke(tr, 0.0, Stroke::new(1.0, Color32::from_rgb(0x2e, 0xd3, 0xe6)), egui::StrokeKind::Inside);
                if self.labels && tp > 40.0 {
                    let n = row * self.cols + c + 1;
                    p.text(tr.center_top() + Vec2::new(0.0, tp * 0.3), Align2::CENTER_CENTER, format!("T{n:02} [C{}:R{}]", c + 1, row + 1), FontId::proportional(fs), Color32::WHITE);
                    if self.data {
                        p.text(tr.left_bottom() + Vec2::new(5.0, -tp * 0.2), Align2::LEFT_CENTER, format!("↑{} →{}", self.rows - row, c + 1), FontId::proportional(fs), Color32::WHITE);
                    }
                    if self.power {
                        p.text(tr.right_bottom() + Vec2::new(-5.0, -tp * 0.2), Align2::RIGHT_CENTER, "⚡A", FontId::proportional(fs), Color32::from_rgb(255, 220, 90));
                    }
                }
            }
        }
        let wr = egui::Rect::from_min_size(cv.min, Vec2::new(self.cols as f32 * tp, self.rows as f32 * tp)).intersect(cv);
        let g = p.layout_no_wrap(format!(" W {} × H {} ", self.cols * self.t().px, self.rows * self.t().px), FontId::proportional(14.0), Color32::WHITE);
        let lr = Align2::CENTER_CENTER.anchor_size(wr.center(), g.size()).expand(3.0);
        p.rect_filled(lr, 2.0, Color32::BLACK);
        p.galley(lr.min + Vec2::splat(3.0), g, Color32::WHITE);
        p.rect_stroke(cv, 0.0, Stroke::new(1.5, Color32::from_rgb(0x2e, 0xd3, 0xe6)), egui::StrokeKind::Outside);
    }

    fn data(&self, ui: &mut egui::Ui) {
        let t = self.t();
        let n = self.cols * self.rows;
        let (wp, hp) = (self.cols * t.px, self.rows * t.px);
        let (wm, hm) = (self.cols as f32 * t.mm / 1000.0, self.rows as f32 * t.mm / 1000.0);
        let lp = wp * hp;
        ui.label(RichText::new("Engineering data").family(FontFamily::Name("bold".into())).size(19.0));
        ui.separator();
        section(ui, "Entire canvas", true, |ui| {
            kv(ui, &[
                ("Canvas", "1920 × 1080".into()),
                ("Aspect", "16:9 (1.78)".into()),
                ("LED walls", "1".into()),
                ("Tiles", n.to_string()),
                ("LED pixels", format!("{} ({:.2} MP)", sep(lp), lp as f32 / 1e6)),
                ("Area", format!("{:.2} m²", wm * hm)),
                ("Weight", format!("{:.1} kg / {:.0} lbs", n as f32 * t.kg, n as f32 * t.kg * 2.2046)),
                ("Peak power", format!("{:.2} kW", n as f32 * t.w / 1000.0)),
                ("Typical (40%)", format!("{:.2} kW", n as f32 * t.w * 0.4 / 1000.0)),
            ]);
        });
        section(ui, "LED Tiles", true, |ui| {
            ui.label(RichText::new(t.name).color(AC).family(FontFamily::Name("bold".into())));
            kv(ui, &[
                ("Pixels", format!("{0} × {0}", t.px)),
                ("Size", format!("{0} × {0} mm", t.mm)),
                ("Pixel pitch", format!("{:.1} mm", t.mm / t.px as f32)),
                ("Weight", format!("{} kg", t.kg)),
                ("Max power", format!("{} W", t.w)),
            ]);
        });
        section(ui, "LED Wall", true, |ui| {
            kv(ui, &[
                ("Wall pixels", format!("{wp} × {hp}")),
                ("Tiles", format!("{n} ({} × {})", self.cols, self.rows)),
                ("Wall size", format!("{wm:.2} × {hm:.2} m")),
            ]);
        });
    }
}

fn sep(n: u32) -> String {
    let s = n.to_string();
    let mut o = String::new();
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            o.push(',');
        }
        o.push(ch);
    }
    o
}

fn section(ui: &mut egui::Ui, title: &str, open: bool, body: impl FnOnce(&mut egui::Ui)) {
    // the whole header row opens and closes the section
    egui::CollapsingHeader::new(RichText::new(title).color(AC).family(FontFamily::Name("bold".into()))).default_open(open).show(ui, |ui| {
        ui.add_space(4.0);
        body(ui);
    });
    ui.add_space(4.0);
    ui.separator();
}

fn kv(ui: &mut egui::Ui, rows: &[(&str, String)]) {
    ui.spacing_mut().interact_size.y = 18.0;
    ui.spacing_mut().item_spacing.y = 9.0;
    for (k, v) in rows {
        ui.horizontal(|ui| {
            ui.label(*k);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(v);
            });
        });
        let r = ui.cursor();
        ui.painter().hline(r.x_range(), r.top() - 3.0, Stroke::new(1.0, Color32::from_rgb(0xec, 0xef, 0xf2)));
    }
}

fn toggle(ui: &mut egui::Ui, text: &str, on: &mut bool) {
    let b = egui::Button::new(RichText::new(text).color(if *on { AC } else { TX }))
        .fill(if *on { Color32::from_rgb(0xea, 0xf5, 0xf8) } else { Color32::from_rgb(0xf6, 0xf7, 0xf8) })
        .stroke(Stroke::new(if *on { 1.5 } else { 1.0 }, if *on { AC } else { LN }));
    if ui.add(b).clicked() {
        *on = !*on;
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _f: &mut eframe::Frame) {
        let wide = ui.ctx().content_rect().width() >= 900.0;
        let pad = egui::Frame::new().fill(PN).inner_margin(egui::Margin::same(16));
        if wide {
            egui::Panel::left("l").exact_size(330.0).frame(pad.stroke(Stroke::new(1.0, LN))).show(ui, |ui| {
                self.head(ui);
                ui.separator();
                egui::ScrollArea::vertical().show(ui, |ui| self.left(ui));
            });
            egui::Panel::right("r").exact_size(310.0).frame(pad).show(ui, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| self.data(ui));
            });
            egui::Panel::top("t").frame(egui::Frame::new().fill(BG).inner_margin(egui::Margin::same(6))).show(ui, |ui| self.toolbar(ui));
            egui::CentralPanel::default().frame(egui::Frame::new().fill(BG)).show(ui, |ui| {
                let h = ui.available_height();
                self.wall(ui, h);
            });
        } else {
            egui::CentralPanel::default().frame(pad).show(ui, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    self.head(ui);
                    self.left(ui);
                    self.toolbar(ui);
                    self.wall(ui, ui.available_width() * 0.75);
                    ui.add_space(8.0);
                    self.data(ui);
                });
            });
        }
    }
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
fn android_main(app: winit::platform::android::activity::AndroidApp) {
    let o = eframe::NativeOptions { android_app: Some(app), ..Default::default() };
    eframe::run_native("TileSmith egui mock-up", o, Box::new(|cc| Ok(Box::new(App::new(cc))))).unwrap();
}
