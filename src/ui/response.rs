//! Response pane: status line, Body (Pretty/Raw) and Headers.

use crate::app::{Action, RustmanApp};
use crate::fonts::icon;
use crate::tabs::{BodyView, RespView};
use crate::theme::status_color;
use crate::ui::highlight::{find_matches, json_job, mark_matches, plain_job};
use crate::ui::widgets::sub_tabs;
use egui::{RichText, Ui};
use rustman_core::http::format_size;

/// Bodies larger than this are shown truncated (copy still copies all).
const MAX_DISPLAY_BYTES: usize = 2 * 1024 * 1024;
/// Syntax colouring is skipped above this size to keep frames fast.
const MAX_HIGHLIGHT_BYTES: usize = 256 * 1024;

impl RustmanApp {
    pub fn response_pane(&mut self, ui: &mut Ui, idx: usize) {
        let c = self.colors();
        let tab_id = self.tabs[idx].id;
        let mut actions = Vec::new();
        let mut copy = None;
        let Some(t) = self.tabs[idx].request_mut() else {
            return;
        };

        if let Some(f) = &t.in_flight {
            ui.add_space(30.0);
            ui.vertical_centered(|ui| {
                ui.add(egui::Spinner::new().size(28.0).color(c.accent));
                ui.add_space(8.0);
                ui.label(
                    RichText::new(format!(
                        "Sending request… {:.1} s",
                        f.started.elapsed().as_secs_f32()
                    ))
                    .color(c.text_secondary),
                );
                ui.add_space(6.0);
                if ui.button("Cancel").clicked() {
                    actions.push(Action::Cancel(idx));
                }
            });
            self.actions.extend(actions);
            return;
        }
        let Some(view) = &t.response else {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Response").strong().color(c.text));
            });
            ui.add_space(30.0);
            ui.vertical_centered(|ui| {
                crate::ui::widgets::logo(ui, 40.0, c.border);
                ui.add_space(8.0);
                ui.label(
                    RichText::new("Enter the URL and click Send to get a response")
                        .color(c.text_secondary),
                );
            });
            return;
        };

        let resp = match &view.result {
            Err(e) => {
                ui.label(RichText::new("Response").strong().color(c.text));
                ui.add_space(20.0);
                ui.vertical_centered(|ui| {
                    ui.label(
                        RichText::new("Could not send request")
                            .strong()
                            .color(c.error),
                    );
                    ui.add_space(4.0);
                    ui.label(RichText::new(e).color(c.text_secondary));
                });
                return;
            }
            Ok(r) => r,
        };

        // Header row: sub-tabs on the left, status/time/size on the right.
        ui.horizontal(|ui| {
            let items = [
                (RespView::Body, "Body".to_string()),
                (
                    RespView::Headers,
                    format!("Headers ({})", resp.headers.len()),
                ),
            ];
            sub_tabs(ui, &mut t.resp_view, &items, &c);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let size_tip = format!(
                    "Headers: {}\nBody: {}",
                    format_size(resp.headers_size()),
                    format_size(resp.body_size())
                );
                ui.label(RichText::new(format_size(resp.total_size())).color(c.success))
                    .on_hover_text(size_tip);
                ui.label(RichText::new("Size:").color(c.text_secondary));
                ui.add_space(8.0);
                let time_tip = format!(
                    "Time to first byte: {:.0} ms\nTotal: {:.0} ms",
                    resp.ttfb.as_secs_f64() * 1000.0,
                    resp.elapsed_ms()
                );
                ui.label(RichText::new(format!("{:.0} ms", resp.elapsed_ms())).color(c.success))
                    .on_hover_text(time_tip);
                ui.label(RichText::new("Time:").color(c.text_secondary));
                ui.add_space(8.0);
                ui.label(
                    RichText::new(format!("{} {}", resp.status, resp.status_text))
                        .strong()
                        .color(status_color(resp.status, &c)),
                )
                .on_hover_text(format!("{} · {}", resp.http_version, resp.url));
                ui.label(RichText::new("Status:").color(c.text_secondary));
            });
        });
        ui.separator();

        match t.resp_view {
            RespView::Body => {
                ui.horizontal(|ui| {
                    let has_pretty = view.pretty.is_some();
                    ui.selectable_value(&mut t.body_view, BodyView::Pretty, "Pretty");
                    ui.selectable_value(&mut t.body_view, BodyView::Raw, "Raw");
                    if !has_pretty && t.body_view == BodyView::Pretty {
                        ui.label(
                            RichText::new("(not JSON — shown as text)")
                                .small()
                                .color(c.text_secondary),
                        );
                    }
                    if let Some(ct) = resp.content_type() {
                        ui.label(RichText::new(ct).small().color(c.text_secondary));
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .button(format!("{} Copy", icon::COPY))
                            .on_hover_text("Copy response body")
                            .clicked()
                        {
                            let text = match (t.body_view, &view.pretty) {
                                (BodyView::Pretty, Some(p)) => p.clone(),
                                _ => view.raw.clone(),
                            };
                            copy = Some(text);
                        }
                        let find_tip = if cfg!(target_os = "macos") {
                            format!("Find in response ({}F)", icon::COMMAND)
                        } else {
                            "Find in response (Ctrl+F)".to_owned()
                        };
                        if ui
                            .selectable_label(
                                t.find.open,
                                format!("{} Find", icon::MAGNIFYING_GLASS),
                            )
                            .on_hover_text(find_tip)
                            .clicked()
                        {
                            t.find.open = !t.find.open;
                            t.find.focus = t.find.open;
                        }
                    });
                });
                ui.add_space(4.0);
                let (text, json) = match (t.body_view, &view.pretty) {
                    (BodyView::Pretty, Some(p)) => (p.as_str(), true),
                    _ => (view.raw.as_str(), false),
                };
                let truncated = text.len() > MAX_DISPLAY_BYTES;
                let shown = if truncated {
                    truncate_at_char(text, MAX_DISPLAY_BYTES)
                } else {
                    text
                };
                let matches = if t.find.open {
                    find_matches(shown, &t.find.query)
                } else {
                    Vec::new()
                };
                if t.find.open {
                    find_bar(ui, &mut t.find, matches.len(), &c);
                    ui.add_space(2.0);
                }
                let find = &mut t.find;
                if find.current >= matches.len() {
                    find.current = 0;
                }
                if truncated {
                    ui.label(
                        RichText::new(format!(
                            "Body is {} — showing the first {}. Copy gets the full body.",
                            format_size(text.len()),
                            format_size(MAX_DISPLAY_BYTES)
                        ))
                        .small()
                        .color(c.warning),
                    );
                }
                let font = egui::TextStyle::Monospace.resolve(ui.style());
                let highlight = json && shown.len() <= MAX_HIGHLIGHT_BYTES;
                egui::Frame::new()
                    .fill(c.input)
                    .corner_radius(4.0)
                    .inner_margin(egui::Margin::same(8))
                    .show(ui, |ui| {
                        egui::ScrollArea::both()
                            .id_salt(("resp_body", tab_id))
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                if shown.is_empty() {
                                    ui.label(RichText::new("(empty body)").color(c.text_secondary));
                                    return;
                                }
                                let wrap = ui.available_width();
                                let mut job = if highlight {
                                    json_job(shown, &c, font.clone(), wrap)
                                } else {
                                    plain_job(shown, c.text, font.clone(), wrap)
                                };
                                mark_matches(
                                    &mut job,
                                    &matches,
                                    find.current,
                                    c.accent.gamma_multiply(0.25),
                                    c.warning.gamma_multiply(0.45),
                                );
                                let galley = ui.ctx().fonts_mut(|f| f.layout_job(job));
                                let label =
                                    ui.add(egui::Label::new(galley.clone()).selectable(true));
                                if find.scroll {
                                    find.scroll = false;
                                    if let Some(m) = matches.get(find.current) {
                                        let ci = shown[..m.start].chars().count();
                                        let r = galley
                                            .pos_from_cursor(egui::text::CCursor::new(ci))
                                            .translate(label.rect.min.to_vec2());
                                        ui.scroll_to_rect(
                                            r.expand(24.0),
                                            Some(egui::Align::Center),
                                        );
                                    }
                                }
                            });
                    });
            }
            RespView::Headers => {
                egui::ScrollArea::vertical()
                    .id_salt(("resp_headers", tab_id))
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        egui::Grid::new(("resp_headers_grid", tab_id))
                            .num_columns(2)
                            .striped(true)
                            .spacing([24.0, 6.0])
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new("Key")
                                        .small()
                                        .strong()
                                        .color(c.text_secondary),
                                );
                                ui.label(
                                    RichText::new("Value")
                                        .small()
                                        .strong()
                                        .color(c.text_secondary),
                                );
                                ui.end_row();
                                for (k, v) in &resp.headers {
                                    ui.add(
                                        egui::Label::new(RichText::new(k).strong().color(c.text))
                                            .selectable(true),
                                    );
                                    ui.add(
                                        egui::Label::new(RichText::new(v).color(c.text))
                                            .selectable(true)
                                            .wrap(),
                                    );
                                    ui.end_row();
                                }
                            });
                    });
            }
        }
        if let Some(text) = copy {
            ui.ctx().copy_text(text);
            self.toast(
                crate::app::ToastKind::Info,
                "Response body copied to clipboard",
            );
        }
        self.actions.extend(actions);
    }
}

