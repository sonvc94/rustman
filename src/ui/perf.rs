//! Performance tab: load profile editor, live run view with charts and the
//! k6-style end-of-run summary.

use crate::app::{Action, RustmanApp};
use crate::fonts::icon;
use crate::perf::{
    CHECK_KINDS, PerfConfig, ProfileKind, ResultView, check_kind_index, flatten_items,
};
use crate::theme::{Colors, rgb};
use crate::ui::widgets::{self, accent_button, method_label, sub_tabs};
use egui::{
    Align2, Color32, FontId, Frame, Margin, Pos2, Rect, RichText, Sense, Stroke, Ui, Vec2, pos2,
    vec2,
};
use rustman_core::load::{
    Check, CheckRule, Comparison, LatencyStats, LoadSummary, Stage, Threshold, ThresholdMetric,
    TimePoint, fmt_bytes, fmt_ms, fmt_num, format_duration_ms,
};
use rustman_core::{Collection, Item, Method};

/// Categorical series colours (validated reference slots 1 and 2), per theme.
fn series(c: &Colors, slot: usize) -> Color32 {
    match (slot, c.dark) {
        (0, false) => rgb([0x25, 0x7d, 0xe0]),
        (0, true) => rgb([0x33, 0x8c, 0xed]),
        (_, false) => rgb([0xf4, 0x72, 0x30]),
        (_, true) => rgb([0xe7, 0x66, 0x24]),
    }
}

fn status_color(label: &str, c: &Colors) -> Color32 {
    match label {
        "passed" => c.success,
        "running" => series(c, 0),
        "stopped" => c.warning,
        _ => c.error,
    }
}

struct Line<'a> {
    label: &'a str,
    color: Color32,
    value: fn(&TimePoint) -> f64,
}

