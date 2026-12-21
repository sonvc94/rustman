//! Rustman — a local-first desktop API client.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod automation;
mod tabs;
mod theme;
mod ui;

fn main() -> eframe::Result {
    rustman_core::http::ensure_crypto_provider();
    let viewport = egui::ViewportBuilder::default()
        .with_title("Rustman")
        .with_app_id("rustman")
        .with_inner_size([1400.0, 900.0])
        .with_min_inner_size([900.0, 600.0])
        .with_icon(std::sync::Arc::new(app_icon()));
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    eframe::run_native("Rustman", options, Box::new(|cc| Ok(Box::new(app::RustmanApp::new(cc)))))
}

/// Rustman's own icon, drawn procedurally: an orange rounded square with a
/// white orbit ring and satellite dot.
fn app_icon() -> egui::IconData {
    const N: usize = 256;
    let mut rgba = vec![0u8; N * N * 4];
    let c = N as f32 / 2.0;
    for y in 0..N {
        for x in 0..N {
            let fx = x as f32 + 0.5;
            let fy = y as f32 + 0.5;
            // Rounded-square mask.
            let r = 56.0;
            let qx = (fx - c).abs() - (c - 8.0 - r);
            let qy = (fy - c).abs() - (c - 8.0 - r);
            let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - r;
            let mask = (0.5 - outside).clamp(0.0, 1.0);
            if mask <= 0.0 {
                continue;
            }
            let mut col = [0xf2 as f32, 0x6b as f32, 0x3a as f32];
            let d = ((fx - c).powi(2) + (fy - c).powi(2)).sqrt();
            let ring = (1.0 - ((d - 62.0).abs() - 11.0).clamp(0.0, 1.0)).clamp(0.0, 1.0);
            let sat = ((fx - (c + 44.0)).powi(2) + (fy - (c - 44.0)).powi(2)).sqrt();
            let dot = (24.5 - sat).clamp(0.0, 1.0);
            let white = ring.max(dot);
            for ch in &mut col {
                *ch = *ch + (255.0 - *ch) * white;
            }
            let i = (y * N + x) * 4;
            rgba[i] = col[0] as u8;
            rgba[i + 1] = col[1] as u8;
            rgba[i + 2] = col[2] as u8;
            rgba[i + 3] = (mask * 255.0) as u8;
        }
    }
    egui::IconData {
        rgba,
        width: N as u32,
        height: N as u32,
    }
}
