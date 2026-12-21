//! Modal dialogs: Settings, Import, Save As and confirmations.

use crate::app::{Action, RustmanApp};
use crate::fonts::icon;
use crate::theme::{ACCENT_PRESETS, Palette, Settings, ThemeMode, rgb};
use egui::{Id, Modal, RichText, Ui, Vec2};
use rustman_core::{Collection, Item};

pub enum Dialog {
    Settings,
    Import {
        text: String,
        error: Option<String>,
    },
    SaveAs {
        tab: usize,
        name: String,
        collection: Option<String>,
        folder: Option<String>,
        new_collection: String,
        /// Close the tab once saved (Save from the unsaved-changes prompt).
        close_after: bool,
    },
    ConfirmDelete {
        label: String,
        action: Action,
    },
    ConfirmClose {
        tab: usize,
    },
}

enum Outcome {
    Keep,
    Close,
}

impl RustmanApp {
    pub fn dialogs(&mut self, ctx: &egui::Context) {
        let Some(mut dialog) = self.dialog.take() else {
            return;
        };
        let c = self.colors();
        let frame = egui::Frame::popup(&ctx.global_style())
            .fill(c.surface)
            .inner_margin(egui::Margin::same(18));
        let modal =
            Modal::new(Id::unique("dialog"))
                .frame(frame)
                .show(ctx, |ui| match &mut dialog {
                    Dialog::Settings => self.settings_dialog(ui),
                    Dialog::Import { text, error } => self.import_dialog(ui, text, error),
                    Dialog::SaveAs {
                        tab,
                        name,
                        collection,
                        folder,
                        new_collection,
                        close_after,
                    } => {
                        let out =
                            self.save_as_dialog(ui, *tab, name, collection, folder, new_collection);
                        if matches!(out, Outcome::Close)
                            && *close_after
                            && self.tabs.get(*tab).is_some_and(|t| !t.is_dirty())
                        {
                            self.actions.push(Action::ForceCloseTab(*tab));
                        }
                        out
                    }
                    Dialog::ConfirmDelete { label, action } => {
                        ui.set_width(380.0);
                        ui.heading(format!("Delete {label}?"));
                        ui.add_space(6.0);
                        ui.label(RichText::new("This cannot be undone.").color(c.text_secondary));
                        ui.add_space(12.0);
                        let mut out = Outcome::Keep;
                        ui.horizontal(|ui| {
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("Delete").color(egui::Color32::WHITE),
                                    )
                                    .fill(c.error),
                                )
                                .clicked()
                            {
                                self.actions.push(action.clone());
                                out = Outcome::Close;
                            }
                            if ui.button("Cancel").clicked() {
                                out = Outcome::Close;
                            }
                        });
                        out
                    }
                    Dialog::ConfirmClose { tab } => {
                        ui.set_width(420.0);
                        ui.heading("Unsaved changes");
                        ui.add_space(6.0);
                        ui.label("This tab has unsaved changes. Save them before closing?");
                        ui.add_space(12.0);
                        let mut out = Outcome::Keep;
                        ui.horizontal(|ui| {
                            if ui.button("Save").clicked() {
                                self.actions.push(Action::SaveAndClose(*tab));
                                out = Outcome::Close;
                            }
                            if ui.button("Don't save").clicked() {
                                self.actions.push(Action::ForceCloseTab(*tab));
                                out = Outcome::Close;
                            }
                            if ui.button("Cancel").clicked() {
                                out = Outcome::Close;
                            }
                        });
                        out
                    }
                });
        let close = matches!(modal.inner, Outcome::Close) || modal.should_close();
        // An action (e.g. Save → Save As) may have opened another dialog.
        if !close && self.dialog.is_none() {
            self.dialog = Some(dialog);
        }
    }

    fn settings_dialog(&mut self, ui: &mut Ui) -> Outcome {
        let c = self.colors();
        let before = self.settings.clone();
        ui.set_width(460.0);
        ui.heading("Settings");
        ui.add_space(10.0);
        egui::Grid::new("settings_grid")
            .num_columns(2)
            .spacing([16.0, 10.0])
            .show(ui, |ui| {
                ui.label("Theme");
                ui.horizontal(|ui| {
                    ui.selectable_value(
                        &mut self.settings.theme,
                        ThemeMode::Light,
                        format!("{} Light", icon::SUN),
                    );
                    ui.selectable_value(
                        &mut self.settings.theme,
                        ThemeMode::Dark,
                        format!("{} Dark", icon::MOON),
                    );
                });
                ui.end_row();

                ui.label("Accent colour");
                ui.horizontal_wrapped(|ui| {
                    for (name, color) in ACCENT_PRESETS {
                        let selected = self.settings.accent == color;
                        let (rect, resp) =
                            ui.allocate_exact_size(Vec2::splat(22.0), egui::Sense::click());
                        ui.painter().circle_filled(rect.center(), 10.0, rgb(color));
                        if selected {
                            ui.painter().circle_stroke(
                                rect.center(),
                                11.5,
                                egui::Stroke::new(2.0, c.text),
                            );
                        }
                        if resp.on_hover_text(name).clicked() {
                            self.settings.accent = color;
                        }
                    }
                    ui.add_space(6.0);
                    ui.color_edit_button_srgb(&mut self.settings.accent)
                        .on_hover_text("Custom colour");
                });
                ui.end_row();

                ui.label("UI scale");
                ui.add(
                    egui::Slider::new(&mut self.settings.zoom, 0.75..=1.5)
                        .step_by(0.05)
                        .suffix("×"),
                );
                ui.end_row();
            });
        ui.add_space(10.0);
        ui.label(RichText::new("Requests").strong());
        ui.add_space(4.0);
        let r = &mut self.settings.request;
        egui::Grid::new("request_settings_grid")
            .num_columns(2)
            .spacing([16.0, 8.0])
            .show(ui, |ui| {
                ui.label("SSL certificate verification");
                let label = if r.verify_ssl {
                    "On"
                } else {
                    "Off (accept self-signed)"
                };
                ui.checkbox(&mut r.verify_ssl, label).on_hover_text(
                    "Turn off to reach servers with self-signed or expired certificates",
                );
                ui.end_row();

                ui.label("Request timeout");
                ui.horizontal(|ui| {
                    ui.add(
                        egui::DragValue::new(&mut r.timeout_ms)
                            .range(0..=600_000)
                            .speed(100.0)
                            .suffix(" ms"),
                    );
                    ui.label(
                        RichText::new(if r.timeout_ms == 0 {
                            "no timeout"
                        } else {
                            "0 = no timeout"
                        })
                        .small()
                        .color(c.text_secondary),
                    );
                });
                ui.end_row();

                ui.label("Follow redirects");
                ui.horizontal(|ui| {
                    ui.checkbox(&mut r.follow_redirects, "");
                    ui.add_enabled(
                        r.follow_redirects,
                        egui::DragValue::new(&mut r.max_redirects)
                            .range(0..=50)
                            .prefix("max "),
                    );
                });
                ui.end_row();
            });
        ui.label(
            RichText::new(
                "Applied to every send and to performance tests (which keep their own timeout).",
            )
            .small()
            .color(c.text_secondary),
        );
        ui.add_space(10.0);
        let theme_name = match self.settings.theme {
            ThemeMode::Light => "Light",
            ThemeMode::Dark => "Dark",
        };
        ui.label(RichText::new(format!("{theme_name} theme colours")).strong());
        ui.add_space(4.0);
        let p = self.settings.palette_mut();
        egui::Grid::new("palette_grid")
            .num_columns(4)
            .spacing([16.0, 8.0])
            .show(ui, |ui| {
                let fields: [(&str, &mut [u8; 3]); 6] = [
                    ("Background", &mut p.background),
                    ("Sidebar & header", &mut p.surface),
                    ("Inputs", &mut p.input),
                    ("Borders", &mut p.border),
                    ("Text", &mut p.text),
                    ("Secondary text", &mut p.text_secondary),
                ];
                for (i, (label, value)) in fields.into_iter().enumerate() {
                    ui.label(label);
                    ui.color_edit_button_srgb(value);
                    if i % 2 == 1 {
                        ui.end_row();
                    }
                }
            });
        ui.add_space(12.0);
        let mut out = Outcome::Keep;
        ui.horizontal(|ui| {
            if ui.button("Reset theme colours").clicked() {
                *self.settings.palette_mut() = match self.settings.theme {
                    ThemeMode::Light => Palette::LIGHT,
                    ThemeMode::Dark => Palette::DARK,
                };
            }
            if ui.button("Reset all").clicked() {
                self.settings = Settings::default();
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if crate::ui::widgets::accent_button(ui, "Done", &c, Vec2::new(80.0, 28.0))
                    .clicked()
                {
                    out = Outcome::Close;
                }
            });
        });
        ui.label(
            RichText::new(format!(
                "Saved to {}",
                self.store.path(crate::theme::SETTINGS_FILE).display()
            ))
            .small()
            .color(c.text_secondary),
        );
        if self.settings != before {
            self.settings_dirty = true;
        }
        out
    }

    fn import_dialog(
        &mut self,
        ui: &mut Ui,
        text: &mut String,
        error: &mut Option<String>,
    ) -> Outcome {
        let c = self.colors();
        ui.set_width(620.0);
        ui.heading("Import");
        ui.add_space(4.0);
        ui.label(
            RichText::new("Import a Postman Collection v2.1 / v2.0 or Environment / Globals file, or paste JSON or a cURL command.")
                .color(c.text_secondary),
        );
        ui.add_space(8.0);
        if ui
            .button(format!("{} Choose file…", icon::FOLDER_OPEN))
            .clicked()
        {
            self.actions.push(Action::ImportFile);
        }
        ui.add_space(8.0);
        egui::ScrollArea::vertical()
            .max_height(260.0)
            .show(ui, |ui| {
                ui.add(
                    egui::TextEdit::multiline(text)
                        .code_editor()
                        .hint_text(
                            "curl https://api.example.com/users -H 'Accept: application/json'",
                        )
                        .desired_rows(10)
                        .desired_width(f32::INFINITY),
                );
            });
        if let Some(e) = error {
            ui.label(RichText::new(e.as_str()).color(c.error));
        }
        ui.add_space(8.0);
        let mut out = Outcome::Keep;
        ui.horizontal(|ui| {
            let enabled = !text.trim().is_empty();
            if ui
                .add_enabled(
                    enabled,
                    egui::Button::new(RichText::new("Import").strong().color(c.on_accent))
                        .fill(c.accent),
                )
                .clicked()
            {
                *error = None;
                self.actions.push(Action::ImportText(text.clone()));
            }
            if ui.button("Cancel").clicked() {
                out = Outcome::Close;
            }
        });
        out
    }

    fn save_as_dialog(
        &mut self,
        ui: &mut Ui,
        tab: usize,
        name: &mut String,
        collection: &mut Option<String>,
        folder: &mut Option<String>,
        new_collection: &mut String,
    ) -> Outcome {
        let c = self.colors();
        ui.set_width(480.0);
        ui.heading("Save request");
        ui.add_space(8.0);
        ui.label("Request name");
        ui.add(egui::TextEdit::singleline(name).desired_width(f32::INFINITY));
        ui.add_space(8.0);
        ui.label("Save to");
        egui::Frame::new()
            .fill(c.input)
            .stroke(egui::Stroke::new(1.0, c.border))
            .corner_radius(4.0)
            .inner_margin(egui::Margin::same(6))
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .max_height(240.0)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        if self.ws.collections.is_empty() {
                            ui.label(
                                RichText::new("No collections yet — create one below.")
                                    .color(c.text_secondary),
                            );
                        }
                        for col in &self.ws.collections {
                            let selected =
                                collection.as_deref() == Some(col.id.as_str()) && folder.is_none();
                            if ui
                                .selectable_label(
                                    selected,
                                    format!("{} {}", icon::FOLDER, col.name),
                                )
                                .clicked()
                            {
                                *collection = Some(col.id.clone());
                                *folder = None;
                            }
                            folder_choices(ui, col, &col.items, 1, collection, folder);
                        }
                    });
            });
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(new_collection)
                    .hint_text("New collection name")
                    .desired_width(260.0),
            );
            if ui
                .add_enabled(
                    !new_collection.trim().is_empty(),
                    egui::Button::new("+ Create collection"),
                )
                .clicked()
            {
                let col = Collection::new(new_collection.trim());
                *collection = Some(col.id.clone());
                *folder = None;
                self.ws.collections.push(col);
                self.collections_dirty = true;
                new_collection.clear();
            }
        });
        ui.add_space(12.0);
        let mut out = Outcome::Keep;
        ui.horizontal(|ui| {
            let can_save = collection.is_some() && !name.trim().is_empty();
            if ui
                .add_enabled(
                    can_save,
                    egui::Button::new(RichText::new("Save").strong().color(c.on_accent))
                        .fill(c.accent),
                )
                .clicked()
                && let Some(cid) = collection.clone()
            {
                self.save_into(tab, name.trim().to_string(), cid, folder.clone());
                out = Outcome::Close;
            }
            if ui.button("Cancel").clicked() {
                out = Outcome::Close;
            }
        });
        out
    }
}

fn folder_choices(
    ui: &mut Ui,
    col: &Collection,
    items: &[Item],
    depth: usize,
    collection: &mut Option<String>,
    folder: &mut Option<String>,
) {
    for item in items {
        if let Item::Folder(f) = item {
            let selected = collection.as_deref() == Some(col.id.as_str())
                && folder.as_deref() == Some(f.id.as_str());
            ui.horizontal(|ui| {
                ui.add_space(16.0 * depth as f32);
                if ui
                    .selectable_label(selected, format!("{} {}", icon::FOLDER, f.name))
                    .clicked()
                {
                    *collection = Some(col.id.clone());
                    *folder = Some(f.id.clone());
                }
            });
            folder_choices(ui, col, &f.items, depth + 1, collection, folder);
        }
    }
}