impl RustmanApp {
    pub fn performance_view(&mut self, ui: &mut Ui, i: usize) {
        let c = self.colors();
        let tab_id = self.tabs[i].id;
        // Leave the results at least ~480 pt; the editor gives way first.
        let max = (ui.available_width() - 440.0).clamp(320.0, 560.0);
        egui::Panel::left(("perf_config", tab_id))
            .resizable(true)
            .default_size(390.0_f32.min(max))
            .min_size(320.0)
            .max_size(max)
            .frame(
                Frame::new()
                    .fill(c.surface)
                    .inner_margin(Margin::symmetric(14, 10))
                    .stroke(Stroke::new(1.0, c.border)),
            )
            .show(ui, |ui| {
                ui.set_min_height(ui.available_height());
                self.perf_config(ui, i);
            });
        egui::CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(c.background)
                    .inner_margin(Margin::symmetric(18, 12)),
            )
            .show(ui, |ui| self.perf_results(ui, i));
    }

    // ------------------------------------------------------------ configuration

    fn perf_config(&mut self, ui: &mut Ui, i: usize) {
        let c = self.colors();
        let Some(p) = self.tabs[i].perf() else { return };
        let running = p.is_running();
        let mut cfg = p.config.clone();

        ui.horizontal(|ui| {
            ui.label(
                RichText::new("Performance test")
                    .strong()
                    .size(16.0)
                    .color(c.text),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if running {
                    let stop =
                        egui::Button::new(RichText::new("Stop").strong().color(Color32::WHITE))
                            .fill(c.error);
                    if ui.add_sized(Vec2::new(86.0, 30.0), stop).clicked() {
                        self.actions.push(Action::StopLoad(i));
                    }
                } else if accent_button(ui, "Run", &c, Vec2::new(86.0, 30.0))
                    .on_hover_text("Start the test (Ctrl/Cmd+Enter)")
                    .clicked()
                {
                    self.actions.push(Action::StartLoad(i));
                }
            });
        });
        ui.label(
            RichText::new("Simulate traffic from virtual users and measure how the API holds up.")
                .small()
                .color(c.text_secondary),
        );
        ui.add_space(6.0);

        egui::ScrollArea::vertical()
            .id_salt(("perf_cfg_scroll", self.tabs[i].id))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.add_enabled_ui(!running, |ui| {
                    ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                    let requests = self.scenario_section(ui, &mut cfg, &c);
                    self.profile_section(ui, &mut cfg, &c);
                    section(ui, "Options", &c);
                    egui::Grid::new(("perf_opts", i))
                        .num_columns(2)
                        .spacing([12.0, 6.0])
                        .show(ui, |ui| {
                            ui.label("Think time");
                            ui.add(
                                egui::DragValue::new(&mut cfg.think_time_ms)
                                    .range(0..=600_000)
                                    .speed(10.0)
                                    .suffix(" ms"),
                            )
                            .on_hover_text("Pause after each iteration of the scenario");
                            ui.end_row();
                            ui.label("Request timeout");
                            ui.horizontal(|ui| {
                                ui.add(
                                    egui::DragValue::new(&mut cfg.timeout_ms)
                                        .range(0..=600_000)
                                        .speed(100.0)
                                        .suffix(" ms"),
                                );
                                if cfg.timeout_ms == 0 {
                                    ui.label(RichText::new("none").small().color(c.text_secondary));
                                }
                            });
                            ui.end_row();
                        });
                    checks_section(ui, &mut cfg.checks, &requests, &c);
                    thresholds_section(ui, &mut cfg.thresholds, &c);
                    ui.add_space(12.0);
                });
            });
        if let Some(p) = self.tabs[i].perf_mut()
            && p.config != cfg
        {
            p.config = cfg;
        }
    }

    /// Collection / item pickers and the ordered request list. Returns the
    /// scenario's requests as (id, name) for the check editor.
    fn scenario_section(
        &self,
        ui: &mut Ui,
        cfg: &mut PerfConfig,
        c: &Colors,
    ) -> Vec<(String, String)> {
        section(ui, "Scenario", c);
        let col = cfg
            .collection_id
            .as_deref()
            .and_then(|id| self.ws.collections.iter().find(|x| x.id == id));
        let width = ui.available_width() - 90.0;
        egui::Grid::new("perf_scenario")
            .num_columns(2)
            .spacing([12.0, 6.0])
            .show(ui, |ui| {
                ui.label("Collection");
                let mut selected = cfg.collection_id.clone();
                egui::ComboBox::from_id_salt("perf_collection")
                    .width(width)
                    .selected_text(
                        col.map(|c| c.name.as_str())
                            .unwrap_or("Choose a collection"),
                    )
                    .show_ui(ui, |ui| {
                        for x in &self.ws.collections {
                            ui.selectable_value(&mut selected, Some(x.id.clone()), &x.name);
                        }
                    });
                if selected != cfg.collection_id {
                    cfg.collection_id = selected;
                    cfg.item_id = None;
                }
                ui.end_row();
                ui.label("Run");
                let item_name = |id: &str| {
                    col.and_then(|c| c.find(id))
                        .map(|i| i.name().to_string())
                        .unwrap_or_else(|| "(missing)".into())
                };
                egui::ComboBox::from_id_salt("perf_item")
                    .width(width)
                    .selected_text(
                        cfg.item_id
                            .as_deref()
                            .map(item_name)
                            .unwrap_or_else(|| "Entire collection".into()),
                    )
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut cfg.item_id, None, "Entire collection");
                        if let Some(col) = col {
                            for (depth, item) in flatten_items(&col.items) {
                                let indent = "    ".repeat(depth);
                                let text = match item {
                                    Item::Folder(f) => {
                                        format!("{indent}{} {}", icon::FOLDER, f.name)
                                    }
                                    Item::Request(r) => format!(
                                        "{indent}{} {}",
                                        widgets::method_short(r.method),
                                        r.display_name()
                                    ),
                                };
                                ui.selectable_value(
                                    &mut cfg.item_id,
                                    Some(item.id().to_string()),
                                    text,
                                );
                            }
                        }
                    });
                ui.end_row();
            });
        let Some(col) = col else {
            ui.label(
                RichText::new("Create or import a collection to load test it.")
                    .color(c.text_secondary),
            );
            return Vec::new();
        };
        let requests = scenario_requests(col, cfg.item_id.as_deref());
        ui.label(
            RichText::new(format!(
                "Each iteration sends {} request{} in order:",
                requests.len(),
                if requests.len() == 1 { "" } else { "s" }
            ))
            .small()
            .color(c.text_secondary),
        );
        for (n, (_, name, method)) in requests.iter().enumerate().take(8) {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!("{:>2}.", n + 1))
                        .small()
                        .monospace()
                        .color(c.text_secondary),
                );
                method_label(ui, *method, c, 38.0);
                ui.add(egui::Label::new(RichText::new(name).color(c.text)).truncate());
            });
        }
        if requests.len() > 8 {
            ui.label(
                RichText::new(format!("… and {} more", requests.len() - 8))
                    .small()
                    .color(c.text_secondary),
            );
        }
        requests
            .into_iter()
            .map(|(id, name, _)| (id, name))
            .collect()
    }

    fn profile_section(&self, ui: &mut Ui, cfg: &mut PerfConfig, c: &Colors) {
        section(ui, "Load profile", c);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            // Share the row by label width, measured before any is added.
            let font = egui::TextStyle::Button.resolve(ui.style());
            let natural = ProfileKind::ALL.map(|k| text_w(ui, k.label(), &font) + 12.0);
            let extra =
                ((ui.available_width() - natural.iter().sum::<f32>()) / 3.0).clamp(0.0, 40.0);
            for (k, w) in ProfileKind::ALL.into_iter().zip(natural) {
                let w = (w + extra).floor();
                let on = cfg.kind == k;
                let b = egui::Button::new(RichText::new(k.label()).color(if on {
                    c.on_accent
                } else {
                    c.text
                }))
                .fill(if on { c.accent } else { c.input })
                .stroke(Stroke::new(1.0, c.border))
                .corner_radius(0.0);
                if ui.add_sized(Vec2::new(w, 26.0), b).clicked() {
                    cfg.kind = k;
                }
            }
        });
        ui.label(
            RichText::new(cfg.kind.hint())
                .small()
                .color(c.text_secondary),
        );
        egui::Grid::new("perf_profile")
            .num_columns(2)
            .spacing([12.0, 6.0])
            .show(ui, |ui| match cfg.kind {
                ProfileKind::Constant => {
                    ui.label("Virtual users");
                    ui.add(
                        egui::DragValue::new(&mut cfg.vus)
                            .range(1..=5000)
                            .speed(0.2),
                    );
                    ui.end_row();
                    ui.label("Duration");
                    secs_edit(ui, &mut cfg.duration_ms, c);
                    ui.end_row();
                }
                ProfileKind::Iterations => {
                    ui.label("Virtual users");
                    ui.add(
                        egui::DragValue::new(&mut cfg.vus)
                            .range(1..=5000)
                            .speed(0.2),
                    );
                    ui.end_row();
                    ui.label("Iterations");
                    ui.add(
                        egui::DragValue::new(&mut cfg.iterations)
                            .range(1..=10_000_000)
                            .speed(1.0),
                    );
                    ui.end_row();
                }
                ProfileKind::Ramping => {
                    ui.label("Start VUs");
                    ui.add(
                        egui::DragValue::new(&mut cfg.start_vus)
                            .range(0..=5000)
                            .speed(0.2),
                    );
                    ui.end_row();
                }
            });
        if cfg.kind == ProfileKind::Ramping {
            let mut remove = None;
            egui::Grid::new("perf_stages")
                .num_columns(4)
                .spacing([8.0, 4.0])
                .show(ui, |ui| {
                    ui.label(RichText::new("Stage").small().color(c.text_secondary));
                    ui.label(RichText::new("Duration").small().color(c.text_secondary));
                    ui.label(RichText::new("Target VUs").small().color(c.text_secondary));
                    ui.label("");
                    ui.end_row();
                    for (n, s) in cfg.stages.iter_mut().enumerate() {
                        ui.label(format!("{}", n + 1));
                        secs_edit(ui, &mut s.duration_ms, c);
                        ui.add(
                            egui::DragValue::new(&mut s.target)
                                .range(0..=5000)
                                .speed(0.2),
                        );
                        if ui
                            .small_button(icon::TRASH)
                            .on_hover_text("Remove stage")
                            .clicked()
                        {
                            remove = Some(n);
                        }
                        ui.end_row();
                    }
                });
            if let Some(n) = remove {
                cfg.stages.remove(n);
            }
            if ui.small_button("+ Add stage").clicked() {
                let target = cfg.stages.last().map(|s| s.target).unwrap_or(10);
                cfg.stages.push(Stage {
                    duration_ms: 10_000,
                    target,
                });
            }
        }
        // Shape of the profile, like Postman's load profile preview.
        let profile = cfg.profile();
        let total = profile.duration().map(|d| d.as_secs_f64());
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 84.0), Sense::hover());
        let p = ui.painter_at(rect);
        p.rect_filled(rect, 4.0, c.input);
        p.rect_stroke(
            rect,
            4.0,
            Stroke::new(1.0, c.border),
            egui::StrokeKind::Inside,
        );
        let plot = Rect::from_min_max(
            rect.left_top() + vec2(8.0, 22.0),
            rect.right_bottom() - vec2(8.0, 6.0),
        );
        let max = profile.max_vus().max(1) as f64;
        let pts: Vec<Pos2> = match total {
            Some(t) if t > 0.0 => (0..=120)
                .map(|k| {
                    let x = t * k as f64 / 120.0;
                    let v = profile.vus_at(std::time::Duration::from_secs_f64(x)) as f64;
                    pos2(
                        plot.left() + plot.width() * (k as f32 / 120.0),
                        plot.bottom() - plot.height() * (v / max) as f32,
                    )
                })
                .collect(),
            _ => vec![
                pos2(plot.left(), plot.top()),
                pos2(plot.right(), plot.top()),
            ],
        };
        for w in pts.windows(2) {
            let quad = vec![
                w[0],
                w[1],
                pos2(w[1].x, plot.bottom()),
                pos2(w[0].x, plot.bottom()),
            ];
            p.add(egui::Shape::convex_polygon(
                quad,
                series(c, 0).gamma_multiply(0.18),
                Stroke::NONE,
            ));
        }
        p.add(egui::Shape::line(pts, Stroke::new(2.0, series(c, 0))));
        let caption = match total {
            Some(t) => format!(
                "max {} VUs · {}",
                profile.max_vus(),
                format_duration_ms((t * 1000.0) as u64)
            ),
            None => format!("{} VUs · {} iterations", cfg.vus, cfg.iterations),
        };
        p.text(
            rect.left_top() + vec2(8.0, 5.0),
            Align2::LEFT_TOP,
            "VUs over time",
            FontId::proportional(10.5),
            c.text_secondary,
        );
        p.text(
            rect.right_top() + vec2(-8.0, 5.0),
            Align2::RIGHT_TOP,
            caption,
            FontId::proportional(10.5),
            c.text_secondary,
        );
    }

    // ------------------------------------------------------------ results

    fn perf_results(&mut self, ui: &mut Ui, i: usize) {
        let c = self.colors();
        let Some(p) = self.tabs[i].perf() else { return };
        let running = p.run.as_ref();
        let summary: Option<&LoadSummary> = match running {
            Some(r) => r.live.as_ref(),
            None => p.result.as_deref(),
        };
        let Some(s) = summary else {
            if running.is_some() {
                ui.centered_and_justified(|ui| {
                    ui.label(RichText::new("Starting virtual users…").color(c.text_secondary))
                });
            } else {
                empty_state(ui, &c);
            }
            return;
        };
        let s = s.clone();
        let live = running.map(|r| {
            (
                r.live_vus,
                r.ctl.elapsed().as_secs_f64(),
                r.planned_secs,
                r.planned_iterations,
                r.ctl.is_stopped(),
            )
        });
        let mut view = p.view;

        // Header: status, scenario, time, export.
        ui.horizontal(|ui| {
            let label = if live.is_some() {
                "running"
            } else {
                s.status_label()
            };
            pill(ui, &label.to_uppercase(), status_color(label, &c));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if live.is_none() {
                    ui.menu_button(format!("Export {}", icon::CARET_DOWN), |ui| {
                        if ui
                            .button("HTML report…")
                            .on_hover_text("Save a self-contained HTML report")
                            .clicked()
                        {
                            self.actions.push(Action::ExportLoad { tab: i, html: true });
                        }
                        if ui.button("JSON summary…").clicked() {
                            self.actions.push(Action::ExportLoad {
                                tab: i,
                                html: false,
                            });
                        }
                    });
                }
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    let when = s
                        .started_at
                        .with_timezone(&chrono::Local)
                        .format("%b %-d, %H:%M:%S")
                        .to_string();
                    ui.add(
                        egui::Label::new(
                            RichText::new(&s.scenario).strong().size(15.0).color(c.text),
                        )
                        .truncate(),
                    )
                    .on_hover_text(format!("{} · {when}", s.scenario));
                    ui.add(
                        egui::Label::new(RichText::new(when).small().color(c.text_secondary))
                            .truncate(),
                    );
                });
            });
        });
        ui.label(
            RichText::new(s.options.profile.describe())
                .small()
                .color(c.text_secondary),
        );
        if let Some((_, elapsed, planned, iters, stopping)) = live {
            let (frac, text) = match (planned, iters) {
                (Some(t), _) if t > 0.0 => (
                    (elapsed / t).min(1.0),
                    format!("{:.0}s / {:.0}s", elapsed, t),
                ),
                (_, Some(n)) if n > 0 => (
                    (s.iterations as f64 / n as f64).min(1.0),
                    format!("{} / {} iterations · {:.0}s", s.iterations, n, elapsed),
                ),
                _ => (0.0, format!("{elapsed:.0}s")),
            };
            let text = if stopping {
                format!("Stopping… {text}")
            } else {
                text
            };
            ui.add(
                egui::ProgressBar::new(frac as f32)
                    .desired_height(6.0)
                    .fill(series(&c, 0)),
            );
            ui.label(RichText::new(text).small().color(c.text_secondary));
        } else if let Some(e) = &s.error {
            ui.label(RichText::new(format!("{} {e}", icon::WARNING)).color(c.error));
        }
        for w in &s.warnings {
            ui.label(
                RichText::new(format!("{} {w}", icon::WARNING))
                    .small()
                    .color(c.warning),
            );
        }
        ui.add_space(6.0);
        metric_cards(ui, &s, live.map(|l| l.0), &c);
        ui.add_space(8.0);

        if live.is_none() {
            let items = [
                (ResultView::Overview, "Overview".to_string()),
                (
                    ResultView::Requests,
                    format!("Requests ({})", s.steps.len()),
                ),
                (
                    ResultView::Checks,
                    format!("Checks & thresholds ({})", s.thresholds.len()),
                ),
            ];
            sub_tabs(ui, &mut view, &items, &c);
            ui.add_space(6.0);
        }
        let x_max = live
            .and_then(|l| l.2)
            .unwrap_or(0.0)
            .max(s.series.last().map(|p| p.t).unwrap_or(0.0))
            .max(1.0);
        egui::ScrollArea::vertical()
            .id_salt(("perf_results", self.tabs[i].id))
            .auto_shrink([false, false])
            .show(ui, |ui| match view {
                ResultView::Overview => {
                    charts(ui, &s, x_max, &c);
                    if live.is_none() {
                        ui.add_space(10.0);
                        summary_table(ui, &s, &c);
                        ui.add_space(10.0);
                        thresholds_table(ui, &s, &c);
                    } else {
                        ui.add_space(10.0);
                        requests_table(ui, &s, &c);
                    }
                }
                ResultView::Requests => requests_table(ui, &s, &c),
                ResultView::Checks => {
                    thresholds_table(ui, &s, &c);
                    ui.add_space(12.0);
                    checks_table(ui, &s, &c);
                }
            });
        if let Some(p) = self.tabs[i].perf_mut() {
            p.view = view;
        }
    }
}

