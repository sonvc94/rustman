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
//! Performance tests: `sidebar=performance`, `perf` / `perf=<collection name>`
//! (open a Performance tab), `perf-run` (start the active tab's test),
//! `perf-stop`, `perf-wait` (until the active test has finished) and
//! `perf-view=overview|requests|checks`.
//! Real input (injected before egui sees the frame, so widgets react as to
//! a user): `size=<W>x<H>` (window inner size in points), `click=<x>,<y>`,
//! `right-click=<x>,<y>` (points, top-left origin), `scroll=<x>,<y>,<dy>`
//! (mouse wheel over a point; negative `dy` scrolls down), `dialog=<path>`
//! (the next native file dialog is skipped and answers `path`), `key=<[cmd+][shift+]name>`
//! (e.g. `key=cmd+w`, `key=escape`, `key=cmd+f`) and `type=<text>`.

use crate::app::{Action, RustmanApp};
use crate::perf::ResultView;
use crate::tabs::SidebarSection;
use crate::theme::ThemeMode;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const ENV_VAR: &str = "RUSTMAN_AUTOMATION";

/// Paths queued by `dialog=<path>`: the next file dialog returns one of them
/// instead of showing the native panel, so the code behind it can be checked.
static DIALOG_ANSWERS: Mutex<VecDeque<PathBuf>> = Mutex::new(VecDeque::new());

fn queued_dialog_answer() -> Option<PathBuf> {
    DIALOG_ANSWERS.lock().ok()?.pop_front()
}

/// `rfd` save dialog, answered by automation when a path is queued.
pub fn save_file(dialog: rfd::FileDialog) -> Option<PathBuf> {
    queued_dialog_answer().or_else(|| dialog.save_file())
}

/// `rfd` open dialog, answered by automation when a path is queued.
pub fn pick_file(dialog: rfd::FileDialog) -> Option<PathBuf> {
    queued_dialog_answer().or_else(|| dialog.pick_file())
}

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
    Perf(Option<String>),
    PerfRun,
    PerfStop,
    PerfWait,
    PerfView(ResultView),
    Size(f32, f32),
    Click { x: f32, y: f32, secondary: bool },
    Scroll { x: f32, y: f32, dy: f32 },
    DialogAnswer(PathBuf),
    Key(egui::Modifiers, egui::Key),
    Type(String),
}

fn parse_point(v: &str) -> Result<(f32, f32), String> {
    let (x, y) = v.split_once(',').ok_or_else(|| format!("bad point: {v}"))?;
    Ok((
        x.trim().parse().map_err(|_| format!("bad point: {v}"))?,
        y.trim().parse().map_err(|_| format!("bad point: {v}"))?,
    ))
}

fn parse_key(v: &str) -> Result<(egui::Modifiers, egui::Key), String> {
    let mut mods = egui::Modifiers::NONE;
    let mut parts: Vec<&str> = v.split('+').map(str::trim).collect();
    let name = parts.pop().unwrap_or_default();
    for m in parts {
        match m.to_ascii_lowercase().as_str() {
            // The platform's command key: ⌘ on macOS, Ctrl elsewhere.
            "cmd" | "command" => mods = mods | egui::Modifiers::COMMAND | platform_command(),
            "ctrl" => mods |= egui::Modifiers::CTRL,
            "shift" => mods |= egui::Modifiers::SHIFT,
            "alt" => mods |= egui::Modifiers::ALT,
            _ => return Err(format!("bad key modifier: {m}")),
        }
    }
    let key = match name.to_ascii_lowercase().as_str() {
        "enter" | "return" => egui::Key::Enter,
        "escape" | "esc" => egui::Key::Escape,
        "tab" => egui::Key::Tab,
        "backspace" => egui::Key::Backspace,
        "down" => egui::Key::ArrowDown,
        "up" => egui::Key::ArrowUp,
        other => egui::Key::from_name(other)
            .or_else(|| egui::Key::from_name(&other.to_ascii_uppercase()))
            .ok_or_else(|| format!("bad key: {name}"))?,
    };
    Ok((mods, key))
}

fn platform_command() -> egui::Modifiers {
    if cfg!(target_os = "macos") {
        egui::Modifiers::MAC_CMD
    } else {
        egui::Modifiers::CTRL
    }
}

