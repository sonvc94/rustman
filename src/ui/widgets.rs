//! Reusable widgets: variable-aware text fields, key/value tables, sub-tab bars.

use crate::theme::{Colors, method_color};
use crate::ui::highlight::vars_job;
use egui::{
    Color32, ColorImage, FontId, Galley, Id, Image, Response, RichText, Role, Sense, TextEdit,
    TextureFilter, TextureHandle, TextureOptions, Ui, Vec2, WidgetInfo, vec2,
};
use rustman_core::model::{FormField, FormFieldKind, KeyValue, Method};
use rustman_core::{VarContext, vars::find_vars};

/// Short method label used in lists ("DEL" for DELETE, ...).
pub fn method_short(m: Method) -> &'static str {
    match m {
        Method::Delete => "DEL",
        Method::Options => "OPT",
        other => other.as_str(),
    }
}

pub fn method_label(ui: &mut Ui, m: Method, colors: &Colors, width: f32) -> Response {
    let text = RichText::new(method_short(m))
        .size(10.5)
        .strong()
        .color(method_color(m, colors.dark))
        .monospace();
    ui.add_sized([width, 18.0], egui::Label::new(text).selectable(false))
}

/// Builds the hover text describing the variables used in `text`.
fn vars_tooltip(text: &str, vars: &VarContext) -> Option<String> {
    let refs = find_vars(text);
    if refs.is_empty() {
        return None;
    }
    let mut lines = Vec::new();
    for r in refs {
        let line = match (
            vars.lookup(&r.name),
            rustman_core::dynamic::describe(&r.name),
        ) {
            (Some(v), _) => format!("{{{{{}}}}} = {}", r.name, v),
            (None, Some(d)) => format!(
                "{{{{{}}}}} is a dynamic variable: {d}, generated fresh on every send",
                r.name
            ),
            (None, None) => format!(
                "{{{{{}}}}} is not defined in the active environment, collection or globals",
                r.name
            ),
        };
        if !lines.contains(&line) {
            lines.push(line);
        }
    }
    Some(lines.join("\n"))
}

/// Single-line text field that colours `{{variables}}` (unknown ones red).
pub fn var_edit(
    ui: &mut Ui,
    id: Id,
    text: &mut String,
    vars: &VarContext,
    colors: &Colors,
    hint: &str,
    width: f32,
) -> Response {
    let font = egui::TextStyle::Body.resolve(ui.style());
    let mut layouter = |ui: &Ui, buf: &dyn egui::TextBuffer, wrap: f32| {
        let job = vars_job(buf.as_str(), vars, colors, font.clone(), wrap);
        ui.ctx().fonts_mut(|f| f.layout_job(job))
    };
    let resp = ui.add(
        TextEdit::singleline(text)
            .id(id)
            .hint_text(hint)
            .desired_width(width)
            .layouter(&mut layouter),
    );
    match vars_tooltip(text, vars) {
        Some(tip) => resp.on_hover_text(tip),
        None => resp,
    }
}

/// Multi-line code editor with variable highlighting.
pub fn var_code_edit(
    ui: &mut Ui,
    id: Id,
    text: &mut String,
    vars: &VarContext,
    colors: &Colors,
    rows: usize,
) -> Response {
    let font = egui::TextStyle::Monospace.resolve(ui.style());
    let mut layouter = |ui: &Ui, buf: &dyn egui::TextBuffer, wrap: f32| {
        let job = vars_job(buf.as_str(), vars, colors, font.clone(), wrap);
        ui.ctx().fonts_mut(|f| f.layout_job(job))
    };
    ui.add(
        TextEdit::multiline(text)
            .id(id)
            .code_editor()
            .desired_rows(rows)
            .desired_width(f32::INFINITY)
            .lock_focus(true)
            .layouter(&mut layouter),
    )
}

/// A row of selectable labels with an accent underline under the current one.
pub fn sub_tabs<T: PartialEq + Copy>(
    ui: &mut Ui,
    current: &mut T,
    items: &[(T, String)],
    colors: &Colors,
) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 18.0;
        for (value, label) in items {
            let selected = *current == *value;
            let text = RichText::new(label.as_str()).color(if selected {
                colors.text
            } else {
                colors.text_secondary
            });
            let resp = ui.add(
                egui::Label::new(text)
                    .sense(Sense::click())
                    .selectable(false),
            );
            let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
            if selected {
                let r = resp.rect;
                ui.painter().line_segment(
                    [
                        egui::pos2(r.left(), r.bottom() + 4.0),
                        egui::pos2(r.right(), r.bottom() + 4.0),
                    ],
                    egui::Stroke::new(2.0, colors.accent),
                );
            }
            if resp.clicked() && !selected {
                *current = *value;
                changed = true;
            }
        }
    });
    ui.add_space(4.0);
    changed
}