// ---------------------------------------------------------------- pieces

fn scenario_requests(col: &Collection, item_id: Option<&str>) -> Vec<(String, String, Method)> {
    rustman_core::load::Scenario::from_collection(col, item_id)
        .map(|s| {
            s.requests
                .into_iter()
                .map(|r| (r.id.clone(), r.display_name().to_string(), r.method))
                .collect()
        })
        .unwrap_or_default()
}

fn section(ui: &mut Ui, title: &str, c: &Colors) {
    ui.add_space(8.0);
    ui.label(
        RichText::new(title.to_uppercase())
            .small()
            .strong()
            .color(c.text_secondary),
    );
    let r = ui.available_rect_before_wrap();
    ui.painter().line_segment(
        [pos2(r.left(), r.top()), pos2(r.right(), r.top())],
        Stroke::new(1.0, c.border),
    );
    ui.add_space(4.0);
}

/// Seconds editor for a millisecond value, with a human-readable echo.
fn secs_edit(ui: &mut Ui, ms: &mut u64, c: &Colors) {
    ui.horizontal(|ui| {
        let mut secs = *ms as f64 / 1000.0;
        if ui
            .add(
                egui::DragValue::new(&mut secs)
                    .range(1.0..=86_400.0)
                    .speed(1.0)
                    .max_decimals(1)
                    .suffix(" s"),
            )
            .changed()
        {
            *ms = (secs * 1000.0).round() as u64;
        }
        if *ms >= 60_000 {
            ui.label(
                RichText::new(format_duration_ms(*ms))
                    .small()
                    .color(c.text_secondary),
            );
        }
    });
}