pub fn parse(script: &str) -> Result<Vec<Step>, String> {
    script
        .split(';')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| {
            let (k, v) = s
                .split_once('=')
                .map(|(k, v)| (k.trim(), v.trim()))
                .unwrap_or((s, ""));
            Ok(match k {
                "wait" => Step::Wait(Duration::from_millis(
                    v.parse().map_err(|_| format!("bad wait: {v}"))?,
                )),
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
                    "performance" => SidebarSection::Performance,
                    _ => return Err(format!("bad sidebar: {v}")),
                }),
                "settings" => Step::Settings,
                "close-dialog" => Step::CloseDialog,
                "tab" => Step::Tab(v.parse().map_err(|_| format!("bad tab: {v}"))?),
                "screenshot" => Step::Screenshot(PathBuf::from(v)),
                "quit" => Step::Quit,
                "perf" => Step::Perf((!v.is_empty()).then(|| v.to_string())),
                "perf-run" => Step::PerfRun,
                "perf-stop" => Step::PerfStop,
                "perf-wait" => Step::PerfWait,
                "perf-view" => Step::PerfView(match v {
                    "overview" => ResultView::Overview,
                    "requests" => ResultView::Requests,
                    "checks" => ResultView::Checks,
                    _ => return Err(format!("bad perf-view: {v}")),
                }),
                "size" => {
                    let (w, h) = v.split_once('x').ok_or_else(|| format!("bad size: {v}"))?;
                    Step::Size(
                        w.parse().map_err(|_| format!("bad size: {v}"))?,
                        h.parse().map_err(|_| format!("bad size: {v}"))?,
                    )
                }
                "click" | "right-click" => {
                    let (x, y) = parse_point(v)?;
                    Step::Click {
                        x,
                        y,
                        secondary: k == "right-click",
                    }
                }
                "scroll" => {
                    let mut it = v.split(',').map(|n| n.trim().parse::<f32>());
                    match (it.next(), it.next(), it.next(), it.next()) {
                        (Some(Ok(x)), Some(Ok(y)), Some(Ok(dy)), None) => Step::Scroll { x, y, dy },
                        _ => return Err(format!("bad scroll: {v}")),
                    }
                }
                "key" => {
                    let (m, key) = parse_key(v)?;
                    Step::Key(m, key)
                }
                "type" => Step::Type(v.to_string()),
                "dialog" => Step::DialogAnswer(PathBuf::from(v)),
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
    waiting_perf: bool,
    shot: Option<ShotSlot>,
    /// Raw input batches, one handed to egui per frame.
    input: VecDeque<Vec<egui::Event>>,
}

impl Automation {
    /// Feeds the next queued input batch into this frame (see
    /// `eframe::App::raw_input_hook`).
    pub fn inject(&mut self, raw: &mut egui::RawInput) {
        if let Some(batch) = self.input.pop_front() {
            raw.events.extend(batch);
        }
    }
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
                waiting_perf: false,
                shot: None,
                input: VecDeque::new(),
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
        let Some(mut auto) = self.automation.take() else {
            return;
        };
        ctx.request_repaint_after(Duration::from_millis(50));
        let busy = 'busy: {
            if let Some(t) = auto.wait_until {
                if Instant::now() < t {
                    break 'busy true;
                }
                auto.wait_until = None;
            }
            if auto.waiting_send {
                let in_flight = self
                    .tabs
                    .get(self.active)
                    .and_then(|t| t.request())
                    .is_some_and(|t| t.in_flight.is_some());
                if in_flight {
                    break 'busy true;
                }
                auto.waiting_send = false;
            }
            if auto.waiting_perf {
                let running = self
                    .tabs
                    .get(self.active)
                    .and_then(|t| t.perf())
                    .is_some_and(|p| p.is_running());
                if running {
                    break 'busy true;
                }
                auto.waiting_perf = false;
            }
            if !auto.input.is_empty() {
                break 'busy true;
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
                Step::Perf(name) => {
                    let collection_id = name.and_then(|n| {
                        self.ws
                            .collections
                            .iter()
                            .find(|c| c.name == n)
                            .map(|c| c.id.clone())
                    });
                    self.actions.push(Action::OpenPerformance {
                        collection_id,
                        item_id: None,
                    });
                }
                Step::PerfRun => self.actions.push(Action::StartLoad(self.active)),
                Step::PerfStop => self.actions.push(Action::StopLoad(self.active)),
                Step::PerfWait => {
                    auto.waiting_perf = true;
                    auto.wait_until = Some(Instant::now() + Duration::from_millis(100));
                }
                Step::Size(w, h) => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(w, h)));
                    auto.wait_until = Some(Instant::now() + Duration::from_millis(400));
                }
                Step::Click { x, y, secondary } => {
                    let pos = egui::pos2(x, y);
                    let button = if secondary {
                        egui::PointerButton::Secondary
                    } else {
                        egui::PointerButton::Primary
                    };
                    let press = |pressed| egui::Event::PointerButton {
                        pos,
                        button,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    };
                    auto.input.extend([
                        vec![egui::Event::PointerMoved(pos)],
                        vec![press(true)],
                        vec![press(false)],
                        vec![],
                    ]);
                    auto.wait_until = Some(Instant::now() + Duration::from_millis(150));
                }
                Step::DialogAnswer(path) => {
                    if let Ok(mut q) = DIALOG_ANSWERS.lock() {
                        q.push_back(path);
                    }
                }
                Step::Scroll { x, y, dy } => {
                    let pos = egui::pos2(x, y);
                    let wheel = egui::Event::MouseWheel {
                        unit: egui::MouseWheelUnit::Point,
                        delta: egui::vec2(0.0, dy),
                        phase: egui::TouchPhase::Move,
                        source: egui::MouseWheelSource::Unknown,
                        modifiers: egui::Modifiers::NONE,
                    };
                    auto.input
                        .extend([vec![egui::Event::PointerMoved(pos)], vec![wheel], vec![]]);
                    auto.wait_until = Some(Instant::now() + Duration::from_millis(400));
                }
                Step::Key(modifiers, key) => {
                    let ev = |pressed| egui::Event::Key {
                        key,
                        physical_key: None,
                        pressed,
                        repeat: false,
                        modifiers,
                    };
                    auto.input.extend([vec![ev(true)], vec![ev(false)], vec![]]);
                    auto.wait_until = Some(Instant::now() + Duration::from_millis(150));
                }
                Step::Type(text) => {
                    auto.input.extend([vec![egui::Event::Text(text)], vec![]]);
                    auto.wait_until = Some(Instant::now() + Duration::from_millis(150));
                }
                Step::PerfView(v) => {
                    if let Some(p) = self.tabs.get_mut(self.active).and_then(|t| t.perf_mut()) {
                        p.view = v;
                    }
                }
            }
        }
        self.automation = Some(auto);
    }
}

