//! Request editor: name/breadcrumb, method + URL + Send, and the sub-tabs.

use crate::app::{Action, RustmanApp};
use crate::fonts::icon;
use crate::tabs::{ReqView, RequestTab};
use crate::theme::{Colors, method_color};
use crate::ui::widgets::{form_table, kv_table, sub_tabs, var_code_edit, var_edit};
use egui::{RichText, Ui, Vec2};
use rustman_core::model::*;
use rustman_core::{VarContext, prepare};

impl RustmanApp {
    pub fn request_editor(&mut self, ui: &mut Ui, idx: usize) {
        let c = self.colors();
        let Some(tab) = self.tabs.get(idx) else {
            return;
        };
        let tab_id = tab.id;
        let collection_id = tab.request().and_then(|t| t.collection_id.clone());
        let vars = self.ws.var_context(collection_id.as_deref());
        let breadcrumb = collection_id
            .as_deref()
            .and_then(|id| self.collection_name(id))
            .map(str::to_string);
        let mut actions = Vec::new();
        let Some(t) = self.tabs[idx].request_mut() else {
            return;
        };

        // Name row.
        ui.horizontal(|ui| {
            if let Some(b) = &breadcrumb {
                ui.label(RichText::new(b).color(c.text_secondary));
                ui.label(RichText::new("/").color(c.text_secondary));
            }
            let name_width = (ui.available_width() - 200.0).clamp(120.0, 420.0);
            ui.add(
                egui::TextEdit::singleline(&mut t.request.name)
                    .id(egui::Id::unique(("req_name", tab_id)))
                    .hint_text("Untitled Request")
                    .frame(egui::Frame::NONE)
                    .font(egui::TextStyle::Heading)
                    .desired_width(name_width),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.menu_button(icon::CARET_DOWN, |ui| {
                    if ui.button("Save As…").clicked() {
                        actions.push(Action::SaveAs(idx));
                    }
                });
                let label = if t.is_dirty() {
                    format!("{} Save", icon::FLOPPY_DISK)
                } else {
                    "Save".to_owned()
                };
                if ui
                    .button(label)
                    .on_hover_text("Save (Ctrl/Cmd+S)")
                    .clicked()
                {
                    actions.push(Action::Save(idx));
                }
            });
        });
        ui.add_space(6.0);

        // Method + URL + Send.
        url_bar(ui, t, tab_id, idx, &vars, &c, &mut actions);

        // Unresolved variables warning.
        let unresolved = prepare(&t.request, &vars).unresolved;
        if !unresolved.is_empty() {
            let list = unresolved
                .iter()
                .map(|v| format!("{{{{{v}}}}}"))
                .collect::<Vec<_>>()
                .join(", ");
            ui.label(
                RichText::new(format!("{} Unresolved variable(s): {list} — define them in the active environment or Globals", icon::WARNING))
                    .small()
                    .color(c.var_unknown),
            );
        }
        ui.add_space(8.0);

        // Sub-tabs.
        let count = |n: usize| {
            if n > 0 {
                format!(" ({n})")
            } else {
                String::new()
            }
        };
        let params_n = t
            .request
            .params
            .iter()
            .filter(|p| p.enabled && !p.key.is_empty())
            .count();
        let headers_n = t
            .request
            .headers
            .iter()
            .filter(|p| p.enabled && !p.key.is_empty())
            .count();
        let auth_dot = if t.request.auth.kind != AuthKind::None {
            " •"
        } else {
            ""
        };
        let body_dot = if t.request.body.mode != BodyMode::None {
            " •"
        } else {
            ""
        };
        let items = [
            (ReqView::Params, format!("Params{}", count(params_n))),
            (ReqView::Auth, format!("Authorization{auth_dot}")),
            (ReqView::Headers, format!("Headers{}", count(headers_n))),
            (ReqView::Body, format!("Body{body_dot}")),
        ];
        sub_tabs(ui, &mut t.req_view, &items, &c);
        ui.separator();