fn checks_section(
    ui: &mut Ui,
    checks: &mut Vec<CheckRule>,
    requests: &[(String, String)],
    c: &Colors,
) {
    section(ui, "Checks", c);
    ui.label(
        RichText::new("Assertions on every response, counted as passed or failed.")
            .small()
            .color(c.text_secondary),
    );
    let mut remove = None;
    for (n, rule) in checks.iter_mut().enumerate() {
        Frame::new()
            .fill(c.input)
            .stroke(Stroke::new(1.0, c.border))
            .corner_radius(4.0)
            .inner_margin(Margin::same(6))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let mut kind = check_kind_index(&rule.check);
                    egui::ComboBox::from_id_salt(("check_kind", n))
                        .width(150.0)
                        .selected_text(CHECK_KINDS[kind].0)
                        .show_ui(ui, |ui| {
                            for (k, (label, _)) in CHECK_KINDS.iter().enumerate() {
                                ui.selectable_value(&mut kind, k, *label);
                            }
                        });
                    if kind != check_kind_index(&rule.check) {
                        rule.check = (CHECK_KINDS[kind].1)();
                    }
                    match &mut rule.check {
                        Check::StatusEquals { status } => {
                            ui.add(egui::DragValue::new(status).range(100..=599));
                        }
                        Check::StatusInRange { min, max } => {
                            ui.add(egui::DragValue::new(min).range(100..=599));
                            ui.label("–");
                            ui.add(egui::DragValue::new(max).range(100..=599));
                        }
                        Check::BodyContains { text } => {
                            ui.add(
                                egui::TextEdit::singleline(text)
                                    .hint_text("text")
                                    .desired_width(110.0),
                            );
                        }
                        Check::ResponseTimeBelow { ms } => {
                            ui.add(
                                egui::DragValue::new(ms)
                                    .range(1..=600_000)
                                    .speed(5.0)
                                    .suffix(" ms"),
                            );
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .small_button(icon::TRASH)
                            .on_hover_text("Remove check")
                            .clicked()
                        {
                            remove = Some(n);
                        }
                    });
                });
                ui.horizontal(|ui| {
                    ui.label(RichText::new("applies to").small().color(c.text_secondary));
                    let current = match &rule.request_id {
                        None => "All requests".to_string(),
                        Some(id) => requests
                            .iter()
                            .find(|(r, _)| r == id)
                            .map(|(_, n)| n.clone())
                            .unwrap_or_else(|| "(not in scenario)".into()),
                    };
                    egui::ComboBox::from_id_salt(("check_target", n))
                        .width(ui.available_width() - 8.0)
                        .selected_text(current)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut rule.request_id, None, "All requests");
                            for (id, name) in requests {
                                ui.selectable_value(&mut rule.request_id, Some(id.clone()), name);
                            }
                        });
                });
            });
    }
    if let Some(n) = remove {
        checks.remove(n);
    }
    if ui.small_button("+ Add check").clicked() {
        checks.push(CheckRule {
            request_id: None,
            check: Check::StatusEquals { status: 200 },
        });
    }
}

fn thresholds_section(ui: &mut Ui, thresholds: &mut Vec<Threshold>, c: &Colors) {
    section(ui, "Thresholds", c);
    ui.label(
        RichText::new("Pass/fail criteria for the whole run.")
            .small()
            .color(c.text_secondary),
    );
    let mut remove = None;
    for (n, t) in thresholds.iter_mut().enumerate() {
        ui.horizontal(|ui| {
            egui::ComboBox::from_id_salt(("th_metric", n))
                .width(150.0)
                .selected_text(t.metric.label())
                .show_ui(ui, |ui| {
                    for m in ThresholdMetric::ALL {
                        ui.selectable_value(&mut t.metric, m, m.label());
                    }
                });
            egui::ComboBox::from_id_salt(("th_op", n))
                .width(40.0)
                .selected_text(t.op.symbol())
                .show_ui(ui, |ui| {
                    for o in Comparison::ALL {
                        ui.selectable_value(&mut t.op, o, o.symbol());
                    }
                });
            ui.add(
                egui::DragValue::new(&mut t.value)
                    .range(0.0..=1e9)
                    .speed(1.0)
                    .max_decimals(2),
            );
            ui.label(RichText::new(t.metric.unit()).color(c.text_secondary));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .small_button(icon::TRASH)
                    .on_hover_text("Remove threshold")
                    .clicked()
                {
                    remove = Some(n);
                }
            });
        });
    }
    if let Some(n) = remove {
        thresholds.remove(n);
    }
    if ui.small_button("+ Add threshold").clicked() {
        thresholds.push(Threshold {
            metric: ThresholdMetric::DurationP95,
            op: Comparison::Lt,
            value: 500.0,
        });
    }
}

fn empty_state(ui: &mut Ui, c: &Colors) {
    ui.vertical_centered(|ui| {
        ui.add_space((ui.available_height() * 0.28).max(20.0));
        ui.label(RichText::new(icon::CHART_LINE_UP).size(42.0).color(c.text_secondary));
        ui.add_space(8.0);
        ui.label(RichText::new("Run a performance test").strong().size(17.0).color(c.text));
        ui.add_space(4.0);
        ui.label(
            RichText::new("Pick a collection, set the virtual users and duration, then press Run.\nLive throughput, response times and errors appear here.")
                .color(c.text_secondary),
        );
    });
}

fn pill(ui: &mut Ui, text: &str, color: Color32) {
    let g =
        ui.painter()
            .layout_no_wrap(text.to_string(), FontId::proportional(10.5), Color32::WHITE);
    let (rect, _) = ui.allocate_exact_size(g.size() + vec2(14.0, 6.0), Sense::hover());
    ui.painter().rect_filled(rect, 9.0, color);
    ui.painter()
        .galley(rect.center() - g.size() / 2.0, g, Color32::WHITE);
}