/// Column widths for a key/value table filling `total` width.
fn columns(total: f32, with_description: bool) -> (f32, f32, f32) {
    let fixed = 28.0 + 28.0 + 24.0;
    let free = (total - fixed).max(240.0);
    if with_description {
        (free * 0.3, free * 0.4, free * 0.3)
    } else {
        (free * 0.42, free * 0.58, 0.0)
    }
}

fn header_cell(ui: &mut Ui, text: &str, width: f32, colors: &Colors) {
    ui.add_sized(
        [width, 20.0],
        egui::Label::new(
            RichText::new(text)
                .small()
                .strong()
                .color(colors.text_secondary),
        ),
    );
}

/// Editable key/value table with an always-present empty row at the end.
/// Returns true when anything changed.
pub fn kv_table(
    ui: &mut Ui,
    id_salt: impl egui::AsIdSalt,
    rows: &mut Vec<KeyValue>,
    vars: &VarContext,
    colors: &Colors,
    key_label: &str,
    with_description: bool,
) -> bool {
    let id = ui.make_persistent_id(id_salt);
    let mut changed = false;
    let mut remove = None;
    let (kw, vw, dw) = columns(ui.available_width(), with_description);
    egui::Grid::new(id)
        .num_columns(5)
        .spacing([4.0, 4.0])
        .show(ui, |ui| {
            ui.label("");
            header_cell(ui, key_label, kw, colors);
            header_cell(ui, "Value", vw, colors);
            if with_description {
                header_cell(ui, "Description", dw, colors);
            }
            ui.label("");
            ui.end_row();

            // Existing rows plus one "ghost" row; typing into the ghost row
            // appends a real row with the same widget ids, so focus is kept.
            let mut ghost: KeyValue =
                ui.data_mut(|d| d.get_temp(id.with("ghost")).unwrap_or_default());
            let n = rows.len();
            #[allow(clippy::needless_range_loop)] // index n is the ghost row
            for i in 0..=n {
                let is_ghost = i == n;
                let row = if is_ghost { &mut ghost } else { &mut rows[i] };
                if is_ghost {
                    ui.add_enabled(false, egui::Checkbox::without_text(&mut false));
                } else if ui.checkbox(&mut row.enabled, "").changed() {
                    changed = true;
                }
                let rk = var_edit(
                    ui,
                    id.with((i, "k")),
                    &mut row.key,
                    vars,
                    colors,
                    key_label,
                    kw,
                );
                let rv = var_edit(
                    ui,
                    id.with((i, "v")),
                    &mut row.value,
                    vars,
                    colors,
                    "Value",
                    vw,
                );
                let mut edited = rk.changed() || rv.changed();
                if with_description {
                    edited |= ui
                        .add(
                            TextEdit::singleline(&mut row.description)
                                .id(id.with((i, "d")))
                                .hint_text("Description")
                                .desired_width(dw),
                        )
                        .changed();
                }
                if is_ghost {
                    ui.label("");
                } else if ui
                    .add(
                        egui::Button::new(RichText::new("×").color(colors.text_secondary))
                            .frame(false),
                    )
                    .on_hover_text("Remove")
                    .clicked()
                {
                    remove = Some(i);
                }
                ui.end_row();
                if edited {
                    changed = true;
                }
            }
            if !ghost.is_blank() || !ghost.description.is_empty() {
                ghost.enabled = true;
                rows.push(std::mem::take(&mut ghost));
                changed = true;
            }
            ui.data_mut(|d| d.insert_temp(id.with("ghost"), ghost));
        });
    if let Some(i) = remove {
        rows.remove(i);
        changed = true;
    }
    changed
}

