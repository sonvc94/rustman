//! Scripted UI steps for headless verification (screenshots in CI or on
//! machines where OS-level screen capture is not permitted).
//!
//! Enabled only when `RUSTMAN_AUTOMATION` is set, e.g.
//! `RUSTMAN_AUTOMATION="wait=800;send;wait=300;screenshot=/tmp/a.png;quit"`.
//! Steps run in order through the same actions the UI uses:
//! `wait=<ms>`, `send` (active tab; waits for the response), `toggle-theme`,
//! `theme=light|dark`, `accent=<RRGGBB>`, `sidebar=collections|environments|history`,
//! `settings` (open the Settings dialog), `close-dialog`, `tab=<index>`,
//! `screenshot=<path.png>` (waits until written) and `quit`.

use crate::app::{Action, RustmanApp};
use crate::tabs::SidebarSection;
use crate::theme::ThemeMode;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const ENV_VAR: &str = "RUSTMAN_AUTOMATION";

#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    Wait(Duration),
    Send,
    ToggleTheme,
    Theme(ThemeMode),
    Accent([u8; 3]),
    Sidebar(SidebarSection),
    Settings,
    CloseDialog,
    Tab(usize),
    Screenshot(PathBuf),
    Quit,
}

pub fn parse(script: &str) -> Result<Vec<Step>, String> {
    script
        .split(';')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| {
            let (k, v) = s.split_once('=').map(|(k, v)| (k.trim(), v.trim())).unwrap_or((s, ""));
            Ok(match k {
                "wait" => Step::Wait(Duration::from_millis(v.parse().map_err(|_| format!("bad wait: {v}"))?)),
                "send" => Step::Send,
                "toggle-theme" => Step::ToggleTheme,
                "theme" => Step::Theme(match v {
                    "light" => ThemeMode::Light,
                    "dark" => ThemeMode::Dark,
                    _ => return Err(format!("bad theme: {v}")),
                }),
                "accent" => {
                    let h = v.trim_start_matches('#');
                    let n = u32::from_str_radix(h, 16).map_err(|_| format!("bad accent: {v}"))?;
                    if h.len() != 6 {
                        return Err(format!("bad accent: {v}"));
                    }
                    Step::Accent([(n >> 16) as u8, (n >> 8) as u8, n as u8])
                }
                "sidebar" => Step::Sidebar(match v {
                    "collections" => SidebarSection::Collections,
                    "environments" => SidebarSection::Environments,
                    "history" => SidebarSection::History,
                    _ => return Err(format!("bad sidebar: {v}")),
                }),
                "settings" => Step::Settings,
                "close-dialog" => Step::CloseDialog,
                "tab" => Step::Tab(v.parse().map_err(|_| format!("bad tab: {v}"))?),
                "screenshot" => Step::Screenshot(PathBuf::from(v)),
                "quit" => Step::Quit,
                _ => return Err(format!("unknown step: {s}")),
            })
        })
        .collect()
}

/// Filled by the screenshot callback once the PNG is written (or failed).
type ShotSlot = Arc<Mutex<Option<Result<(), String>>>>;

pub struct Automation {
    steps: VecDeque<Step>,
    wait_until: Option<Instant>,
    waiting_send: bool,
    shot: Option<ShotSlot>,
}

impl Automation {
    pub fn from_env() -> Option<Self> {
        let script = std::env::var(ENV_VAR).ok()?;
        match parse(&script) {
            Ok(steps) => Some(Self {
                steps: steps.into(),
                // Let the first frames lay out before acting.
                wait_until: Some(Instant::now() + Duration::from_millis(500)),
                waiting_send: false,
                shot: None,
            }),
            Err(e) => {
                eprintln!("{ENV_VAR}: {e}");
                None
            }
        }
    }
}

impl RustmanApp {
    /// Advances the automation script by at most one step per frame.
    pub fn run_automation(&mut self, ctx: &egui::Context) {
        let Some(mut auto) = self.automation.take() else { return };
        ctx.request_repaint_after(Duration::from_millis(50));
        let busy = 'busy: {
            if let Some(t) = auto.wait_until {
                if Instant::now() < t {
                    break 'busy true;
                }
                auto.wait_until = None;
            }
            if auto.waiting_send {
                let in_flight = self.tabs.get(self.active).and_then(|t| t.request()).is_some_and(|t| t.in_flight.is_some());
                if in_flight {
                    break 'busy true;
                }
                auto.waiting_send = false;
            }
            if let Some(shot) = &auto.shot {
                let done = shot.lock().map(|mut g| g.take()).unwrap_or(None);
                match done {
                    None => break 'busy true,
                    Some(r) => {
                        if let Err(e) = r {
                            eprintln!("screenshot failed: {e}");
                        }
                        auto.shot = None;
                    }
                }
            }
            false
        };
        if !busy && let Some(step) = auto.steps.pop_front() {
            match step {
                Step::Wait(d) => auto.wait_until = Some(Instant::now() + d),
                Step::Send => {
                    self.actions.push(Action::Send(self.active));
                    auto.waiting_send = true;
                    auto.wait_until = Some(Instant::now() + Duration::from_millis(100));
                }
                Step::ToggleTheme => self.actions.push(Action::ToggleTheme),
                Step::Theme(t) => {
                    self.settings.theme = t;
                    self.settings_dirty = true;
                }
                Step::Accent(a) => {
                    self.settings.accent = a;
                    self.settings_dirty = true;
                }
                Step::Sidebar(s) => self.sidebar = s,
                Step::Settings => self.actions.push(Action::OpenSettings),
                Step::CloseDialog => self.dialog = None,
                Step::Tab(i) => self.actions.push(Action::SelectTab(i)),
                Step::Screenshot(path) => {
                    let slot = Arc::new(Mutex::new(None));
                    let out = slot.clone();
                    let repaint = ctx.clone();
                    ctx.request_screenshot(move |img| {
                        let r = save_png(&path, &img);
                        if r.is_ok() {
                            eprintln!("screenshot saved: {}", path.display());
                        }
                        if let Ok(mut g) = out.lock() {
                            *g = Some(r);
                        }
                        repaint.request_repaint();
                    });
                    auto.shot = Some(slot);
                }
                Step::Quit => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            }
        }
        self.automation = Some(auto);
    }
}

fn save_png(path: &std::path::Path, img: &egui::ColorImage) -> Result<(), String> {
    let file = std::fs::File::create(path).map_err(|e| e.to_string())?;
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), img.width() as u32, img.height() as u32);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut w = enc.write_header().map_err(|e| e.to_string())?;
    w.write_image_data(img.as_raw()).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_automation_script() {
        let s = parse("wait=200; send; theme=light; accent=#13a8a8; sidebar=history; screenshot=/tmp/x.png; quit").unwrap();
        assert_eq!(s[0], Step::Wait(Duration::from_millis(200)));
        assert_eq!(s[1], Step::Send);
        assert_eq!(s[2], Step::Theme(ThemeMode::Light));
        assert_eq!(s[3], Step::Accent([0x13, 0xa8, 0xa8]));
        assert_eq!(s[4], Step::Sidebar(SidebarSection::History));
        assert_eq!(s[6], Step::Quit);
        assert!(parse("bogus").is_err());
        assert!(parse("accent=12").is_err());
    }
}