fn metric_cards(ui: &mut Ui, s: &LoadSummary, live_vus: Option<u32>, c: &Colors) {
    let vus = match live_vus {
        Some(v) => (v.to_string(), format!("max {}", s.vus_max)),
        None => (s.vus_max.to_string(), "max".to_string()),
    };
    let err_color = if s.failed > 0 { c.error } else { c.text };
    let cards: [(&str, String, String, Color32); 6] = [
        ("Virtual users", vus.0, vus.1, c.text),
        (
            "Requests",
            s.requests.to_string(),
            format!("{} iterations", s.iterations),
            c.text,
        ),
        (
            "Throughput",
            format!("{:.1}", s.rps),
            "requests/s".into(),
            c.text,
        ),
        (
            "Avg response",
            fmt_ms(s.duration.avg),
            format!("med {}", fmt_ms(s.duration.med)),
            c.text,
        ),
        (
            "p95 response",
            fmt_ms(s.duration.p95),
            format!("p99 {}", fmt_ms(s.duration.p99)),
            c.text,
        ),
        (
            "Error rate",
            format!("{}%", fmt_num(s.error_rate)),
            format!("{} failed", s.failed),
            err_color,
        ),
    ];
    let gap = 8.0;
    let avail = ui.available_width();
    // Six in a row when they fit, otherwise two rows of three (or three of two).
    let per_row = [6usize, 3, 2]
        .into_iter()
        .find(|n| (avail - gap * (*n as f32 - 1.0)) / *n as f32 >= 100.0)
        .unwrap_or(2);
    let w = ((avail - gap * (per_row as f32 - 1.0)) / per_row as f32)
        .floor()
        .max(80.0);
    let mut cards = cards.into_iter().peekable();
    while cards.peek().is_some() {
        let row: Vec<_> = cards.by_ref().take(per_row).collect();
        metric_card_row(ui, row, w, gap, c);
        ui.add_space(gap);
    }
}

fn metric_card_row(
    ui: &mut Ui,
    row: Vec<(&str, String, String, Color32)>,
    w: f32,
    gap: f32,
    c: &Colors,
) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        for (title, value, sub, color) in row {
            ui.allocate_ui_with_layout(
                vec2(w, 74.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    Frame::new()
                        .fill(c.surface)
                        .stroke(Stroke::new(1.0, c.border))
                        .corner_radius(6.0)
                        .inner_margin(Margin::symmetric(10, 8))
                        .show(ui, |ui| {
                            ui.set_width(w - 20.0);
                            ui.spacing_mut().item_spacing.y = 2.0;
                            ui.add(
                                egui::Label::new(
                                    RichText::new(title).small().color(c.text_secondary),
                                )
                                .truncate(),
                            );
                            ui.add(
                                egui::Label::new(
                                    RichText::new(value).size(19.0).strong().color(color),
                                )
                                .truncate(),
                            );
                            ui.add(
                                egui::Label::new(
                                    RichText::new(sub).small().color(c.text_secondary),
                                )
                                .truncate(),
                            );
                        });
                },
            );
        }
    });
}

/// Four single-axis charts in a 2×2 grid (narrow windows stack them).
fn charts(ui: &mut Ui, s: &LoadSummary, x_max: f64, c: &Colors) {
    let defs: [(&str, &str, Vec<Line>); 4] = [
        (
            "Virtual users",
            "",
            vec![Line {
                label: "VUs",
                color: series(c, 0),
                value: |p| p.vus as f64,
            }],
        ),
        (
            "Requests per second",
            "/s",
            vec![Line {
                label: "req/s",
                color: series(c, 0),
                value: |p| p.rps,
            }],
        ),
        (
            "Response time",
            "ms",
            vec![
                Line {
                    label: "p50",
                    color: series(c, 0),
                    value: |p| p.p50,
                },
                Line {
                    label: "p95",
                    color: series(c, 1),
                    value: |p| p.p95,
                },
            ],
        ),
        (
            "Error rate",
            "%",
            vec![Line {
                label: "errors",
                color: c.error,
                value: |p| p.error_rate,
            }],
        ),
    ];
    let gap = 10.0;
    let cols = if ui.available_width() > 600.0 { 2 } else { 1 };
    let w = (ui.available_width() - gap * (cols as f32 - 1.0)) / cols as f32;
    let mut it = defs.into_iter();
    loop {
        let row: Vec<_> = it.by_ref().take(cols).collect();
        if row.is_empty() {
            break;
        }
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for (title, unit, lines) in row {
                line_chart(ui, title, unit, &s.series, &lines, x_max, vec2(w, 160.0), c);
            }
        });
        ui.add_space(gap);
    }
}

fn axis_label(v: f64, unit: &str) -> String {
    let n = if v >= 1000.0 {
        trim(format!("{:.1}", v / 1000.0)) + "k"
    } else if v >= 10.0 || v == 0.0 {
        format!("{v:.0}")
    } else {
        trim(format!("{v:.2}"))
    };
    if unit == "%" { format!("{n}%") } else { n }
}

/// Shortens a label to `max` characters with an ellipsis.
fn short(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        s.chars().take(max - 1).collect::<String>() + "…"
    }
}

fn trim(s: String) -> String {
    if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        s
    }
}

/// Rounds a maximum up to 1, 2 or 5 × 10^n so grid lines land on round values.
fn nice_max(v: f64) -> f64 {
    if v <= 0.0 {
        return 1.0;
    }
    let e = 10f64.powf(v.log10().floor());
    for m in [1.0, 2.0, 2.5, 5.0, 10.0] {
        if v <= m * e {
            return m * e;
        }
    }
    10.0 * e
}

