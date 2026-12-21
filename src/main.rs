//! Rustman — a local-first desktop API client.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod automation;
mod fonts;
mod perf;
mod tabs;
mod theme;
mod ui;

fn main() -> eframe::Result {
    rustman_core::http::ensure_crypto_provider();
    // Headless load test: `rustman run <collection.json> [options]`.
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("run") {
        attach_console();
        std::process::exit(rustman_core::load::cli::main(&args[1..]));
    }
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
    eframe::run_native(
        "Rustman",
        options,
        Box::new(|cc| Ok(Box::new(app::RustmanApp::new(cc)))),
    )
}

/// Release builds on Windows are GUI programs without a console; reuse the
/// parent's console so `rustman run` output shows up in the terminal.
/// (`rustman-cli` is the console build that shells also wait for.)
#[cfg(windows)]
fn attach_console() {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn AttachConsole(process_id: u32) -> i32;
    }
    const ATTACH_PARENT_PROCESS: u32 = u32::MAX;
    // SAFETY: plain Win32 call without pointers; failure just means no console.
    unsafe {
        AttachConsole(ATTACH_PARENT_PROCESS);
    }
}

#[cfg(not(windows))]
fn attach_console() {}

/// Rustman's own icon (orange tile, white "R", teal lightning badge), from
/// `assets/icon/window.png`, which `scripts/make-icons.sh` renders.
fn app_icon() -> egui::IconData {
    decode_icon(include_bytes!("../assets/icon/window.png")).unwrap_or_default()
}

fn decode_icon(bytes: &[u8]) -> Option<egui::IconData> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().ok()?;
    let mut buf = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buf).ok()?;
    if info.color_type != png::ColorType::Rgba {
        return None;
    }
    buf.truncate(info.buffer_size());
    Some(egui::IconData {
        rgba: buf,
        width: info.width,
        height: info.height,
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn window_icon_decodes() {
        let icon = super::app_icon();
        assert_eq!((icon.width, icon.height), (256, 256));
        assert_eq!(icon.rgba.len(), 256 * 256 * 4);
    }
}
