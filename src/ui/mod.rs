//! Top-level layout: header, sidebar, tab bar, editors and status bar.

pub mod dialogs;
pub mod environment;
pub mod highlight;
pub mod perf;
pub mod request;
pub mod response;
pub mod sidebar;
pub mod widgets;

use crate::app::{Action, RustmanApp, ToastKind};
use crate::fonts::icon;
use crate::tabs::{Tab, TabKind};
use crate::theme::ThemeMode;
use egui::{Frame, Margin, RichText, Sense, Stroke, Ui, Vec2};
use std::time::Duration;

impl RustmanApp {
    pub fn draw(&mut self, ui: &mut Ui) {
        let c = self.colors();
        egui::Panel::top("header")
            .exact_size(44.0)
            .frame(
                Frame::new()
                    .fill(c.surface)
                    .inner_margin(Margin::symmetric(12, 6))
                    .stroke(Stroke::new(1.0, c.border)),
            )
            .show(ui, |ui| self.header(ui));
        egui::Panel::bottom("status_bar")
            .exact_size(26.0)
            .frame(
                Frame::new()
                    .fill(c.surface)
                    .inner_margin(Margin::symmetric(12, 4))
                    .stroke(Stroke::new(1.0, c.border)),
            )
            .show(ui, |ui| self.status_bar(ui));
        egui::Panel::left("sidebar")
            .resizable(true)
            .default_size(300.0)
            .min_size(220.0)
            .max_size(520.0)
            .frame(
                Frame::new()
                    .fill(c.surface)
                    .stroke(Stroke::new(1.0, c.border)),
            )
            .show(ui, |ui| self.sidebar(ui));
        egui::CentralPanel::default()
            .frame(Frame::new().fill(c.background))
            .show(ui, |ui| {
                self.tab_bar(ui);
                self.active_tab(ui);
            });
        let ctx = ui.ctx().clone();
        self.dialogs(&ctx);
        self.toasts_ui(&ctx);
    }