#[allow(clippy::too_many_arguments)]
fn line_chart(
    ui: &mut Ui,
    title: &str,
    unit: &str,
    pts: &[TimePoint],
    lines: &[Line],
    x_max: f64,
    size: Vec2,
    c: &Colors,
) {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::hover());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 6.0, c.surface);
    p.rect_stroke(
        rect,
        6.0,
        Stroke::new(1.0, c.border),
        egui::StrokeKind::Inside,
    );
    p.text(
        rect.left_top() + vec2(12.0, 10.0),
        Align2::LEFT_TOP,
        title,
        FontId::proportional(12.5),
        c.text,
    );
    // Legend for two or more series.
    if lines.len() > 1 {
        let mut x = rect.right() - 12.0;
        for l in lines.iter().rev() {
            let g = p.layout_no_wrap(
                l.label.to_string(),
                FontId::proportional(11.0),
                c.text_secondary,
            );
            x -= g.size().x;
            p.galley(pos2(x, rect.top() + 11.0), g, c.text_secondary);
            x -= 14.0;
            p.line_segment(
                [
                    pos2(x, rect.top() + 18.0),
                    pos2(x + 10.0, rect.top() + 18.0),
                ],
                Stroke::new(2.0, l.color),
            );
            x -= 10.0;
        }
    }
    let plot = Rect::from_min_max(
        rect.left_top() + vec2(46.0, 34.0),
        rect.right_bottom() - vec2(14.0, 24.0),
    );
    // Four grid steps of a round size.
    let y_max = 4.0
        * nice_max(
            pts.iter()
                .flat_map(|pt| lines.iter().map(move |l| (l.value)(pt)))
                .fold(0.0, f64::max)
                / 4.0,
        );
    let grid = c.border.gamma_multiply(0.7);
    for k in 0..=4 {
        let y = plot.bottom() - plot.height() * k as f32 / 4.0;
        p.line_segment(
            [pos2(plot.left(), y), pos2(plot.right(), y)],
            Stroke::new(if k == 0 { 1.0 } else { 0.5 }, grid),
        );
        p.text(
            pos2(plot.left() - 6.0, y),
            Align2::RIGHT_CENTER,
            axis_label(y_max * k as f64 / 4.0, unit),
            FontId::proportional(10.0),
            c.text_secondary,
        );
    }
    // Time ticks on a round step (1, 2, 5, 10, 15, 30 s, minutes…).
    let step = [
        1.0, 2.0, 5.0, 10.0, 15.0, 30.0, 60.0, 120.0, 300.0, 600.0, 900.0, 1800.0, 3600.0,
    ]
    .into_iter()
    .find(|s| x_max / s <= 6.0)
    .unwrap_or(7200.0);
    let mut t = 0.0;
    while t <= x_max + 1e-9 {
        let x = plot.left() + plot.width() * (t / x_max) as f32;
        let label = if step >= 60.0 {
            format!("{}m", t / 60.0)
        } else {
            format!("{t:.0}s")
        };
        p.text(
            pos2(x, plot.bottom() + 5.0),
            Align2::CENTER_TOP,
            label,
            FontId::proportional(10.0),
            c.text_secondary,
        );
        t += step;
    }
    let to_screen = |t: f64, v: f64| {
        pos2(
            plot.left() + plot.width() * (t / x_max) as f32,
            plot.bottom() - plot.height() * (v / y_max) as f32,
        )
    };
    if pts.is_empty() {
        p.text(
            plot.center(),
            Align2::CENTER_CENTER,
            "Collecting data…",
            FontId::proportional(11.0),
            c.text_secondary,
        );
        return;
    }
    for l in lines {
        // One point per one-second bucket, plotted at the bucket's end.
        let mut line: Vec<Pos2> = Vec::with_capacity(pts.len() + 1);
        for pt in pts {
            line.push(to_screen(pt.t, (l.value)(pt)));
        }
        if line.len() == 1 {
            p.circle_filled(line[0], 3.0, l.color);
        } else {
            p.add(egui::Shape::line(line, Stroke::new(2.0, l.color)));
        }
    }
    // Crosshair and tooltip at the nearest bucket.
    if let Some(hover) = resp.hover_pos().filter(|h| plot.expand(4.0).contains(*h)) {
        let t = (hover.x - plot.left()) as f64 / plot.width() as f64 * x_max;
        if let Some(pt) = pts
            .iter()
            .min_by(|a, b| (a.t - t).abs().total_cmp(&(b.t - t).abs()))
        {
            let x = to_screen(pt.t, 0.0).x;
            p.line_segment(
                [pos2(x, plot.top()), pos2(x, plot.bottom())],
                Stroke::new(1.0, c.text_secondary),
            );
            for l in lines {
                p.circle(
                    to_screen(pt.t, (l.value)(pt)),
                    4.0,
                    l.color,
                    Stroke::new(2.0, c.surface),
                );
            }
            resp.on_hover_ui_at_pointer(|ui| {
                ui.label(RichText::new(format!("{:.0}s", pt.t)).strong());
                for l in lines {
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
                        ui.painter().rect_filled(r, 2.0, l.color);
                        let v = (l.value)(pt);
                        let text = match unit {
                            "ms" => fmt_ms(v),
                            "%" => format!("{}%", fmt_num(v)),
                            _ => fmt_num(v),
                        };
                        ui.label(format!("{} {text}", l.label));
                    });
                }
            });
        }
    }
}

/// Pass-rate bar: green when every check passed, red otherwise, with the rate beside it.
fn rate_bar(ui: &mut Ui, rate: f32, bar_w: f32, c: &Colors) {
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(bar_w, 8.0), Sense::hover());
        let p = ui.painter();
        p.rect_filled(r, 4.0, c.input);
        let fill = if rate >= 1.0 { c.success } else { c.error };
        p.rect_filled(
            Rect::from_min_size(r.min, vec2(r.width() * rate.clamp(0.0, 1.0), r.height())),
            4.0,
            fill,
        );
        ui.label(
            RichText::new(format!("{:.1}%", rate * 100.0))
                .monospace()
                .color(c.text),
        );
    });
}

/// Width of `text` laid out on one line.
fn text_w(ui: &Ui, text: &str, font: &FontId) -> f32 {
    ui.painter()
        .layout_no_wrap(text.to_owned(), font.clone(), Color32::WHITE)
        .size()
        .x
}

/// A fixed-width grid cell with its text right-aligned (numbers line up).
fn num_cell(ui: &mut Ui, w: f32, text: RichText) {
    let h = ui.spacing().interact_size.y;
    ui.allocate_ui_with_layout(
        vec2(w, h),
        egui::Layout::right_to_left(egui::Align::Center),
        |ui| {
            ui.label(text);
        },
    );
}

/// Fixed-width left-aligned grid cell.
/// Fixed-width left-aligned grid cell; text that does not fit ends in "…".
fn text_cell(ui: &mut Ui, w: f32, text: RichText) -> egui::Response {
    let h = ui.spacing().interact_size.y;
    ui.allocate_ui_with_layout(
        vec2(w, h),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| ui.add(egui::Label::new(text).truncate()),
    )
    .inner
}

/// Shrinks the `flex` columns (proportionally, not below `min`) so that the
/// whole row fits `avail`; other columns keep their natural width.
fn fit_columns(widths: &mut [f32], flex: &[usize], gap: f32, avail: f32, min: f32) {
    let total: f32 = widths.iter().map(|w| w + gap).sum();
    let flex_total: f32 = flex.iter().map(|k| widths[*k]).sum();
    if total <= avail || flex_total <= 0.0 {
        return;
    }
    let room = (flex_total - (total - avail)).max(0.0);
    for k in flex {
        widths[*k] = (widths[*k] * room / flex_total).max(min).floor();
    }
}

const COL_GAP: f32 = 14.0;

fn card(ui: &mut Ui, title: &str, c: &Colors, body: impl FnOnce(&mut Ui, f32)) {
    Frame::new()
        .fill(c.surface)
        .stroke(Stroke::new(1.0, c.border))
        .corner_radius(6.0)
        .inner_margin(Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(title).strong().color(c.text));
            ui.add_space(4.0);
            let width = ui.available_width();
            // Tables pick a layout that fits `width`; anything still wider
            // scrolls sideways instead of spilling out of the card.
            egui::ScrollArea::horizontal()
                .id_salt(("perf_card", title))
                .show(ui, |ui| body(ui, width));
        });
}

