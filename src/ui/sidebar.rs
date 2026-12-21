//! Left sidebar: Collections tree, Environments list and History.

use crate::app::{Action, RenameTarget, RustmanApp};
use crate::fonts::icon;
use crate::tabs::{SidebarSection, TabKind};
use crate::ui::widgets::method_label;
use egui::{Frame, Margin, RichText, Sense, Stroke, Ui, Vec2};
use rustman_core::{Collection, Item};

impl RustmanApp {
    pub fn sidebar(&mut self, ui: &mut Ui) {
        let c = self.colors();
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            // Icon strip.
            Frame::new()
                .fill(c.surface)
                .inner_margin(Margin::symmetric(4, 8))
                .show(ui, |ui| {
                    ui.set_width(64.0);
                    ui.set_min_height(ui.available_height());
                    ui.vertical_centered(|ui| {
                        for (section, icon, label) in [
                            (SidebarSection::Collections, icon::FOLDER, "Collections"),
                            (SidebarSection::Environments, icon::GLOBE, "Environments"),
                            (
                                SidebarSection::History,
                                icon::CLOCK_COUNTER_CLOCKWISE,
                                "History",
                            ),
                            (
                                SidebarSection::Performance,
                                icon::CHART_LINE_UP,
                                "Performance",
                            ),
                        ] {
                            self.section_button(ui, section, icon, label);
                            ui.add_space(4.0);
                        }
                    });
                });
            let r = ui.min_rect();
            ui.painter().line_segment(
                [
                    egui::pos2(r.right(), r.top()),
                    egui::pos2(r.right(), r.bottom()),
                ],
                Stroke::new(1.0, c.border),
            );
            ui.vertical(|ui| {
                Frame::new()
                    .inner_margin(Margin::symmetric(8, 8))
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
                        match self.sidebar {
                            SidebarSection::Collections => self.collections_view(ui),
                            SidebarSection::Environments => self.environments_view(ui),
                            SidebarSection::History => self.history_view(ui),
                            SidebarSection::Performance => self.performance_runs_view(ui),
                        }
                    });
            });
        });
    }

    fn section_button(&mut self, ui: &mut Ui, section: SidebarSection, icon: &str, label: &str) {
        let c = self.colors();
        let selected = self.sidebar == section;
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(56.0, 52.0), Sense::click());
        let p = ui.painter();
        if selected {
            p.rect_filled(rect, 6.0, c.hover);
        } else if resp.hovered() {
            p.rect_filled(rect, 6.0, c.hover.gamma_multiply(0.6));
        }
        let color = if selected { c.accent } else { c.text_secondary };
        p.text(
            rect.center() - egui::vec2(0.0, 8.0),
            egui::Align2::CENTER_CENTER,
            icon,
            egui::FontId::proportional(18.0),
            color,
        );
        p.text(
            rect.center() + egui::vec2(0.0, 13.0),
            egui::Align2::CENTER_CENTER,
            label,
            egui::FontId::proportional(9.5),
            if selected { c.text } else { c.text_secondary },
        );
        if resp.clicked() {
            self.sidebar = section;
        }
    }

    fn section_header(&mut self, ui: &mut Ui, title: &str, add_tip: &str, add: Action) {
        self.section_header_with(ui, title, add_tip, add, None);
    }

    /// Section title with a "+" button and an optional extra small button.
    fn section_header_with(
        &mut self,
        ui: &mut Ui,
        title: &str,
        add_tip: &str,
        add: Action,
        extra: Option<(&str, &str, Action)>,
    ) {
        let c = self.colors();
        ui.horizontal(|ui| {
            ui.label(RichText::new(title).strong().color(c.text));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add(egui::Button::new("+").small())
                    .on_hover_text(add_tip)
                    .clicked()
                {
                    self.actions.push(add);
                }
                if let Some((label, tip, action)) = extra
                    && ui
                        .add(egui::Button::new(label).small())
                        .on_hover_text(tip)
                        .clicked()
                {
                    self.actions.push(action);
                }
            });
        });
        ui.add(
            egui::TextEdit::singleline(&mut self.sidebar_filter)
                .hint_text(format!("{} Filter", icon::MAGNIFYING_GLASS))
                .desired_width(f32::INFINITY),
        );
        ui.add_space(4.0);
    }

    /// Inline rename field; returns true when it was drawn for `target`.
    fn rename_field(&mut self, ui: &mut Ui, target: &RenameTarget) -> bool {
        let Some((t, text)) = &mut self.rename else {
            return false;
        };
        if t != target {
            return false;
        }
        let resp =
            ui.add(egui::TextEdit::singleline(text).desired_width(ui.available_width() - 4.0));
        if !resp.has_focus() && !resp.lost_focus() {
            resp.request_focus();
        }
        if resp.lost_focus() {
            if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.actions.push(Action::CancelRename);
            } else {
                self.actions.push(Action::CommitRename);
            }
        }
        true
    }

    // ------------------------------------------------------------ collections

    fn collections_view(&mut self, ui: &mut Ui) {
        self.section_header(ui, "Collections", "New collection", Action::NewCollection);
        let c = self.colors();
        if self.ws.collections.is_empty() {
            ui.add_space(20.0);
            ui.vertical_centered(|ui| {
                ui.label(RichText::new("No collections yet").color(c.text_secondary));
                ui.add_space(6.0);
                if ui.button("Create Collection").clicked() {
                    self.actions.push(Action::NewCollection);
                }
                if ui.button("Import").clicked() {
                    self.actions.push(Action::OpenImport);
                }
            });
            return;
        }
        let filter = self.sidebar_filter.to_lowercase();
        let collections = std::mem::take(&mut self.ws.collections);
        egui::ScrollArea::vertical()
            .id_salt("collections_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for col in &collections {
                    if !filter.is_empty() && !collection_matches(col, &filter) {
                        continue;
                    }
                    self.collection_node(ui, col, &filter);
                }
            });
        self.ws.collections = collections;
    }

    fn collection_node(&mut self, ui: &mut Ui, col: &Collection, filter: &str) {
        let c = self.colors();
        let id = ui.make_persistent_id(("col", &col.id));
        let mut state =
            egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, true);
        if !filter.is_empty() {
            state.set_open(true);
        }
        let target = RenameTarget::Collection(col.id.clone());
        state
            .show_header(ui, |ui| {
                if !self.rename_field(ui, &target) {
                    let resp = ui.add(
                        egui::Label::new(RichText::new(&col.name).color(c.text))
                            .sense(Sense::click())
                            .selectable(false)
                            .truncate(),
                    );
                    if resp.double_clicked() {
                        self.actions
                            .push(Action::StartRename(target.clone(), col.name.clone()));
                    }
                    resp.context_menu(|ui| self.collection_menu(ui, col));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.menu_button(icon::DOTS_THREE, |ui| self.collection_menu(ui, col));
                    });
                }
            })
            .body(|ui| {
                if col.items.is_empty() {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("This collection is empty.")
                                .small()
                                .color(c.text_secondary),
                        );
                        if ui.small_button("Add a request").clicked() {
                            self.actions.push(Action::AddRequest {
                                collection_id: col.id.clone(),
                                parent: None,
                            });
                        }
                    });
                }
                for item in &col.items {
                    self.item_node(ui, &col.id, item, filter);
                }
            });
    }

    fn collection_menu(&mut self, ui: &mut Ui, col: &Collection) {
        let cid = col.id.clone();
        if ui.button("Add request").clicked() {
            self.actions.push(Action::AddRequest {
                collection_id: cid.clone(),
                parent: None,
            });
        }
        if ui.button("Add folder").clicked() {
            self.actions.push(Action::AddFolder {
                collection_id: cid.clone(),
                parent: None,
            });
        }
        ui.separator();
        if ui.button("Rename").clicked() {
            self.actions.push(Action::StartRename(
                RenameTarget::Collection(cid.clone()),
                col.name.clone(),
            ));
        }
        if ui.button("Duplicate").clicked() {
            self.actions.push(Action::DuplicateCollection(cid.clone()));
        }
        if ui.button("Export (Postman v2.1)…").clicked() {
            self.actions.push(Action::ExportCollection(cid.clone()));
        }
        if ui.button("Run performance test").clicked() {
            self.actions.push(Action::OpenPerformance {
                collection_id: Some(cid.clone()),
                item_id: None,
            });
        }
        ui.separator();
        if ui
            .button(RichText::new("Delete").color(self.colors().error))
            .clicked()
        {
            self.actions.push(Action::ConfirmDeleteCollection(cid));
        }
    }

    fn item_menu(&mut self, ui: &mut Ui, collection_id: &str, item: &Item) {
        let cid = collection_id.to_string();
        let iid = item.id().to_string();
        if let Item::Folder(_) = item {
            if ui.button("Add request").clicked() {
                self.actions.push(Action::AddRequest {
                    collection_id: cid.clone(),
                    parent: Some(iid.clone()),
                });
            }
            if ui.button("Add folder").clicked() {
                self.actions.push(Action::AddFolder {
                    collection_id: cid.clone(),
                    parent: Some(iid.clone()),
                });
            }
            ui.separator();
        } else if ui.button("Open in tab").clicked() {
            self.actions.push(Action::OpenRequest {
                collection_id: cid.clone(),
                request_id: iid.clone(),
            });
        }
        if ui.button("Rename").clicked() {
            self.actions.push(Action::StartRename(
                RenameTarget::Item {
                    collection_id: cid.clone(),
                    item_id: iid.clone(),
                },
                item.name().to_string(),
            ));
        }
        if ui.button("Duplicate").clicked() {
            self.actions.push(Action::DuplicateItem {
                collection_id: cid.clone(),
                item_id: iid.clone(),
            });
        }
        if ui.button("Run performance test").clicked() {
            self.actions.push(Action::OpenPerformance {
                collection_id: Some(cid.clone()),
                item_id: Some(iid.clone()),
            });
        }
        ui.separator();
        if ui
            .button(RichText::new("Delete").color(self.colors().error))
            .clicked()
        {
            self.actions.push(Action::ConfirmDeleteItem {
                collection_id: cid,
                item_id: iid,
            });
        }
    }

    fn item_node(&mut self, ui: &mut Ui, collection_id: &str, item: &Item, filter: &str) {
        if !filter.is_empty() && !item_matches(item, filter) {
            return;
        }
        let c = self.colors();
        let target = RenameTarget::Item {
            collection_id: collection_id.to_string(),
            item_id: item.id().to_string(),
        };
        match item {
            Item::Folder(f) => {
                let id = ui.make_persistent_id(("folder", &f.id));
                let mut state = egui::collapsing_header::CollapsingState::load_with_default_open(
                    ui.ctx(),
                    id,
                    false,
                );
                if !filter.is_empty() {
                    state.set_open(true);
                }
                state
                    .show_header(ui, |ui| {
                        ui.label(RichText::new(icon::FOLDER).color(c.text_secondary));
                        if !self.rename_field(ui, &target) {
                            let resp = ui.add(
                                egui::Label::new(RichText::new(&f.name).color(c.text))
                                    .sense(Sense::click())
                                    .selectable(false)
                                    .truncate(),
                            );
                            if resp.double_clicked() {
                                self.actions
                                    .push(Action::StartRename(target.clone(), f.name.clone()));
                            }
                            resp.context_menu(|ui| self.item_menu(ui, collection_id, item));
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.menu_button(icon::DOTS_THREE, |ui| {
                                        self.item_menu(ui, collection_id, item)
                                    });
                                },
                            );
                        }
                    })
                    .body(|ui| {
                        for child in &f.items {
                            self.item_node(ui, collection_id, child, filter);
                        }
                    });
            }
            Item::Request(r) => {
                let open = self.tabs.get(self.active).is_some_and(|t| {
                    matches!(&t.kind, TabKind::Request(rt)
                        if rt.collection_id.as_deref() == Some(collection_id) && rt.request.id == r.id)
                });
                let row = ui.horizontal(|ui| {
                    ui.add_space(18.0);
                    method_label(ui, r.method, &c, 34.0);
                    if self.rename_field(ui, &target) {
                        return None;
                    }
                    let text = RichText::new(r.display_name()).color(if open {
                        c.text
                    } else {
                        c.text_secondary
                    });
                    let resp = ui.add(
                        egui::Label::new(text)
                            .sense(Sense::click())
                            .selectable(false)
                            .truncate(),
                    );
                    Some(resp)
                });
                if let Some(resp) = row.inner {
                    let full = ui.interact(row.response.rect, resp.id.with("row"), Sense::click());
                    if open {
                        ui.painter().rect_filled(
                            row.response.rect.expand(1.0),
                            3.0,
                            c.hover.gamma_multiply(0.5),
                        );
                    }
                    if resp.clicked() || full.clicked() {
                        self.actions.push(Action::OpenRequest {
                            collection_id: collection_id.to_string(),
                            request_id: r.id.clone(),
                        });
                    }
                    if resp.double_clicked() {
                        self.actions
                            .push(Action::StartRename(target, r.name.clone()));
                    }
                    resp.context_menu(|ui| self.item_menu(ui, collection_id, item));
                    full.context_menu(|ui| self.item_menu(ui, collection_id, item));
                }
            }
        }
    }

    // ------------------------------------------------------------ environments

    fn environments_view(&mut self, ui: &mut Ui) {
        self.section_header_with(
            ui,
            "Environments",
            "New environment",
            Action::NewEnvironment,
            Some((
                "Import",
                "Import a Postman environment or globals file",
                Action::ImportEnvironmentFile,
            )),
        );
        let c = self.colors();
        let filter = self.sidebar_filter.to_lowercase();
        let active_tab_env = self.tabs.get(self.active).and_then(|t| match &t.kind {
            TabKind::Environment(e) => Some(e.clone()),
            _ => None,
        });
        // Globals row.
        let resp = ui.add(
            egui::Button::selectable(
                active_tab_env == Some(None),
                (
                    RichText::new(format!("{}  Globals", icon::GLOBE)).color(c.text),
                    egui::Atom::grow(),
                ),
            )
            .min_size(Vec2::new(ui.available_width(), 26.0)),
        );
        if resp.clicked() {
            self.actions.push(Action::OpenEnvironment(None));
        }
        resp.context_menu(|ui| {
            if ui.button("Open").clicked() {
                self.actions.push(Action::OpenEnvironment(None));
            }
            if ui.button("Export (Postman globals)…").clicked() {
                self.actions.push(Action::ExportEnvironment(None));
            }
        });
        ui.separator();
        if self.ws.envs.environments.is_empty() {
            ui.label(
                RichText::new(
                    "No environments yet. Environments hold sets of variables like {{baseUrl}}.",
                )
                .small()
                .color(c.text_secondary),
            );
        }
        let envs: Vec<(String, String)> = self
            .ws
            .envs
            .environments
            .iter()
            .map(|e| (e.id.clone(), e.name.clone()))
            .collect();
        egui::ScrollArea::vertical()
            .id_salt("env_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for (id, name) in envs {
                    if !filter.is_empty() && !name.to_lowercase().contains(&filter) {
                        continue;
                    }
                    let target = RenameTarget::Environment(id.clone());
                    ui.horizontal(|ui| {
                        let is_active = self.ws.envs.active.as_deref() == Some(id.as_str());
                        let mark = if is_active { icon::CHECK } else { " " };
                        if ui
                            .add(
                                egui::Button::new(RichText::new(mark).color(c.success))
                                    .frame(false)
                                    .min_size(Vec2::new(18.0, 18.0)),
                            )
                            .on_hover_text(if is_active {
                                "Active environment"
                            } else {
                                "Set as active"
                            })
                            .clicked()
                        {
                            self.actions
                                .push(Action::SetActiveEnvironment(if is_active {
                                    None
                                } else {
                                    Some(id.clone())
                                }));
                        }
                        if self.rename_field(ui, &target) {
                            return;
                        }
                        let selected = active_tab_env.as_ref() == Some(&Some(id.clone()));
                        // Leave exactly the "…" menu button's width; asking for more
                        // made the panel grow a little every frame.
                        let menu_w = ui.spacing().interact_size.y
                            + 2.0 * ui.spacing().button_padding.x
                            + ui.spacing().item_spacing.x;
                        let resp = ui.add(
                            egui::Button::selectable(
                                selected,
                                (RichText::new(&name).color(c.text), egui::Atom::grow()),
                            )
                            .truncate()
                            .min_size(Vec2::new((ui.available_width() - menu_w).max(40.0), 24.0)),
                        );
                        if resp.clicked() {
                            self.actions.push(Action::OpenEnvironment(Some(id.clone())));
                        }
                        if resp.double_clicked() {
                            self.actions
                                .push(Action::StartRename(target.clone(), name.clone()));
                        }
                        let menu = |app: &mut Self, ui: &mut Ui| {
                            if ui
                                .button(if is_active {
                                    "Deactivate"
                                } else {
                                    "Set active"
                                })
                                .clicked()
                            {
                                app.actions.push(Action::SetActiveEnvironment(if is_active {
                                    None
                                } else {
                                    Some(id.clone())
                                }));
                            }
                            if ui.button("Rename").clicked() {
                                app.actions
                                    .push(Action::StartRename(target.clone(), name.clone()));
                            }
                            if ui.button("Duplicate").clicked() {
                                app.actions.push(Action::DuplicateEnvironment(id.clone()));
                            }
                            if ui.button("Export (Postman)…").clicked() {
                                app.actions
                                    .push(Action::ExportEnvironment(Some(id.clone())));
                            }
                            ui.separator();
                            if ui.button(RichText::new("Delete").color(c.error)).clicked() {
                                app.actions
                                    .push(Action::ConfirmDeleteEnvironment(id.clone()));
                            }
                        };
                        resp.context_menu(|ui| menu(self, ui));
                        ui.menu_button(icon::DOTS_THREE, |ui| menu(self, ui));
                    });
                }
            });
    }

    // ------------------------------------------------------------ history

    fn history_view(&mut self, ui: &mut Ui) {
        let c = self.colors();
        ui.horizontal(|ui| {
            ui.label(RichText::new("History").strong().color(c.text));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if !self.ws.history.is_empty() && ui.small_button("Clear all").clicked() {
                    self.actions.push(Action::ClearHistory);
                }
            });
        });
        ui.add(
            egui::TextEdit::singleline(&mut self.sidebar_filter)
                .hint_text(format!("{} Filter", icon::MAGNIFYING_GLASS))
                .desired_width(f32::INFINITY),
        );
        ui.add_space(4.0);
        if self.ws.history.is_empty() {
            ui.label(RichText::new("Requests you send will appear here.").color(c.text_secondary));
            return;
        }
        let filter = self.sidebar_filter.to_lowercase();
        let today = chrono::Local::now().date_naive();
        let mut current_day = None;
        egui::ScrollArea::vertical()
            .id_salt("history_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for h in self.ws.history.iter().rev() {
                    if !filter.is_empty() && !h.request.url.to_lowercase().contains(&filter) {
                        continue;
                    }
                    let local = h.timestamp.with_timezone(&chrono::Local);
                    let day = local.date_naive();
                    if current_day != Some(day) {
                        current_day = Some(day);
                        let label = if day == today {
                            "Today".to_string()
                        } else if Some(day) == today.pred_opt() {
                            "Yesterday".to_string()
                        } else {
                            day.format("%B %-d, %Y").to_string()
                        };
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(label)
                                .small()
                                .strong()
                                .color(c.text_secondary),
                        );
                    }
                    let row = ui.horizontal(|ui| {
                        method_label(ui, h.request.method, &c, 34.0);
                        let url = if h.request.url.is_empty() {
                            "(no URL)"
                        } else {
                            h.request.url.as_str()
                        };
                        ui.add(
                            egui::Label::new(RichText::new(url).color(c.text))
                                .truncate()
                                .selectable(false),
                        );
                    });
                    let resp = ui.interact(
                        row.response.rect,
                        ui.scope_id().with(("hist", &h.id)),
                        Sense::click(),
                    );
                    if resp.hovered() {
                        ui.painter().rect_filled(
                            row.response.rect.expand(1.0),
                            3.0,
                            c.hover.gamma_multiply(0.5),
                        );
                    }
                    let status = h
                        .status
                        .map(|s| s.to_string())
                        .unwrap_or_else(|| "error".into());
                    let time = h
                        .time_ms
                        .map(|t| format!(" · {t:.0} ms"))
                        .unwrap_or_default();
                    let resp = resp.on_hover_text(format!(
                        "{} {}\n{} · {}{}",
                        h.request.method,
                        h.request.url,
                        local.format("%H:%M:%S"),
                        status,
                        time
                    ));
                    if resp.clicked() {
                        self.actions.push(Action::OpenHistory(h.id.clone()));
                    }
                    resp.context_menu(|ui| {
                        if ui.button("Open in new tab").clicked() {
                            self.actions.push(Action::OpenHistory(h.id.clone()));
                        }
                        if ui.button(RichText::new("Delete").color(c.error)).clicked() {
                            self.actions.push(Action::DeleteHistory(h.id.clone()));
                        }
                    });
                }
            });
    }
}