        egui::ScrollArea::vertical()
            .id_salt(("req_scroll", tab_id))
            .auto_shrink([false, false])
            .show(ui, |ui| match t.req_view {
                ReqView::Params => {
                    ui.label(RichText::new("Query Params").small().color(c.text_secondary));
                    if kv_table(ui, ("params", tab_id), &mut t.request.params, &vars, &c, "Key", true) {
                        t.request.sync_url_from_params();
                    }
                }
                ReqView::Headers => {
                    ui.label(
                        RichText::new("Headers (Content-Type, Accept and auth headers are added automatically unless set here)")
                            .small()
                            .color(c.text_secondary),
                    );
                    kv_table(ui, ("headers", tab_id), &mut t.request.headers, &vars, &c, "Key", true);
                }
                ReqView::Auth => auth_editor(ui, &mut t.request.auth, tab_id, &vars, &c),
                ReqView::Body => body_editor(ui, &mut t.request.body, tab_id, &vars, &c),
            });
        self.actions.extend(actions);
    }
}

fn url_bar(
    ui: &mut Ui,
    t: &mut RequestTab,
    tab_id: u64,
    idx: usize,
    vars: &VarContext,
    c: &Colors,
    actions: &mut Vec<Action>,
) {
    let height = 34.0;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.spacing_mut().interact_size.y = height;
        egui::Frame::new()
            .fill(c.input)
            .stroke(egui::Stroke::new(1.0, c.border))
            .corner_radius(4.0)
            .inner_margin(egui::Margin::symmetric(4, 2))
            .show(ui, |ui| {
                ui.set_width(ui.available_width() - 110.0);
                ui.horizontal_centered(|ui| {
                    let m = t.request.method;
                    egui::ComboBox::from_id_salt(("method", tab_id))
                        .width(92.0)
                        .selected_text(
                            RichText::new(m.as_str())
                                .strong()
                                .color(method_color(m, c.dark)),
                        )
                        .show_ui(ui, |ui| {
                            for mm in Method::ALL {
                                let text = RichText::new(mm.as_str())
                                    .strong()
                                    .color(method_color(mm, c.dark));
                                ui.selectable_value(&mut t.request.method, mm, text);
                            }
                        });
                    ui.add_space(6.0);
                    ui.separator();
                    ui.add_space(6.0);
                    let before = t.request.url.clone();
                    let resp = var_edit(
                        ui,
                        egui::Id::unique(("url", tab_id)),
                        &mut t.request.url,
                        vars,
                        c,
                        "Enter URL or paste a cURL command",
                        ui.available_width(),
                    );
                    if resp.changed() {
                        let url = t.request.url.clone();
                        if url.trim_start().starts_with("curl ") && url != before {
                            actions.push(Action::ImportText(url));
                            t.request.url = before;
                        } else {
                            t.request.set_url(url);
                        }
                    }
                    if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        actions.push(Action::Send(idx));
                    }
                });
            });
        ui.add_space(8.0);
        if t.in_flight.is_some() {
            if ui
                .add_sized(
                    Vec2::new(100.0, height + 4.0),
                    egui::Button::new(RichText::new("Cancel").strong()),
                )
                .clicked()
            {
                actions.push(Action::Cancel(idx));
            }
        } else if crate::ui::widgets::accent_button(ui, "Send", c, Vec2::new(100.0, height + 4.0))
            .on_hover_text("Send (Ctrl/Cmd+Enter)")
            .clicked()
        {
            actions.push(Action::Send(idx));
        }
    });
}