/// The k6-style metrics block. Wide panes get k6's one-row-per-metric
/// table; narrow ones get it transposed so no column is cut off.
fn summary_table(ui: &mut Ui, s: &LoadSummary, c: &Colors) {
    card(ui, "Summary", c, |ui, width| {
        let mono = egui::TextStyle::Monospace.resolve(ui.style());
        let small = egui::TextStyle::Small.resolve(ui.style());
        let body = egui::TextStyle::Body.resolve(ui.style());
        let stats = [
            ("http_req_duration", &s.duration),
            ("http_req_waiting", &s.ttfb),
            ("iteration_duration", &s.iteration_duration),
        ];
        let heads = ["avg", "min", "med", "p(90)", "p(95)", "p(99)", "max"];
        let vals = |st: &LatencyStats| {
            [st.avg, st.min, st.med, st.p90, st.p95, st.p99, st.max].map(fmt_ms)
        };
        let val_w = stats
            .iter()
            .flat_map(|(_, st)| vals(st))
            .map(|v| text_w(ui, &v, &mono))
            .fold(0.0, f32::max);
        let name_w = stats
            .iter()
            .map(|(n, _)| text_w(ui, n, &mono))
            .fold(0.0, f32::max);
        let wide_need = name_w + 7.0 * (val_w + COL_GAP);
        egui::Grid::new("perf_latency")
            .min_col_width(0.0)
            .spacing([COL_GAP, 6.0])
            .striped(true)
            .show(ui, |ui| {
                if wide_need <= width {
                    text_cell(
                        ui,
                        name_w,
                        RichText::new("metric")
                            .small()
                            .strong()
                            .color(c.text_secondary),
                    );
                    for h in heads {
                        num_cell(
                            ui,
                            val_w,
                            RichText::new(h).small().strong().color(c.text_secondary),
                        );
                    }
                    ui.end_row();
                    for (name, st) in stats {
                        text_cell(ui, name_w, RichText::new(name).monospace().color(c.text));
                        for v in vals(st) {
                            num_cell(ui, val_w, RichText::new(v).monospace().color(c.text));
                        }
                        ui.end_row();
                    }
                } else {
                    let col_w = stats
                        .iter()
                        .map(|(n, _)| text_w(ui, n, &small))
                        .fold(val_w, f32::max);
                    let label_w = heads
                        .iter()
                        .map(|h| text_w(ui, h, &body))
                        .fold(0.0, f32::max);
                    ui.label("");
                    for (name, _) in stats {
                        num_cell(
                            ui,
                            col_w,
                            RichText::new(name).small().strong().color(c.text_secondary),
                        );
                    }
                    ui.end_row();
                    let cols = stats.map(|(_, st)| vals(st));
                    for (r, h) in heads.iter().enumerate() {
                        text_cell(ui, label_w, RichText::new(*h).color(c.text_secondary));
                        for col in &cols {
                            num_cell(ui, col_w, RichText::new(&col[r]).monospace().color(c.text));
                        }
                        ui.end_row();
                    }
                }
            });
        ui.add_space(8.0);
        let totals = [
            ("http_reqs", format!("{}  ({:.2}/s)", s.requests, s.rps)),
            (
                "iterations",
                format!("{}  ({:.2}/s)", s.iterations, s.iterations_per_sec),
            ),
            (
                "http_req_failed",
                format!(
                    "{}%  ({} of {})",
                    fmt_num(s.error_rate),
                    s.failed,
                    s.requests
                ),
            ),
            (
                "checks",
                format!(
                    "{}%  ({} passed / {} failed)",
                    fmt_num(s.checks_rate()),
                    s.checks_passed,
                    s.checks_failed
                ),
            ),
            ("data_sent", fmt_bytes(s.data_sent)),
            ("data_received", fmt_bytes(s.data_received)),
            ("vus_max", s.vus_max.to_string()),
            ("duration", format!("{:.1}s", s.duration_secs)),
        ];
        let key_w = totals
            .iter()
            .map(|(k, _)| text_w(ui, k, &body))
            .fold(0.0, f32::max);
        let v_w = totals
            .iter()
            .map(|(_, v)| text_w(ui, v, &mono))
            .fold(0.0, f32::max);
        let pairs_per_row = if 2.0 * (key_w + v_w) + 3.0 * 22.0 <= width {
            2
        } else {
            1
        };
        egui::Grid::new("perf_totals")
            .min_col_width(0.0)
            .spacing([22.0, 6.0])
            .show(ui, |ui| {
                for (n, (k, v)) in totals.into_iter().enumerate() {
                    text_cell(ui, key_w, RichText::new(k).color(c.text_secondary));
                    text_cell(ui, v_w, RichText::new(v).monospace().color(c.text));
                    if n % pairs_per_row == pairs_per_row - 1 {
                        ui.end_row();
                    }
                }
            });
    });
}