impl RustmanApp {
    /// Saved load-test runs, newest first.
    fn performance_runs_view(&mut self, ui: &mut Ui) {
        let c = self.colors();
        ui.horizontal(|ui| {
            ui.label(RichText::new("Performance runs").strong().color(c.text));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if !self.load_runs.is_empty() && ui.small_button("Clear all").clicked() {
                    self.actions.push(Action::ClearLoadRuns);
                }
            });
        });
        if crate::ui::widgets::accent_button(
            ui,
            "+ New performance test",
            &c,
            Vec2::new(ui.available_width(), 28.0),
        )
        .clicked()
        {
            self.actions.push(Action::OpenPerformance {
                collection_id: None,
                item_id: None,
            });
        }
        ui.add_space(4.0);
        if self.load_runs.is_empty() {
            ui.label(
                RichText::new("Finished performance tests are saved here.").color(c.text_secondary),
            );
            return;
        }
        let shown = self
            .tabs
            .get(self.active)
            .and_then(|t| t.perf())
            .and_then(|p| p.result.as_ref())
            .map(|r| r.id.clone());
        egui::ScrollArea::vertical()
            .id_salt("perf_runs_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for r in &self.load_runs {
                    let label = r.status_label();
                    let color = match label {
                        "passed" => c.success,
                        "stopped" => c.warning,
                        _ => c.error,
                    };
                    // Reserve the background slot so the highlight sits under the text.
                    let bg = ui.painter().add(egui::Shape::Noop);
                    let row = ui.vertical(|ui| {
                        ui.set_width(ui.available_width());
                        ui.spacing_mut().item_spacing.y = 1.0;
                        // Line 1: status dot, scenario, start time on the right.
                        ui.horizontal(|ui| {
                            let (dot, _) =
                                ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
                            ui.painter().circle_filled(dot.center(), 4.0, color);
                            let when = r
                                .started_at
                                .with_timezone(&chrono::Local)
                                .format("%b %-d, %H:%M")
                                .to_string();
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.label(RichText::new(when).small().color(c.text_secondary));
                                    ui.with_layout(
                                        egui::Layout::left_to_right(egui::Align::Center),
                                        |ui| {
                                            ui.add(
                                                egui::Label::new(
                                                    RichText::new(&r.scenario).color(c.text),
                                                )
                                                .truncate()
                                                .selectable(false),
                                            );
                                        },
                                    );
                                },
                            );
                        });
                        // Line 2: key numbers, one line, cut with … when narrow.
                        ui.horizontal(|ui| {
                            ui.add_space(14.0);
                            ui.add(
                                egui::Label::new(
                                    RichText::new(format!(
                                        "{} VUs · {:.0} req/s · p95 {}",
                                        r.vus_max,
                                        r.rps,
                                        rustman_core::load::fmt_ms(r.duration.p95)
                                    ))
                                    .small()
                                    .color(c.text_secondary),
                                )
                                .truncate()
                                .selectable(false),
                            );
                        });
                    });
                    let rect = row.response.rect.expand2(Vec2::new(2.0, 2.0));
                    let resp = ui.interact(
                        rect,
                        ui.scope_id().with(("perf_run", &r.id)),
                        Sense::click(),
                    );
                    let fill = if shown.as_deref() == Some(r.id.as_str()) {
                        Some(c.hover)
                    } else if resp.hovered() {
                        Some(c.hover.gamma_multiply(0.5))
                    } else {
                        None
                    };
                    if let Some(fill) = fill {
                        ui.painter()
                            .set(bg, egui::Shape::rect_filled(rect, 3.0, fill));
                    }
                    let resp =
                        resp.on_hover_text(format!("{} · {}", label, r.options.profile.describe()));
                    if resp.clicked() {
                        self.actions.push(Action::OpenLoadRun(r.id.clone()));
                    }
                    resp.context_menu(|ui| {
                        if ui.button("Open").clicked() {
                            self.actions.push(Action::OpenLoadRun(r.id.clone()));
                        }
                        if ui.button(RichText::new("Delete").color(c.error)).clicked() {
                            self.actions.push(Action::DeleteLoadRun(r.id.clone()));
                        }
                    });
                    ui.add_space(4.0);
                }
            });
    }
}

fn item_matches(item: &Item, filter: &str) -> bool {
    match item {
        Item::Request(r) => {
            r.display_name().to_lowercase().contains(filter)
                || r.url.to_lowercase().contains(filter)
        }
        Item::Folder(f) => {
            f.name.to_lowercase().contains(filter)
                || f.items.iter().any(|i| item_matches(i, filter))
        }
    }
}

fn collection_matches(col: &Collection, filter: &str) -> bool {
    col.name.to_lowercase().contains(filter) || col.items.iter().any(|i| item_matches(i, filter))
}
