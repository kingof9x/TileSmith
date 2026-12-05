fn main() -> eframe::Result {
    let o = eframe::NativeOptions { viewport: eframe::egui::ViewportBuilder::default().with_inner_size(size()).with_title("TileSmith egui mock-up"), ..Default::default() };
    eframe::run_native("TileSmith egui mock-up", o, Box::new(|cc| Ok(Box::new(egui_mock::App::new(cc)))))
}
// MOCK_SIZE=412x880 opens a phone-sized window (for screenshots)
fn size() -> [f32; 2] {
    let s = std::env::var("MOCK_SIZE").unwrap_or("1600x900".into());
    let (w, h) = s.split_once('x').unwrap_or(("1600", "900"));
    [w.parse().unwrap_or(1600.0), h.parse().unwrap_or(900.0)]
}