fn thresholds_table(ui: &mut Ui, s: &LoadSummary, c: &Colors) {
    card(ui, "Thresholds", c, |ui, width| {
        if s.thresholds.is_empty() {
            ui.label(RichText::new("No thresholds were set for this run.").color(c.text_secondary));
            return;
        }
        let mono = egui::TextStyle::Monospace.resolve(ui.style());
        let body = egui::TextStyle::Body.resolve(ui.style());
        let small = egui::TextStyle::Small.resolve(ui.style());
        let actual = |t: &rustman_core::load::ThresholdResult| {
            let unit = t.threshold.metric.unit();
            match unit {
                "ms" => fmt_ms(t.actual),
                "%" => format!("{}%", fmt_num(t.actual)),
                _ => format!("{}{unit}", fmt_num(t.actual)),
            }
        };
        let mut w = [
            14.0,
            text_w(ui, "threshold", &small),
            text_w(ui, "actual", &small),
            text_w(ui, "result", &small),
        ];
        for t in &s.thresholds {
            w[1] = w[1].max(text_w(ui, &t.label, &mono));
            w[2] = w[2].max(text_w(ui, &actual(t), &mono));
            w[3] = w[3].max(text_w(ui, "failed", &body).max(text_w(ui, "passed", &body)));
        }
        fit_columns(&mut w, &[1], COL_GAP, width, 80.0);
        egui::Grid::new("perf_thresholds")
            .min_col_width(0.0)
            .spacing([COL_GAP, 6.0])
            .show(ui, |ui| {
                ui.label("");
                text_cell(
                    ui,
                    w[1],
                    RichText::new("threshold")
                        .small()
                        .strong()
                        .color(c.text_secondary),
                );
                num_cell(
                    ui,
                    w[2],
                    RichText::new("actual")
                        .small()
                        .strong()
                        .color(c.text_secondary),
                );
                text_cell(
                    ui,
                    w[3],
                    RichText::new("result")
                        .small()
                        .strong()
                        .color(c.text_secondary),
                );
                ui.end_row();
                for t in &s.thresholds {
                    let col = if t.passed { c.success } else { c.error };
                    // Painted mark: the emoji font ignores text colour for ✔/✖.
                    let (r, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
                    let (p, k) = (ui.painter(), Stroke::new(2.0, col));
                    if t.passed {
                        p.line_segment(
                            [
                                r.left_center() + vec2(2.0, 0.0),
                                r.center_bottom() + vec2(-1.0, -3.0),
                            ],
                            k,
                        );
                        p.line_segment(
                            [
                                r.center_bottom() + vec2(-1.0, -3.0),
                                r.right_top() + vec2(-2.0, 3.0),
                            ],
                            k,
                        );
                    } else {
                        p.line_segment(
                            [
                                r.left_top() + vec2(3.0, 3.0),
                                r.right_bottom() - vec2(3.0, 3.0),
                            ],
                            k,
                        );
                        p.line_segment(
                            [
                                r.right_top() + vec2(-3.0, 3.0),
                                r.left_bottom() + vec2(3.0, -3.0),
                            ],
                            k,
                        );
                    }
                    text_cell(ui, w[1], RichText::new(&t.label).monospace().color(c.text))
                        .on_hover_text(&t.label);
                    num_cell(ui, w[2], RichText::new(actual(t)).monospace().color(c.text));
                    text_cell(
                        ui,
                        w[3],
                        RichText::new(if t.passed { "passed" } else { "failed" }).color(col),
                    );
                    ui.end_row();
                }
            });
    });
}

fn requests_table(ui: &mut Ui, s: &LoadSummary, c: &Colors) {
    card(ui, "Requests", c, |ui, width| {
        const HEADS: [&str; 9] = [
            "request", "count", "failed", "req/s", "avg", "p(95)", "p(99)", "max", "statuses",
        ];
        let mono = egui::TextStyle::Monospace.resolve(ui.style());
        let small = egui::TextStyle::Small.resolve(ui.style());
        let body = egui::TextStyle::Body.resolve(ui.style());
        let rows: Vec<[String; 9]> = s
            .steps
            .iter()
            .map(|st| {
                let mut parts: Vec<String> = st
                    .statuses
                    .iter()
                    .map(|(code, n)| format!("{code}×{n}"))
                    .collect();
                parts.extend(st.errors.iter().map(|(e, n)| format!("{e}×{n}")));
                [
                    short(&st.name, 28),
                    st.requests.to_string(),
                    st.failed.to_string(),
                    format!("{:.1}", st.rps),
                    fmt_ms(st.duration.avg),
                    fmt_ms(st.duration.p95),
                    fmt_ms(st.duration.p99),
                    fmt_ms(st.duration.max),
                    parts.join("  "),
                ]
            })
            .collect();
        let mut widths = [0.0f32; 9];
        for (k, h) in HEADS.iter().enumerate() {
            widths[k] = text_w(ui, h, &small);
        }
        for r in &rows {
            widths[0] = widths[0].max(42.0 + text_w(ui, &r[0], &body));
            for k in 1..8 {
                widths[k] = widths[k].max(text_w(ui, &r[k], &mono));
            }
            widths[8] = widths[8].max(text_w(ui, &r[8], &small));
        }
        // Drop the least important columns until the table fits; statuses
        // stay available on the request name's tooltip.
        let mut show = [true; 9];
        let need = |show: &[bool; 9]| {
            (0..9)
                .filter(|k| show[*k])
                .map(|k| widths[k] + COL_GAP)
                .sum::<f32>()
        };
        for drop in [6, 3, 8, 7] {
            if need(&show) <= width {
                break;
            }
            show[drop] = false;
        }
        // Still too wide: the request name gives way (full name on hover).
        let over = need(&show) - width;
        if over > 0.0 {
            widths[0] = (widths[0] - over).max(42.0 + 60.0).floor();
        }
        egui::Grid::new("perf_steps")
            .min_col_width(0.0)
            .spacing([COL_GAP, 6.0])
            .striped(true)
            .show(ui, |ui| {
                for (k, h) in HEADS.iter().enumerate().filter(|(k, _)| show[*k]) {
                    let t = RichText::new(*h).small().strong().color(c.text_secondary);
                    if k == 0 || k == 8 {
                        text_cell(ui, widths[k], t);
                    } else {
                        num_cell(ui, widths[k], t)
                    }
                }
                ui.end_row();
                for (st, r) in s.steps.iter().zip(&rows) {
                    ui.allocate_ui_with_layout(
                        vec2(widths[0], ui.spacing().interact_size.y),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            let m = Method::ALL
                                .into_iter()
                                .find(|m| m.as_str() == st.method)
                                .unwrap_or(Method::Get);
                            method_label(ui, m, c, 38.0);
                            ui.add(egui::Label::new(RichText::new(&r[0]).color(c.text)).truncate())
                                .on_hover_text(format!("{}\n{}\n{}", st.name, st.url, r[8]));
                        },
                    );
                    for k in (1..8).filter(|k| show[*k]) {
                        let color = if k == 2 && st.failed > 0 {
                            c.error
                        } else {
                            c.text
                        };
                        num_cell(ui, widths[k], RichText::new(&r[k]).monospace().color(color));
                    }
                    if show[8] {
                        text_cell(
                            ui,
                            widths[8],
                            RichText::new(&r[8]).small().color(c.text_secondary),
                        );
                    }
                    ui.end_row();
                }
            });
    });
}

fn checks_table(ui: &mut Ui, s: &LoadSummary, c: &Colors) {
    card(ui, "Checks", c, |ui, width| {
        let any = s.steps.iter().any(|st| !st.checks.is_empty());
        if !any {
            ui.label(RichText::new("No checks were set for this run.").color(c.text_secondary));
            return;
        }
        let mono = egui::TextStyle::Monospace.resolve(ui.style());
        let body = egui::TextStyle::Body.resolve(ui.style());
        let small = egui::TextStyle::Small.resolve(ui.style());
        let heads = ["request", "check", "passed", "failed", "rate"];
        let mut w: Vec<f32> = heads.iter().map(|h| text_w(ui, h, &small)).collect();
        for st in &s.steps {
            for ck in &st.checks {
                w[0] = w[0].max(text_w(ui, &st.name, &body));
                w[1] = w[1].max(text_w(ui, &ck.label, &mono));
                w[2] = w[2].max(text_w(ui, &ck.passes.to_string(), &mono));
                w[3] = w[3].max(text_w(ui, &ck.fails.to_string(), &mono));
            }
        }
        let pct_w = text_w(ui, "100.0%", &mono) + ui.spacing().item_spacing.x;
        let bar_w = if w.iter().take(4).sum::<f32>() + 110.0 + pct_w + 5.0 * COL_GAP <= width {
            110.0
        } else {
            48.0
        };
        w[4] = bar_w + pct_w;
        fit_columns(&mut w, &[0, 1], COL_GAP, width, 60.0);
        egui::Grid::new("perf_checks")
            .min_col_width(0.0)
            .spacing([COL_GAP, 6.0])
            .striped(true)
            .show(ui, |ui| {
                for (k, h) in heads.iter().enumerate() {
                    let t = RichText::new(*h).small().strong().color(c.text_secondary);
                    if k == 2 || k == 3 {
                        num_cell(ui, w[k], t)
                    } else {
                        text_cell(ui, w[k], t);
                    }
                }
                ui.end_row();
                for st in &s.steps {
                    for ck in &st.checks {
                        text_cell(ui, w[0], RichText::new(&st.name).color(c.text))
                            .on_hover_text(&st.name);
                        text_cell(ui, w[1], RichText::new(&ck.label).monospace().color(c.text))
                            .on_hover_text(&ck.label);
                        num_cell(
                            ui,
                            w[2],
                            RichText::new(ck.passes.to_string())
                                .monospace()
                                .color(c.success),
                        );
                        num_cell(
                            ui,
                            w[3],
                            RichText::new(ck.fails.to_string())
                                .monospace()
                                .color(if ck.fails > 0 { c.error } else { c.text }),
                        );
                        let total = ck.passes + ck.fails;
                        let rate = if total == 0 {
                            0.0
                        } else {
                            ck.passes as f32 / total as f32
                        };
                        rate_bar(ui, rate, bar_w, c);
                        ui.end_row();
                    }
                }
            });
    });
}