    fn header(&mut self, ui: &mut Ui) {
        let c = self.colors();
        ui.horizontal_centered(|ui| {
            widgets::logo(ui, 22.0);
            ui.label(RichText::new("Rustman (by sonvc)").strong().size(15.0).color(c.text));
            ui.add_space(16.0);
            ui.menu_button("New", |ui| {
                if ui.button("HTTP Request").clicked() {
                    self.actions.push(Action::NewTab);
                }
                if ui.button("Collection").clicked() {
                    self.actions.push(Action::NewCollection);
                }
                if ui.button("Environment").clicked() {
                    self.actions.push(Action::NewEnvironment);
                }
                if ui.button("Performance test").clicked() {
                    self.actions.push(Action::OpenPerformance {
                        collection_id: None,
                        item_id: None,
                    });
                }
            });
            if ui.button("Import").clicked() {
                self.actions.push(Action::OpenImport);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button(icon::GEAR).on_hover_text("Settings").clicked() {
                    self.actions.push(Action::OpenSettings);
                }
                let (icon, tip) = match self.settings.theme {
                    ThemeMode::Dark => (icon::SUN, "Switch to light theme"),
                    ThemeMode::Light => (icon::MOON, "Switch to dark theme"),
                };
                if ui.button(icon).on_hover_text(tip).clicked() {
                    self.actions.push(Action::ToggleTheme);
                }
            });
        });
    }

    fn status_bar(&mut self, ui: &mut Ui) {
        let c = self.colors();
        ui.horizontal_centered(|ui| {
            let env = self
                .ws
                .active_environment()
                .map(|e| e.name.clone())
                .unwrap_or_else(|| "No environment".into());
            ui.label(
                RichText::new(format!("● {env}"))
                    .small()
                    .color(c.text_secondary),
            );
            ui.separator();
            ui.label(
                RichText::new(format!(
                    "{} collections · {} history",
                    self.ws.collections.len(),
                    self.ws.history.len()
                ))
                .small()
                .color(c.text_secondary),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    RichText::new(format!("Data: {}", self.store.root().display()))
                        .small()
                        .color(c.text_secondary),
                );
            });
        });
    }

    fn tab_bar(&mut self, ui: &mut Ui) {
        let c = self.colors();
        Frame::new()
            .fill(c.surface)
            .stroke(Stroke::new(1.0, c.border))
            .inner_margin(Margin {
                left: 0,
                right: 8,
                top: 0,
                bottom: 0,
            })
            .show(ui, |ui| {
                ui.set_height(38.0);
                ui.horizontal(|ui| {
                    let env_width = 220.0;
                    let avail = ui.available_width() - env_width - 12.0;
                    ui.allocate_ui(Vec2::new(avail.max(100.0), 38.0), |ui| {
                        egui::ScrollArea::horizontal()
                            .id_salt("tab_scroll")
                            .scroll_bar_visibility(
                                egui::scroll_area::ScrollBarVisibility::AlwaysHidden,
                            )
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 0.0;
                                    for i in 0..self.tabs.len() {
                                        self.tab_button(ui, i);
                                    }
                                    ui.add_space(4.0);
                                    if ui
                                        .add(
                                            egui::Button::new(RichText::new("+").size(16.0))
                                                .frame(false)
                                                .min_size(Vec2::new(30.0, 30.0)),
                                        )
                                        .on_hover_text("New request (Ctrl/Cmd+T)")
                                        .clicked()
                                    {
                                        self.actions.push(Action::NewTab);
                                    }
                                });
                            });
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add(egui::Button::new(icon::EYE).frame(false))
                            .on_hover_text("Open the active environment")
                            .clicked()
                        {
                            self.actions
                                .push(Action::OpenEnvironment(self.ws.envs.active.clone()));
                        }
                        self.env_selector(ui, env_width - 30.0);
                    });
                });
            });
    }

    fn env_selector(&mut self, ui: &mut Ui, width: f32) {
        let current = self
            .ws
            .active_environment()
            .map(|e| e.name.clone())
            .unwrap_or_else(|| "No environment".into());
        let mut selected = self.ws.envs.active.clone();
        egui::ComboBox::from_id_salt("env_selector")
            .width(width)
            .selected_text(current)
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut selected, None, "No environment");
                for e in &self.ws.envs.environments {
                    ui.selectable_value(&mut selected, Some(e.id.clone()), &e.name);
                }
            });
        if selected != self.ws.envs.active {
            self.actions.push(Action::SetActiveEnvironment(selected));
        }
    }

    fn tab_title(&self, tab: &Tab) -> (Option<rustman_core::Method>, String) {
        match &tab.kind {
            TabKind::Request(t) => (Some(t.request.method), t.request.display_name().to_string()),
            TabKind::Environment(None) => (None, "Globals".into()),
            TabKind::Performance(p) => (
                None,
                p.result
                    .as_ref()
                    .map(|r| r.scenario.clone())
                    .or_else(|| {
                        let c = self
                            .ws
                            .collections
                            .iter()
                            .find(|c| Some(&c.id) == p.config.collection_id.as_ref())?;
                        Some(
                            match p.config.item_id.as_deref().and_then(|id| c.find(id)) {
                                Some(item) => format!("{} / {}", c.name, item.name()),
                                None => c.name.clone(),
                            },
                        )
                    })
                    .unwrap_or_else(|| "Performance".into()),
            ),
            TabKind::Environment(Some(id)) => (
                None,
                self.ws
                    .envs
                    .environments
                    .iter()
                    .find(|e| &e.id == id)
                    .map(|e| e.name.clone())
                    .unwrap_or_else(|| "Environment".into()),
            ),
        }
    }

    fn tab_button(&mut self, ui: &mut Ui, i: usize) {
        let c = self.colors();
        let selected = i == self.active;
        let (method, title) = self.tab_title(&self.tabs[i]);
        let dirty = self.tabs[i].is_dirty();
        let width = 180.0;
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 38.0), Sense::click());
        let hovered = resp.hovered();
        let p = ui.painter_at(rect);
        let fill = if selected {
            c.background
        } else if hovered {
            c.hover
        } else {
            c.surface
        };
        p.rect_filled(rect, 0.0, fill);
        p.line_segment(
            [rect.right_top(), rect.right_bottom()],
            Stroke::new(1.0, c.border),
        );
        if selected {
            p.line_segment(
                [
                    rect.left_top() + egui::vec2(0.0, 1.0),
                    rect.right_top() + egui::vec2(0.0, 1.0),
                ],
                Stroke::new(2.0, c.accent),
            );
        }
        let mut x = rect.left() + 10.0;
        let font = egui::FontId::proportional(12.5);
        if let Some(m) = method {
            let g = p.layout_no_wrap(
                widgets::method_short(m).to_string(),
                egui::FontId::monospace(10.5),
                crate::theme::method_color(m, c.dark),
            );
            p.galley(
                egui::pos2(x, rect.center().y - g.size().y / 2.0),
                g.clone(),
                c.text,
            );
            x += g.size().x + 6.0;
        } else {
            let tag = if self.tabs[i].perf().is_some() {
                "PERF"
            } else {
                "ENV"
            };
            let g = p.layout_no_wrap(tag.into(), egui::FontId::monospace(10.5), c.text_secondary);
            p.galley(
                egui::pos2(x, rect.center().y - g.size().y / 2.0),
                g.clone(),
                c.text,
            );
            x += g.size().x + 6.0;
        }
        let max_title = rect.right() - 28.0 - x;
        let mut shown = title.clone();
        let mut g = p.layout_no_wrap(
            shown.clone(),
            font.clone(),
            if selected { c.text } else { c.text_secondary },
        );
        while g.size().x > max_title && shown.chars().count() > 1 {
            shown.pop();
            while shown.ends_with(' ') {
                shown.pop();
            }
            g = p.layout_no_wrap(
                format!("{shown}…"),
                font.clone(),
                if selected { c.text } else { c.text_secondary },
            );
        }
        p.galley(egui::pos2(x, rect.center().y - g.size().y / 2.0), g, c.text);

        // Close button, or the unsaved-changes dot when not hovered.
        let close_rect = egui::Rect::from_center_size(
            egui::pos2(rect.right() - 15.0, rect.center().y),
            Vec2::splat(18.0),
        );
        let close = ui.interact(
            close_rect,
            ui.scope_id().with(("tab_close", self.tabs[i].id)),
            Sense::click(),
        );
        if hovered || close.hovered() {
            if close.hovered() {
                p.rect_filled(close_rect, 3.0, c.hover);
            }
            let s = 4.0;
            let cc = close_rect.center();
            let st = Stroke::new(1.4, c.text_secondary);
            p.line_segment([cc + egui::vec2(-s, -s), cc + egui::vec2(s, s)], st);
            p.line_segment([cc + egui::vec2(-s, s), cc + egui::vec2(s, -s)], st);
        } else if dirty {
            p.circle_filled(close_rect.center(), 4.0, c.accent);
        }
        if close.clicked() {
            self.actions.push(Action::CloseTab(i));
        } else if resp.clicked() {
            self.actions.push(Action::SelectTab(i));
        } else if resp.middle_clicked() {
            self.actions.push(Action::CloseTab(i));
        }
        let resp = if dirty {
            resp.on_hover_text(format!("{title} — unsaved changes"))
        } else {
            resp.on_hover_text(title)
        };
        resp.context_menu(|ui| {
            if ui.button("Close").clicked() {
                self.actions.push(Action::CloseTab(i));
            }
            if matches!(self.tabs[i].kind, TabKind::Request(_)) {
                if ui.button("Save").clicked() {
                    self.actions.push(Action::Save(i));
                }
                if ui.button("Save As…").clicked() {
                    self.actions.push(Action::SaveAs(i));
                }
            }
        });
    }

    fn active_tab(&mut self, ui: &mut Ui) {
        let i = self.active;
        if i >= self.tabs.len() {
            return;
        }
        if let TabKind::Environment(env) = &self.tabs[i].kind {
            let env = env.clone();
            self.environment_editor(ui, env);
            return;
        }
        if self.tabs[i].perf().is_some() {
            self.performance_view(ui, i);
            return;
        }
        let c = self.colors();
        let height = ui.available_height();
        egui::Panel::bottom(("response_panel", self.tabs[i].id))
            .resizable(true)
            .default_size((height * 0.48).clamp(240.0, 420.0))
            .min_size(120.0)
            .max_size((height - 160.0).max(420.0))
            .frame(
                Frame::new()
                    .fill(c.background)
                    .inner_margin(Margin::symmetric(16, 8))
                    .stroke(Stroke::new(1.0, c.border)),
            )
            .show(ui, |ui| {
                // Panels shrink to their content; keep the stored size instead.
                ui.set_min_height(ui.available_height());
                self.response_pane(ui, i)
            });
        egui::CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(c.background)
                    .inner_margin(Margin::symmetric(16, 10)),
            )
            .show(ui, |ui| self.request_editor(ui, i));
    }

    fn toasts_ui(&mut self, ctx: &egui::Context) {
        self.toasts
            .retain(|t| t.created.elapsed() < Duration::from_secs(5));
        if self.toasts.is_empty() {
            return;
        }
        let c = self.colors();
        egui::Area::new(egui::Id::unique("toasts"))
            .anchor(egui::Align2::RIGHT_BOTTOM, egui::vec2(-16.0, -40.0))
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                let mut dismiss = None;
                for (i, t) in self.toasts.iter().enumerate() {
                    let color = match t.kind {
                        ToastKind::Info => c.success,
                        ToastKind::Warning => c.warning,
                        ToastKind::Error => c.error,
                    };
                    let shown = Frame::new()
                        .fill(c.surface)
                        .stroke(Stroke::new(1.0, color))
                        .corner_radius(6.0)
                        .inner_margin(Margin::symmetric(12, 8))
                        .show(ui, |ui| {
                            ui.set_max_width(420.0);
                            ui.horizontal(|ui| {
                                ui.add(
                                    egui::Label::new(RichText::new(&t.text).color(c.text))
                                        .wrap()
                                        .selectable(false),
                                );
                                // Painted ×: the default font lacks ✕.
                                let (r, resp) = ui.allocate_exact_size(
                                    egui::vec2(14.0, 14.0),
                                    egui::Sense::click(),
                                );
                                let k = Stroke::new(
                                    1.5,
                                    if resp.hovered() {
                                        c.text
                                    } else {
                                        c.text_secondary
                                    },
                                );
                                let r = r.shrink(3.0);
                                ui.painter()
                                    .line_segment([r.left_top(), r.right_bottom()], k);
                                ui.painter()
                                    .line_segment([r.right_top(), r.left_bottom()], k);
                            });
                        });
                    // Click anywhere on a toast to dismiss it.
                    if ui
                        .interact(
                            shown.response.rect,
                            ui.scope_id().with(("toast", i)),
                            egui::Sense::click(),
                        )
                        .on_hover_text("Click to dismiss")
                        .clicked()
                    {
                        dismiss = Some(i);
                    }
                    ui.add_space(6.0);
                }
                if let Some(i) = dismiss {
                    self.toasts.remove(i);
                }
            });
    }
}
