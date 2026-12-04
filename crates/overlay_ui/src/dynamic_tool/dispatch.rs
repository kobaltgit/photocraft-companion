use super::{rhai_bridge, DynamicToolEngine, DynamicValue};

impl DynamicToolEngine {
    pub fn dispatch_session_colors(&mut self, fg: &str, bg: &str) -> bool {
        let fg_lower = fg.to_lowercase();
        let bg_lower = bg.to_lowercase();

        {
            if let Ok(mut guard) = self.echo_guard.lock() {
                if let Some((last_fg, last_bg)) = guard.as_ref() {
                    if last_fg == &fg_lower && last_bg == &bg_lower {
                        return false;
                    }
                }
                *guard = Some((fg_lower.clone(), bg_lower.clone()));
            }
        }

        let mut any_updated = false;
        for (id, state) in &mut self.states {
            if !state.is_open {
                continue;
            }
            let is_subscribed = self
                .manifests
                .get(id)
                .and_then(|m| m.interactive_ui.as_ref())
                .map(|u| {
                    u.ipc_subscriptions
                        .iter()
                        .any(|s| s == core_contracts::IPC_SUB_SESSION_COLORS)
                })
                .unwrap_or(false);

            if is_subscribed {
                if let Some(ast) = self.rhai_asts.get(id) {
                    let rhai_state = state.to_rhai_map();
                    let res: std::result::Result<rhai::Map, _> = self.rhai_engine.call_fn(
                        &mut rhai::Scope::new(),
                        ast,
                        "on_session_colors",
                        (fg_lower.clone(), bg_lower.clone(), rhai_state),
                    );
                    if let Ok(updated_state) = res {
                        state.update_from_rhai_map(updated_state);
                        any_updated = true;
                    }
                }
            }
        }
        any_updated
    }

    pub fn dispatch_selection_state(
        &mut self,
        has_selection: bool,
        selection_bounds: Option<[i32; 4]>,
    ) -> bool {
        let mut any_updated = false;
        for (id, state) in &mut self.states {
            if !state.is_open {
                continue;
            }
            let is_subscribed = self
                .manifests
                .get(id)
                .and_then(|m| m.interactive_ui.as_ref())
                .map(|u| {
                    u.ipc_subscriptions
                        .iter()
                        .any(|s| s == core_contracts::IPC_SUB_SELECTION_STATE)
                })
                .unwrap_or(false);

            if is_subscribed {
                let prev_has = state.values.get("has_selection").and_then(|v| v.as_bool());
                let prev_bounds = state
                    .values
                    .get("selection_bounds")
                    .and_then(|v| v.as_int_list());
                let new_bounds_vec: Option<Vec<i64>> = selection_bounds
                    .map(|b| vec![b[0] as i64, b[1] as i64, b[2] as i64, b[3] as i64]);

                let has_changed = prev_has != Some(has_selection);
                let bounds_changed = match (&prev_bounds, &new_bounds_vec) {
                    (Some(pb), Some(nb)) => *pb != nb.as_slice(),
                    (None, None) => false,
                    _ => true,
                };

                if has_changed || bounds_changed {
                    state.values.insert(
                        "has_selection".to_string(),
                        DynamicValue::Bool(has_selection),
                    );
                    if let Some(b) = new_bounds_vec {
                        state
                            .values
                            .insert("selection_bounds".to_string(), DynamicValue::IntList(b));
                    } else {
                        state.values.remove("selection_bounds");
                    }
                    any_updated = true;

                    if let Some(ast) = self.rhai_asts.get(id) {
                        let rhai_state = state.to_rhai_map();
                        let bounds_dynamic: rhai::Dynamic = match selection_bounds {
                            Some(b) => {
                                let arr: rhai::Array = b
                                    .iter()
                                    .map(|&n| rhai::Dynamic::from(n as rhai::INT))
                                    .collect();
                                rhai::Dynamic::from_array(arr)
                            }
                            None => rhai::Dynamic::UNIT,
                        };

                        let res: std::result::Result<rhai::Map, _> = self.rhai_engine.call_fn(
                            &mut rhai::Scope::new(),
                            ast,
                            "on_selection_state",
                            (has_selection, bounds_dynamic, rhai_state.clone()),
                        );

                        let final_res = match res {
                            Ok(updated) => Ok(updated),
                            Err(_) => self.rhai_engine.call_fn(
                                &mut rhai::Scope::new(),
                                ast,
                                "on_selection_state",
                                (has_selection, rhai_state),
                            ),
                        };

                        if let Ok(updated_state) = final_res {
                            state.update_from_rhai_map(updated_state);
                        }
                    }
                }
            }
        }
        any_updated
    }

    pub fn dispatch_document_revision(&mut self, revision: u64) -> bool {
        let mut any_updated = false;
        for (id, state) in &mut self.states {
            let is_subscribed = self
                .manifests
                .get(id)
                .and_then(|m| m.interactive_ui.as_ref())
                .map(|u| {
                    u.ipc_subscriptions
                        .iter()
                        .any(|s| s == core_contracts::IPC_SUB_DOCUMENT_REVISION)
                })
                .unwrap_or(false);

            if is_subscribed {
                let prev_rev = state
                    .values
                    .get("revision")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0) as u64;
                if revision > prev_rev {
                    state.values.insert(
                        "revision".to_string(),
                        DynamicValue::Number(revision as f64),
                    );
                    any_updated = true;

                    if let Some(ast) = self.rhai_asts.get(id) {
                        let rhai_state = state.to_rhai_map();
                        let res: std::result::Result<rhai::Map, _> = self.rhai_engine.call_fn(
                            &mut rhai::Scope::new(),
                            ast,
                            "on_revision",
                            (revision as rhai::INT, rhai_state),
                        );
                        if let Ok(updated_state) = res {
                            state.update_from_rhai_map(updated_state);
                        }
                    }
                }
            }
        }
        any_updated
    }

    pub fn execute_script_state_change(&mut self, plugin_id: &str) {
        if let Some(ast) = self.rhai_asts.get(plugin_id) {
            if let Some(state) = self.states.get_mut(plugin_id) {
                rhai_bridge::execute_script_state_change(&self.rhai_engine, ast, state);
            }
        } else if let Some(state) = self.states.get_mut(plugin_id) {
            let action_keys: Vec<String> = state
                .values
                .iter()
                .filter_map(|(k, v)| {
                    if k.starts_with("action_") && v.as_bool() == Some(true) {
                        Some(k.clone())
                    } else {
                        None
                    }
                })
                .collect();
            for key in action_keys {
                state.values.insert(key, DynamicValue::Bool(false));
            }
        }
    }
}