/// Multipart form table: like [`kv_table`] plus a Text/File type selector.
pub fn form_table(
    ui: &mut Ui,
    id_salt: impl egui::AsIdSalt,
    rows: &mut Vec<FormField>,
    vars: &VarContext,
    colors: &Colors,
) -> bool {
    let id = ui.make_persistent_id(id_salt);
    let mut changed = false;
    let mut remove = None;
    let total = ui.available_width();
    let free = (total - 28.0 - 28.0 - 80.0 - 40.0).max(240.0);
    let (kw, vw) = (free * 0.4, free * 0.6);
    egui::Grid::new(id)
        .num_columns(5)
        .spacing([4.0, 4.0])
        .show(ui, |ui| {
            ui.label("");
            header_cell(ui, "Key", kw, colors);
            header_cell(ui, "Type", 70.0, colors);
            header_cell(ui, "Value", vw, colors);
            ui.label("");
            ui.end_row();
            let mut ghost: FormField =
                ui.data_mut(|d| d.get_temp(id.with("ghost")).unwrap_or_default());
            let n = rows.len();
            #[allow(clippy::needless_range_loop)] // index n is the ghost row
            for i in 0..=n {
                let is_ghost = i == n;
                let row = if is_ghost { &mut ghost } else { &mut rows[i] };
                if is_ghost {
                    ui.add_enabled(false, egui::Checkbox::without_text(&mut false));
                } else if ui.checkbox(&mut row.enabled, "").changed() {
                    changed = true;
                }
                changed |= var_edit(ui, id.with((i, "k")), &mut row.key, vars, colors, "Key", kw)
                    .changed();
                let before = row.kind;
                egui::ComboBox::from_id_salt(id.with((i, "t")))
                    .width(70.0)
                    .selected_text(match row.kind {
                        FormFieldKind::Text => "Text",
                        FormFieldKind::File => "File",
                    })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut row.kind, FormFieldKind::Text, "Text");
                        ui.selectable_value(&mut row.kind, FormFieldKind::File, "File");
                    });
                if row.kind != before {
                    changed = true;
                    if is_ghost && ghost.key.is_empty() {
                        ghost.key = "file".into();
                    }
                }
                let row = if is_ghost { &mut ghost } else { &mut rows[i] };
                match row.kind {
                    FormFieldKind::Text => {
                        changed |= var_edit(
                            ui,
                            id.with((i, "v")),
                            &mut row.value,
                            vars,
                            colors,
                            "Value",
                            vw,
                        )
                        .changed();
                    }
                    FormFieldKind::File => {
                        ui.horizontal(|ui| {
                            ui.set_width(vw);
                            if ui.button("Select file…").clicked()
                                && let Some(path) =
                                    crate::automation::pick_file(rfd::FileDialog::new())
                            {
                                row.value = path.to_string_lossy().into_owned();
                                changed = true;
                            }
                            let shown = if row.value.is_empty() {
                                "No file selected".to_string()
                            } else {
                                row.value.clone()
                            };
                            ui.add(
                                egui::Label::new(RichText::new(shown).color(colors.text_secondary))
                                    .truncate(),
                            );
                        });
                    }
                }
                if is_ghost {
                    ui.label("");
                } else if ui
                    .add(
                        egui::Button::new(RichText::new("×").color(colors.text_secondary))
                            .frame(false),
                    )
                    .on_hover_text("Remove")
                    .clicked()
                {
                    remove = Some(i);
                }
                ui.end_row();
            }
            if !ghost.key.is_empty() || !ghost.value.is_empty() {
                ghost.enabled = true;
                rows.push(std::mem::take(&mut ghost));
                changed = true;
            }
            ui.data_mut(|d| d.insert_temp(id.with("ghost"), ghost));
        });
    if let Some(i) = remove {
        rows.remove(i);
        changed = true;
    }
    changed
}

/// A filled accent-coloured button.
pub fn accent_button(ui: &mut Ui, text: &str, colors: &Colors, size: Vec2) -> Response {
    ui.add_sized(
        size,
        egui::Button::new(RichText::new(text).strong().color(colors.on_accent)).fill(colors.accent),
    )
}

/// Draws the Rustman logo: the "R" tile of the window and bundle icons.
pub fn logo(ui: &mut Ui, size: f32) -> Response {
    let id = Id::unique("rustman-logo");
    let cached: Option<TextureHandle> = ui.ctx().data(|d| d.get_temp(id));
    let texture = cached.unwrap_or_else(|| {
        let icon = crate::app_icon();
        let image = ColorImage::from_rgba_unmultiplied(
            [icon.width as usize, icon.height as usize],
            &icon.rgba,
        );
        // Mipmaps: the 256 px icon is drawn at a small fraction of its size.
        let options = TextureOptions::LINEAR.with_mipmap_mode(Some(TextureFilter::Linear));
        let texture = ui.ctx().load_texture("rustman-logo", image, options);
        ui.ctx().data_mut(|d| d.insert_temp(id, texture.clone()));
        texture
    });
    ui.add(Image::new(&texture).fit_to_exact_size(Vec2::splat(size)))
}

const APP_NAME_SIZE: f32 = 15.0;
const BYLINE_SIZE: f32 = APP_NAME_SIZE / 2.0;

/// The header title: "Rustman", then "(by sonvc)" at half the size on the
/// same baseline (a `LayoutJob` can only align mixed sizes by row edges).
pub fn app_title(ui: &mut Ui, color: Color32) -> Response {
    let layout = |text: &str, size| {
        let font = FontId::proportional(size);
        ui.painter().layout_no_wrap(text.to_owned(), font, color)
    };
    let name = layout("Rustman ", APP_NAME_SIZE);
    let byline = layout("(by sonvc)", BYLINE_SIZE);
    let baseline = |g: &Galley| g.rows[0].pos.y + g.rows[0].glyphs[0].pos.y;
    let offset = vec2(name.size().x, baseline(&name) - baseline(&byline));

    let size = vec2(name.size().x + byline.size().x, name.size().y);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::hover());
    resp.widget_info(|| WidgetInfo::labeled(Role::Label, true, "Rustman (by sonvc)"));
    ui.painter().galley(rect.min, name, color);
    ui.painter().galley(rect.min + offset, byline, color);
    resp
}
