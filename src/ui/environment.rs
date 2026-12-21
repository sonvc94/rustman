//! Environment / Globals editor tab.

use crate::app::{Action, RustmanApp};
use crate::fonts::icon;
use crate::ui::widgets::kv_table;
use egui::{Frame, Margin, RichText, Ui};
use rustman_core::VarContext;

impl RustmanApp {
    pub fn environment_editor(&mut self, ui: &mut Ui, env: Option<String>) {
        let c = self.colors();
        let active = self.ws.envs.active.clone();
        let mut changed = false;
        let mut actions = Vec::new();
        // Variables never reference the table being edited for highlighting,
        // so the whole context is used to show which nested refs resolve.
        let vars: VarContext = self.ws.var_context(None);
        Frame::new().inner_margin(Margin::symmetric(20, 14)).show(ui, |ui| {
            let (title, rows, id) = match &env {
                None => ("Globals".to_string(), &mut self.ws.envs.globals, "globals".to_string()),
                Some(id) => match self.ws.envs.environments.iter_mut().find(|e| &e.id == id) {
                    Some(e) => (e.name.clone(), &mut e.variables, id.clone()),
                    None => {
                        ui.label("This environment no longer exists.");
                        return;
                    }
                },
            };
            ui.horizontal(|ui| {
                ui.heading(RichText::new(&title).color(c.text));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Export").on_hover_text("Save as a Postman environment / globals JSON file").clicked() {
                        actions.push(Action::ExportEnvironment(env.clone()));
                    }
                    if let Some(id) = &env {
                        let is_active = active.as_deref() == Some(id.as_str());
                        if is_active {
                            ui.label(RichText::new(format!("{} Active", icon::CHECK)).color(c.success));
                        } else if ui.button("Set active").clicked() {
                            actions.push(Action::SetActiveEnvironment(Some(id.clone())));
                        }
                    }
                });
            });
            let help = if env.is_none() {
                "Global variables are available in every request. Environment and collection variables override them."
            } else {
                "Use variables as {{name}} in the URL, params, headers, body and auth. Values here override collection variables and globals."
            };
            ui.label(RichText::new(help).small().color(c.text_secondary));
            ui.add_space(8.0);
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                changed = kv_table(ui, ("env_vars", &id), rows, &vars, &c, "Variable", true);
            });
        });
        if changed {
            self.envs_dirty = true;
            self.envs_edited_at = Some(std::time::Instant::now());
        }
        self.actions.extend(actions);
    }
}