fn auth_editor(ui: &mut Ui, auth: &mut Auth, tab_id: u64, vars: &VarContext, c: &Colors) {
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(240.0);
            ui.label(RichText::new("Auth Type").small().color(c.text_secondary));
            egui::ComboBox::from_id_salt(("auth_kind", tab_id))
                .width(220.0)
                .selected_text(auth_label(auth.kind))
                .show_ui(ui, |ui| {
                    for k in [
                        AuthKind::None,
                        AuthKind::Basic,
                        AuthKind::Bearer,
                        AuthKind::ApiKey,
                    ] {
                        ui.selectable_value(&mut auth.kind, k, auth_label(k));
                    }
                });
            ui.add_space(6.0);
            let help = match auth.kind {
                AuthKind::None => "This request does not use any authorization.",
                AuthKind::Basic => {
                    "Sends an Authorization: Basic header built from the username and password."
                }
                AuthKind::Bearer => "Sends an Authorization: Bearer header with the token.",
                AuthKind::ApiKey => "Sends the key/value pair as a header or a query parameter.",
            };
            ui.label(RichText::new(help).small().color(c.text_secondary));
        });
        ui.separator();
        ui.vertical(|ui| {
            let w = (ui.available_width() - 140.0).clamp(200.0, 520.0);
            egui::Grid::new(("auth_grid", tab_id))
                .num_columns(2)
                .spacing([12.0, 8.0])
                .show(ui, |ui| match auth.kind {
                    AuthKind::None => {}
                    AuthKind::Basic => {
                        ui.label("Username");
                        var_edit(
                            ui,
                            egui::Id::unique(("au", tab_id)),
                            &mut auth.basic_username,
                            vars,
                            c,
                            "Username",
                            w,
                        );
                        ui.end_row();
                        ui.label("Password");
                        var_edit(
                            ui,
                            egui::Id::unique(("ap", tab_id)),
                            &mut auth.basic_password,
                            vars,
                            c,
                            "Password",
                            w,
                        );
                        ui.end_row();
                    }
                    AuthKind::Bearer => {
                        ui.label("Token");
                        var_edit(
                            ui,
                            egui::Id::unique(("at", tab_id)),
                            &mut auth.bearer_token,
                            vars,
                            c,
                            "Token",
                            w,
                        );
                        ui.end_row();
                    }
                    AuthKind::ApiKey => {
                        ui.label("Key");
                        var_edit(
                            ui,
                            egui::Id::unique(("ak", tab_id)),
                            &mut auth.api_key_name,
                            vars,
                            c,
                            "Key",
                            w,
                        );
                        ui.end_row();
                        ui.label("Value");
                        var_edit(
                            ui,
                            egui::Id::unique(("av", tab_id)),
                            &mut auth.api_key_value,
                            vars,
                            c,
                            "Value",
                            w,
                        );
                        ui.end_row();
                        ui.label("Add to");
                        egui::ComboBox::from_id_salt(("aloc", tab_id))
                            .selected_text(match auth.api_key_location {
                                ApiKeyLocation::Header => "Header",
                                ApiKeyLocation::Query => "Query Params",
                            })
                            .show_ui(ui, |ui| {
                                ui.selectable_value(
                                    &mut auth.api_key_location,
                                    ApiKeyLocation::Header,
                                    "Header",
                                );
                                ui.selectable_value(
                                    &mut auth.api_key_location,
                                    ApiKeyLocation::Query,
                                    "Query Params",
                                );
                            });
                        ui.end_row();
                    }
                });
        });
    });
}

pub fn auth_label(k: AuthKind) -> &'static str {
    match k {
        AuthKind::None => "No Auth",
        AuthKind::Basic => "Basic Auth",
        AuthKind::Bearer => "Bearer Token",
        AuthKind::ApiKey => "API Key",
    }
}

fn body_editor(ui: &mut Ui, body: &mut Body, tab_id: u64, vars: &VarContext, c: &Colors) {
    ui.horizontal(|ui| {
        for (mode, label) in [
            (BodyMode::None, "none"),
            (BodyMode::FormData, "form-data"),
            (BodyMode::UrlEncoded, "x-www-form-urlencoded"),
            (BodyMode::Raw, "raw"),
        ] {
            ui.radio_value(&mut body.mode, mode, label);
        }
        if body.mode == BodyMode::Raw {
            egui::ComboBox::from_id_salt(("raw_lang", tab_id))
                .width(80.0)
                .selected_text(RichText::new(body.raw_language.label()).color(c.accent))
                .show_ui(ui, |ui| {
                    for l in RawLanguage::ALL {
                        ui.selectable_value(&mut body.raw_language, l, l.label());
                    }
                });
            if body.raw_language == RawLanguage::Json
                && ui.small_button("Beautify").clicked()
                && let Some(p) = crate::ui::highlight::pretty_json(&body.raw)
            {
                body.raw = p;
            }
        }
    });
    ui.add_space(6.0);
    match body.mode {
        BodyMode::None => {
            ui.add_space(20.0);
            ui.vertical_centered(|ui| {
                ui.label(
                    RichText::new("This request does not have a body").color(c.text_secondary),
                );
            });
        }
        BodyMode::Raw => {
            var_code_edit(
                ui,
                egui::Id::unique(("raw_body", tab_id)),
                &mut body.raw,
                vars,
                c,
                12,
            );
        }
        BodyMode::UrlEncoded => {
            kv_table(
                ui,
                ("urlenc", tab_id),
                &mut body.urlencoded,
                vars,
                c,
                "Key",
                false,
            );
        }
        BodyMode::FormData => {
            form_table(ui, ("formdata", tab_id), &mut body.form_data, vars, c);
        }
    }
}