fn truncate_at_char(s: &str, max: usize) -> &str {
    let mut end = max.min(s.len());
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    &s[..end]
}

/// Query field, match counter and navigation for find-in-response.
fn find_bar(ui: &mut Ui, find: &mut crate::tabs::FindBar, count: usize, c: &crate::theme::Colors) {
    ui.horizontal(|ui| {
        let edit = ui.add(
            egui::TextEdit::singleline(&mut find.query)
                .id_salt("resp_find_query")
                .hint_text("Find in response")
                .desired_width(220.0),
        );
        if find.focus {
            find.focus = false;
            edit.request_focus();
        }
        if edit.changed() {
            find.current = 0;
            find.scroll = true;
        }
        let (enter, shift, escape) = ui.input(|i| {
            (
                i.key_pressed(egui::Key::Enter),
                i.modifiers.shift,
                i.key_pressed(egui::Key::Escape),
            )
        });
        let label = match (find.query.is_empty(), count) {
            (true, _) => String::new(),
            (false, 0) => "No results".into(),
            (false, n) => format!("{} of {n}", find.current.min(n - 1) + 1),
        };
        ui.label(
            RichText::new(label)
                .small()
                .color(if count == 0 && !find.query.is_empty() {
                    c.error
                } else {
                    c.text_secondary
                }),
        );
        let step = |find: &mut crate::tabs::FindBar, back: bool| {
            if count > 0 {
                find.current = if back {
                    (find.current + count - 1) % count
                } else {
                    (find.current + 1) % count
                };
                find.scroll = true;
            }
        };
        if ui
            .add_enabled(count > 0, egui::Button::new("Prev").small())
            .on_hover_text("Previous match (Shift+Enter)")
            .clicked()
        {
            step(find, true);
        }
        if ui
            .add_enabled(count > 0, egui::Button::new("Next").small())
            .on_hover_text("Next match (Enter)")
            .clicked()
        {
            step(find, false);
        }
        if edit.lost_focus() && enter {
            step(find, shift);
            find.focus = true;
        }
        if ui.small_button("Close").clicked() || (escape && (edit.has_focus() || edit.lost_focus()))
        {
            find.open = false;
        }
    });
}
