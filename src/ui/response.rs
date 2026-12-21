//! Response pane: status line, Body (Pretty/Raw) and Headers.

use crate::app::{Action, RustmanApp};
use crate::tabs::{BodyView, RespView};
use crate::theme::status_color;
use crate::ui::highlight::{json_job, plain_job};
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
        let Some(t) = self.tabs[idx].request_mut() else { return };

        if let Some(f) = &t.in_flight {
            ui.add_space(30.0);
            ui.vertical_centered(|ui| {
                ui.add(egui::Spinner::new().size(28.0).color(c.accent));
                ui.add_space(8.0);
                ui.label(RichText::new(format!("Sending request… {:.1} s", f.started.elapsed().as_secs_f32())).color(c.text_secondary));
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
                ui.label(RichText::new("Enter the URL and click Send to get a response").color(c.text_secondary));
            });
            return;
        };

        let resp = match &view.result {
            Err(e) => {
                ui.label(RichText::new("Response").strong().color(c.text));
                ui.add_space(20.0);
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new("Could not send request").strong().color(c.error));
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
                (RespView::Headers, format!("Headers ({})", resp.headers.len())),
            ];
            sub_tabs(ui, &mut t.resp_view, &items, &c);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let size_tip = format!(
                    "Headers: {}\nBody: {}",
                    format_size(resp.headers_size()),
                    format_size(resp.body_size())
                );
                ui.label(RichText::new(format_size(resp.total_size())).color(c.success)).on_hover_text(size_tip);
                ui.label(RichText::new("Size:").color(c.text_secondary));
                ui.add_space(8.0);
                let time_tip = format!(
                    "Time to first byte: {:.0} ms\nTotal: {:.0} ms",
                    resp.ttfb.as_secs_f64() * 1000.0,
                    resp.elapsed_ms()
                );
                ui.label(RichText::new(format!("{:.0} ms", resp.elapsed_ms())).color(c.success)).on_hover_text(time_tip);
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
                        ui.label(RichText::new("(not JSON — shown as text)").small().color(c.text_secondary));
                    }
                    if let Some(ct) = resp.content_type() {
                        ui.label(RichText::new(ct).small().color(c.text_secondary));
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("📋 Copy").on_hover_text("Copy response body").clicked() {
                            let text = match (t.body_view, &view.pretty) {
                                (BodyView::Pretty, Some(p)) => p.clone(),
                                _ => view.raw.clone(),
                            };
                            copy = Some(text);
                        }
                    });
                });
                ui.add_space(4.0);
                let (text, json) = match (t.body_view, &view.pretty) {
                    (BodyView::Pretty, Some(p)) => (p.as_str(), true),
                    _ => (view.raw.as_str(), false),
                };
                let truncated = text.len() > MAX_DISPLAY_BYTES;
                let shown = if truncated { truncate_at_char(text, MAX_DISPLAY_BYTES) } else { text };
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
                                let job = if highlight {
                                    json_job(shown, &c, font.clone(), wrap)
                                } else {
                                    plain_job(shown, c.text, font.clone(), wrap)
                                };
                                ui.add(egui::Label::new(job).selectable(true));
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
                                ui.label(RichText::new("Key").small().strong().color(c.text_secondary));
                                ui.label(RichText::new("Value").small().strong().color(c.text_secondary));
                                ui.end_row();
                                for (k, v) in &resp.headers {
                                    ui.add(egui::Label::new(RichText::new(k).strong().color(c.text)).selectable(true));
                                    ui.add(egui::Label::new(RichText::new(v).color(c.text)).selectable(true).wrap());
                                    ui.end_row();
                                }
                            });
                    });
            }
        }
        if let Some(text) = copy {
            ui.ctx().copy_text(text);
            self.toast(crate::app::ToastKind::Info, "Response body copied to clipboard");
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
