use eframe::egui;

pub fn order(a: usize, b: usize) -> (usize, usize) {
    if a <= b { (a, b) } else { (b, a) }
}

pub fn blend(a: egui::Color32, b: egui::Color32, t: f32) -> egui::Color32 {
    let l = |x: u8, y: u8| (x as f32 * (1.0 - t) + y as f32 * t) as u8;
    egui::Color32::from_rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
}

pub fn color_for(b: u8) -> egui::Color32 {
    match b.to_ascii_uppercase() {
        b'A' => egui::Color32::from_rgb(170, 255, 170),
        b'C' => egui::Color32::from_rgb(170, 200, 255),
        b'G' => egui::Color32::from_rgb(255, 220, 170),
        b'T' | b'U' => egui::Color32::from_rgb(255, 170, 170),
        b'-' | b'.' => egui::Color32::from_gray(220),
        b'N' | b'X' => egui::Color32::from_gray(190),
        b'D' | b'E' => egui::Color32::from_rgb(255, 160, 160),
        b'K' | b'R' | b'H' => egui::Color32::from_rgb(160, 190, 255),
        b'S' | b'Q' => egui::Color32::from_rgb(200, 255, 200),
        b'F' | b'Y' | b'W' => egui::Color32::from_rgb(230, 200, 255),
        b'P' => egui::Color32::from_rgb(255, 230, 180),
        _ => egui::Color32::from_gray(230),
    }
}