fn save_png(path: &std::path::Path, img: &egui::ColorImage) -> Result<(), String> {
    let file = std::fs::File::create(path).map_err(|e| e.to_string())?;
    let mut enc = png::Encoder::new(
        std::io::BufWriter::new(file),
        img.width() as u32,
        img.height() as u32,
    );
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
        let p = parse("sidebar=performance; perf=Demo; perf-run; perf-wait; perf-view=checks; perf-stop; perf").unwrap();
        assert_eq!(p[0], Step::Sidebar(SidebarSection::Performance));
        assert_eq!(p[1], Step::Perf(Some("Demo".into())));
        assert_eq!(p[4], Step::PerfView(ResultView::Checks));
        assert_eq!(p[6], Step::Perf(None));
        let i =
            parse("size=1100x750; click=10,20.5; right-click=3,4; key=cmd+w; key=escape; type=a b")
                .unwrap();
        assert_eq!(i[0], Step::Size(1100.0, 750.0));
        assert_eq!(
            i[1],
            Step::Click {
                x: 10.0,
                y: 20.5,
                secondary: false
            }
        );
        assert_eq!(
            i[2],
            Step::Click {
                x: 3.0,
                y: 4.0,
                secondary: true
            }
        );
        assert!(matches!(&i[3], Step::Key(m, egui::Key::W) if m.command));
        assert_eq!(i[4], Step::Key(egui::Modifiers::NONE, egui::Key::Escape));
        assert_eq!(i[5], Step::Type("a b".into()));
        assert_eq!(
            parse("scroll=5,6,-300").unwrap(),
            vec![Step::Scroll {
                x: 5.0,
                y: 6.0,
                dy: -300.0
            }]
        );
        assert!(parse("scroll=5,6").is_err());
        assert_eq!(
            parse("dialog=/tmp/x.json").unwrap(),
            vec![Step::DialogAnswer(PathBuf::from("/tmp/x.json"))]
        );
        assert!(parse("key=hyper+w").is_err() && parse("size=10").is_err());
        assert!(parse("bogus").is_err());
        assert!(parse("accent=12").is_err());
    }
}
