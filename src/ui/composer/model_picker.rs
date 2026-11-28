//! Compact 3-column Model Picker popover (`556x345px`) matching real T3 Code 1:1
//! (`t3code-model-picker-efforts.png`):
//! - Left `44px` provider rail: pinned filled `Star` Favorites icon + `border_b` hairline,
//!   followed by scrollable enabled providers only (`p.enabled && (p.installed || !p.models.is_empty())`)
//!   with crisp `2px` vertical active indicator bar and dimmed state for unavailable providers.
//! - Middle column: `36px` borderless `Search models...` with `1.5px` blue bottom underline +
//!   scrollable clean borderless model rows (`✓` inline beside selected model name, collapsible
//!   sub-provider & legacy groups, hover star favorite toggle).
//! - Right `192px` Effort column: `36px` header (`Effort` left, selected model short name right)
//!   with bottom divider aligned flush with the blue search underline + dynamic per-model
//!   `reasoning_efforts` rows (`Default` tag + `✓` checkmark, or `"No effort levels"` when empty).
//! - Bottom footer: `[Standard | ⚡ Fast]` segmented toggle on bottom-left (when `supports_fast`)
//!   and `[lock] Supervised ^` on bottom-right toggling a real selectable 4-mode permissions popover.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashSet};

use rune::{Color, Cursor, El, Icon, ScrollSpec, col, el, icon, row, text};
use rune_kit::{ScrollBar, TextInput};

use crate::ui::state::{
    ModelVm, PermissionMode, ProviderHealthStatus, ProviderVm, SettingsCategory, UiAction, UiState,
};
use crate::ui::theme::{
    ResolvedTheme, dialog_shadows, icons, layout, provider_brand_color, radii,
};

/// Filled star icon matching the top-left Favorites rail button in `t3code-model-picker-efforts.png`.
static STAR_FILLED: Icon = Icon {
    name: "star-filled",
    view: 24.0,
    body: r#"<polygon points="12 2 15.09 8.26 22 9.27 17 14.14 18.18 21.02 12 17.77 5.82 21.02 7 14.14 2 9.27 8.91 8.26 12 2" fill="currentColor" stroke="currentColor" stroke-width="1.5" stroke-linejoin="round"/>"#,
};

/// Lightning bolt icon for the bottom-left `[Standard | ⚡ Fast]` speed toggle.
static ZAP_ICON: Icon = Icon {
    name: "zap-fast",
    view: 24.0,
    body: r#"<polygon points="13 2 3 14 12 14 11 22 21 10 12 10 13 2" fill="currentColor"/>"#,
};

thread_local! {
    /// Collapsed sub-provider group keys (`"<provider>:<sub_provider>"`).
    static COLLAPSED_SUB_GROUPS: RefCell<HashSet<String>> = RefCell::new(HashSet::new());
    /// Expanded legacy group keys (`"<filter_key>"`), collapsed by default.
    static EXPANDED_LEGACY_GROUPS: RefCell<HashSet<String>> = RefCell::new(HashSet::new());
}

/// Returns `true` when a provider belongs in the Model Picker's left rail (matches `t3code`
/// `isProviderInstancePickerVisible`: enabled AND installed or has discovered models).
pub fn is_picker_visible_provider(p: &ProviderVm) -> bool {
    p.enabled && (p.installed || !p.models.is_empty())
}

/// Return the dynamic effort IDs advertised by a model (checking top-level then capabilities).
pub fn model_effort_ids(model: &ModelVm) -> &[String] {
    if !model.reasoning_efforts.is_empty() {
        &model.reasoning_efforts
    } else {
        &model.capabilities.reasoning_efforts
    }
}

/// Return whether a model supports fast mode.
pub fn model_supports_fast(model: &ModelVm) -> bool {
    model.supports_fast || model.capabilities.supports_fast
}

/// Return the model's default effort ID, if any.
pub fn model_default_effort(model: &ModelVm) -> Option<&str> {
    model
        .default_effort
        .as_deref()
        .or(model.capabilities.default_effort.as_deref())
}

/// Look up the currently active `ModelVm` from `state.providers`.
pub fn active_model_vm(state: &UiState) -> Option<&ModelVm> {
    state
        .providers
        .iter()
        .find(|p| p.id == state.composer.provider_id)
        .and_then(|p| p.models.iter().find(|m| m.id == state.composer.model_id))
}

/// Humanize a raw provider reasoning effort ID into the display label shown in `t3code`.
pub fn humanize_effort_label(id: &str) -> String {
    match id.trim().to_ascii_lowercase().as_str() {
        "off" => "Off".to_string(),
        "none" => "None".to_string(),
        "minimal" => "Minimal".to_string(),
        "low" => "Low".to_string(),
        "medium" | "med" => "Medium".to_string(),
        "high" => "High".to_string(),
        "xhigh" | "extra_high" | "extra-high" => "Extra High".to_string(),
        "max" => "Max".to_string(),
        "ultrathink" => "Ultrathink".to_string(),
        other if !other.is_empty() => {
            let mut chars = other.chars();
            match chars.next() {
                Some(first) => {
                    let mut out = String::with_capacity(other.len());
                    for c in first.to_uppercase() {
                        out.push(c);
                    }
                    out.push_str(chars.as_str());
                    out
                }
                None => String::new(),
            }
        }
        _ => String::new(),
    }
}

/// Render the compact 3-column Model Picker popover matching `t3code-model-picker-efforts.png`.
pub fn model_picker_popover_view(state: &UiState, theme: &ResolvedTheme) -> Option<El> {
    if !state.composer.model_picker_open {
        return None;
    }

    let p = &theme.palette;
    let ty = &theme.ty;

    let visible_providers: Vec<&ProviderVm> = state
        .providers
        .iter()
        .filter(|prov| is_picker_visible_provider(prov))
        .collect();

    let has_any_favorites = visible_providers
        .iter()
        .any(|prov| prov.models.iter().any(|m| m.visible && m.enabled && m.favorite));

    // Resolve default rail selection: explicit filter -> active ready provider -> favorites (if non-empty) -> first visible provider.
    let explicit_filter = state.composer.model_picker_provider_filter.as_deref();
    let active_filter: Option<&str> = match explicit_filter {
        Some("__favorites__") => Some("__favorites__"),
        Some(fp) if visible_providers.iter().any(|prov| prov.id == fp) => Some(fp),
        _ => {
            if visible_providers
                .iter()
                .any(|prov| prov.id == state.composer.provider_id)
            {
                Some(state.composer.provider_id.as_str())
            } else if has_any_favorites {
                Some("__favorites__")
            } else {
                visible_providers.first().map(|prov| prov.id.as_str())
            }
        }
    };

    let search_q = state
        .composer
        .model_picker_search
        .text
        .trim()
        .to_ascii_lowercase();

    // 1. Left `44px` icon-only vertical provider rail (pinned Star + hairline + scrollable providers)
    let fav_active = active_filter == Some("__favorites__");
    let fav_header = col()
        .w_full()
        .h(38.0)
        .items_center()
        .justify_center()
        .border_sides([0.0, 0.0, 1.0, 0.0], p.border)
        .child(rail_icon_btn(
            "mp-prov-fav".to_string(),
            "Favorite models",
            &STAR_FILLED,
            p.text,
            fav_active,
            1.0,
            theme,
            |s: &mut UiState| {
                let next = if s.composer.model_picker_provider_filter.as_deref()
                    == Some("__favorites__")
                {
                    None
                } else {
                    Some("__favorites__".to_string())
                };
                s.dispatch(UiAction::SetModelPickerProviderFilter(next));
            },
        ));

    let mut rail_scroll_list = col()
        .key("mp-provider-rail-list")
        .w_full()
        .py(6.0)
        .gap(4.0)
        .items_center();

    for prov in &visible_providers {
        let active = active_filter == Some(prov.id.as_str());
        let pid = prov.id.clone();
        let brand = provider_brand_color(&prov.id, theme.mode);
        let ready = prov.status == ProviderHealthStatus::Ready;
        let opacity = if ready { 1.0 } else { 0.45 };
        let label = if ready {
            format!("Filter by {}", prov.name)
        } else {
            format!("{} ({})", prov.name, prov.auth_label)
        };
        rail_scroll_list = rail_scroll_list.child(rail_icon_btn(
            format!("mp-prov-{}", prov.id),
            label,
            icons::provider_icon(&prov.id),
            brand,
            active,
            opacity,
            theme,
            move |s: &mut UiState| {
                s.dispatch(UiAction::SetModelPickerProviderFilter(Some(pid.clone())));
            },
        ));
    }

    let provider_rail = col()
        .key("mp-provider-rail")
        .w(layout::MODEL_PICKER_RAIL_W)
        .h_full()
        .border_sides([0.0, 1.0, 0.0, 0.0], p.border)
        .child(fav_header)
        .child(
            col()
                .key("mp-provider-rail-scroll")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec::default())
                .child(rail_scroll_list),
        );

    // 2. Center column: `38px` search header with `1.5px` blue bottom underline + scrollable model list
    let search_input = TextInput::new(&state.composer.model_picker_search)
        .label("Search models")
        .placeholder("Search models…")
        .width(None)
        .plain()
        .leading_icon(&icons::SEARCH)
        .on_edit(|s: &mut UiState| &mut s.composer.model_picker_search)
        .build(&theme.kit);

    let search_bar = row()
        .w_full()
        .h(38.0)
        .px(12.0)
        .items_center()
        .child(
            col()
                .w_full()
                .h_full()
                .justify_center()
                .border_sides([0.0, 0.0, 1.5, 0.0], p.accent)
                .child(search_input),
        );

    // Collect matching enabled & visible models.
    let mut regular_models: Vec<(&ProviderVm, &ModelVm)> = Vec::new();
    let mut legacy_models: Vec<(&ProviderVm, &ModelVm)> = Vec::new();

    for prov in &visible_providers {
        if search_q.is_empty() {
            match active_filter {
                Some("__favorites__") => {}
                Some(fp) if fp != prov.id => continue,
                _ => {}
            }
        }
        for m in &prov.models {
            if !m.visible || !m.enabled {
                continue;
            }
            if search_q.is_empty() && active_filter == Some("__favorites__") && !m.favorite {
                continue;
            }
            if !search_q.is_empty() {
                let hay_label = m.label.to_ascii_lowercase();
                let hay_short = m.short_label.to_ascii_lowercase();
                let hay_id = m.id.to_ascii_lowercase();
                let hay_prov = prov.name.to_ascii_lowercase();
                let hay_sub = m
                    .sub_provider
                    .as_deref()
                    .unwrap_or("")
                    .to_ascii_lowercase();
                if !hay_label.contains(&search_q)
                    && !hay_short.contains(&search_q)
                    && !hay_id.contains(&search_q)
                    && !hay_prov.contains(&search_q)
                    && !hay_sub.contains(&search_q)
                {
                    continue;
                }
            }
            if m.is_legacy {
                legacy_models.push((prov, m));
            } else {
                regular_models.push((prov, m));
            }
        }
    }

    let mut model_rows = col().w_full().px(8.0).py(6.0).gap(2.0);
    let selected_provider_vm = active_filter
        .filter(|f| *f != "__favorites__")
        .and_then(|fp| visible_providers.iter().copied().find(|prov| prov.id == fp));

    if regular_models.is_empty() && legacy_models.is_empty() {
        let empty_msg = if !search_q.is_empty() {
            format!("No models matching \"{}\"", state.composer.model_picker_search.text.trim())
        } else if active_filter == Some("__favorites__") {
            "No favorite models yet. Hover a model and click ☆ to pin it.".to_string()
        } else if let Some(prov) = selected_provider_vm {
            if prov.status != ProviderHealthStatus::Ready {
                format!("{} is {} — open setup to connect.", prov.name, prov.auth_label)
            } else {
                format!("No enabled models for {}.", prov.name)
            }
        } else {
            "No providers ready yet.".to_string()
        };

        let mut empty_box = col()
            .key("mp-empty-state")
            .w_full()
            .px(8.0)
            .py(18.0)
            .gap(10.0)
            .items_start()
            .child(text(empty_msg).font(ty.xs).color(p.text_muted).wrap());

        if active_filter != Some("__favorites__") && search_q.is_empty() {
            let target_prov_id = selected_provider_vm.map(|pr| pr.id.clone());
            empty_box = empty_box.child(
                row()
                    .key("mp-open-provider-setup")
                    .h(28.0)
                    .px(10.0)
                    .gap(6.0)
                    .items_center()
                    .radius(radii::MD)
                    .fill(p.surface_raised)
                    .border(1.0, p.border)
                    .hover(p.sidebar_row_hover)
                    .cursor(Cursor::Pointer)
                    .label("Open provider setup")
                    .on_press(move |s: &mut UiState| {
                        s.composer.model_picker_open = false;
                        s.model_picker_permissions_menu_open = false;
                        if let Some(pid) = &target_prov_id {
                            s.dispatch(UiAction::SelectSettingsProvider(pid.clone()));
                        }
                        s.dispatch(UiAction::OpenSettings(SettingsCategory::Providers));
                    })
                    .child(icon(&icons::SETTINGS, 12.5).color(p.icon_muted))
                    .child(text("Open provider setup").font(ty.xs_medium).color(p.text)),
            );
        }

        model_rows = model_rows.child(empty_box);
    } else {
        // Group by sub_provider when multiple distinct sub-providers exist (e.g. OpenCode, Pi).
        let mut sub_groups: BTreeMap<String, Vec<(&ProviderVm, &ModelVm)>> = BTreeMap::new();
        for &(prov, m) in &regular_models {
            let key = m
                .sub_provider
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("Other")
                .to_string();
            sub_groups.entry(key).or_default().push((prov, m));
        }

        let use_sub_groups = sub_groups.len() > 1 && active_filter != Some("__favorites__");
        let filter_scope_key = active_filter.unwrap_or("all").to_string();

        if use_sub_groups {
            for (sub_name, items) in sub_groups {
                let group_key = format!("{filter_scope_key}:{sub_name}");
                let is_collapsed = search_q.is_empty()
                    && COLLAPSED_SUB_GROUPS.with(|set| set.borrow().contains(&group_key));
                let toggle_key = group_key.clone();
                let count = items.len();

                model_rows = model_rows.child(
                    row()
                        .key(format!("mp-subhdr-{group_key}"))
                        .w_full()
                        .h(24.0)
                        .px(6.0)
                        .mt(4.0)
                        .gap(5.0)
                        .items_center()
                        .justify_between()
                        .radius(radii::SM)
                        .hover(p.sidebar_row_hover)
                        .cursor(Cursor::Pointer)
                        .label(format!("Toggle {sub_name} models"))
                        .on_press(move |_s: &mut UiState| {
                            COLLAPSED_SUB_GROUPS.with(|set| {
                                let mut s = set.borrow_mut();
                                if !s.remove(&toggle_key) {
                                    s.insert(toggle_key.clone());
                                }
                            });
                        })
                        .child(
                            row()
                                .gap(4.0)
                                .items_center()
                                .child(
                                    icon(
                                        if is_collapsed {
                                            &icons::CHEVRON_RIGHT
                                        } else {
                                            &icons::CHEVRON_DOWN
                                        },
                                        11.0,
                                    )
                                    .color(p.icon_muted),
                                )
                                .child(text(sub_name).font(ty.t2xs_medium).color(p.text_muted)),
                        )
                        .child(text(format!("{count}")).font(ty.t3xs).color(p.icon_muted)),
                );

                if !is_collapsed {
                    for (prov, m) in items {
                        model_rows = model_rows.child(model_row_view(state, prov, m, theme));
                    }
                }
            }
        } else {
            for (prov, m) in regular_models {
                model_rows = model_rows.child(model_row_view(state, prov, m, theme));
            }
        }

        // Collapsible Legacy models section at the bottom.
        if !legacy_models.is_empty() {
            let legacy_key = format!("legacy:{filter_scope_key}");
            let active_is_legacy = legacy_models
                .iter()
                .any(|(prov, m)| prov.id == state.composer.provider_id && m.id == state.composer.model_id);
            let legacy_expanded = !search_q.is_empty()
                || active_is_legacy
                || EXPANDED_LEGACY_GROUPS.with(|set| set.borrow().contains(&legacy_key));
            let toggle_legacy = legacy_key.clone();
            let count = legacy_models.len();

            model_rows = model_rows.child(
                row()
                    .key(format!("mp-legacy-hdr-{filter_scope_key}"))
                    .w_full()
                    .h(26.0)
                    .px(6.0)
                    .mt(6.0)
                    .gap(5.0)
                    .items_center()
                    .justify_between()
                    .radius(radii::SM)
                    .hover(p.sidebar_row_hover)
                    .cursor(Cursor::Pointer)
                    .label("Toggle legacy models")
                    .on_press(move |_s: &mut UiState| {
                        EXPANDED_LEGACY_GROUPS.with(|set| {
                            let mut s = set.borrow_mut();
                            if !s.remove(&toggle_legacy) {
                                s.insert(toggle_legacy.clone());
                            }
                        });
                    })
                    .child(
                        row()
                            .gap(4.0)
                            .items_center()
                            .child(
                                icon(
                                    if legacy_expanded {
                                        &icons::CHEVRON_DOWN
                                    } else {
                                        &icons::CHEVRON_RIGHT
                                    },
                                    11.0,
                                )
                                .color(p.icon_muted),
                            )
                            .child(text("Legacy models").font(ty.t2xs_medium).color(p.text_muted)),
                    )
                    .child(text(format!("{count}")).font(ty.t3xs).color(p.icon_muted)),
            );

            if legacy_expanded {
                for (prov, m) in legacy_models {
                    model_rows = model_rows.child(model_row_view(state, prov, m, theme));
                }
            }
        }
    }

    let center_col = col()
        .key("mp-center-col")
        .grow(1.0)
        .min_w(0.0)
        .h_full()
        .child(search_bar)
        .child(
            col()
                .key("mp-model-scroll")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .child(model_rows)
                .scroll(ScrollSpec::default())
                .scroll_bar(&theme.kit),
        );

    // 3. Right `192px` Effort column (`MPICK-03`)
    let selected_model = active_model_vm(state);
    let selected_short_name = selected_model
        .map(|m| m.short_label.as_str())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| {
            state
                .composer
                .model_label
                .strip_prefix("Claude ")
                .unwrap_or(&state.composer.model_label)
        });
    let selected_efforts: &[String] = selected_model.map(model_effort_ids).unwrap_or(&[]);
    let selected_default_eff = selected_model.and_then(model_default_effort);
    let selected_supports_fast = selected_model.is_some_and(model_supports_fast);

    let effort_header = row()
        .w_full()
        .h(38.0)
        .px(14.0)
        .gap(8.0)
        .items_center()
        .justify_between()
        .border_sides([0.0, 0.0, 1.0, 0.0], p.border)
        .child(text("Effort").font(ty.xs_medium).color(p.text_muted))
        .child(
            text(selected_short_name)
                .font(ty.xs)
                .color(p.icon_muted)
                .truncate(),
        );

    let mut effort_body = col().w_full().px(8.0).py(8.0).gap(2.0);
    if !selected_efforts.is_empty() {
        for eff_id in selected_efforts {
            let is_active = state.composer_effort_id.eq_ignore_ascii_case(eff_id);
            let is_default =
                selected_default_eff.is_some_and(|d| d.eq_ignore_ascii_case(eff_id));
            let label = humanize_effort_label(eff_id);
            let eff_owned = eff_id.clone();

            let mut right_slot = row().gap(6.0).items_center();
            if is_default && !is_active {
                right_slot = right_slot.child(text("Default").font(ty.xs).color(p.icon_muted));
            }
            if is_active {
                right_slot = right_slot.child(icon(&icons::CHECK, 13.0).color(p.text_muted));
            }

            effort_body = effort_body.child(
                row()
                    .key(format!("mp-eff-{eff_id}"))
                    .w_full()
                    .h(32.0)
                    .px(8.0)
                    .gap(6.0)
                    .items_center()
                    .justify_between()
                    .radius(radii::MD)
                    .fill(Color::TRANSPARENT)
                    .hover(p.sidebar_row_hover)
                    .cursor(Cursor::Pointer)
                    .label(format!("Set reasoning effort to {label}"))
                    .on_press(move |s: &mut UiState| {
                        s.dispatch(UiAction::SetComposerEffortId(eff_owned.clone()));
                    })
                    .child(text(label).font(ty.sm).color(p.text))
                    .child(right_slot),
            );
        }
    } else {
        effort_body = effort_body.child(
            row()
                .w_full()
                .px(6.0)
                .py(6.0)
                .child(text("No effort levels").font(ty.xs).color(p.text_muted)),
        );
    }

    let effort_col = col()
        .key("mp-effort-col")
        .w(192.0)
        .h_full()
        .border_sides([0.0, 0.0, 0.0, 1.0], p.border)
        .child(effort_header)
        .child(
            col()
                .key("mp-effort-scroll")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec::default())
                .child(effort_body),
        );

    // 4. Bottom footer: `[Standard | ⚡ Fast]` segmented toggle (bottom-left) + `[lock] Supervised ^` (bottom-right)
    let speed_toggle = if selected_supports_fast {
        let fast_on = state.composer.fast_mode;
        row()
            .key("mp-speed-segmented")
            .h(26.0)
            .padding(2.0)
            .gap(2.0)
            .items_center()
            .radius(radii::MD)
            .fill(p.surface_raised)
            .border(1.0, p.border)
            .border_layout()
            .child(
                row()
                    .key("mp-speed-standard")
                    .h(20.0)
                    .px(8.0)
                    .items_center()
                    .radius(radii::SM)
                    .fill(if !fast_on {
                        p.sidebar_row_active
                    } else {
                        Color::TRANSPARENT
                    })
                    .hover(p.sidebar_row_hover)
                    .cursor(Cursor::Pointer)
                    .label("Standard speed")
                    .on_press(|s: &mut UiState| {
                        if s.composer.fast_mode {
                            s.dispatch(UiAction::ToggleFastMode);
                        }
                    })
                    .child(
                        text("Standard")
                            .font(ty.xs_medium)
                            .color(if !fast_on { p.text } else { p.text_muted }),
                    ),
            )
            .child(
                row()
                    .key("mp-speed-fast")
                    .h(20.0)
                    .px(8.0)
                    .gap(4.0)
                    .items_center()
                    .radius(radii::SM)
                    .fill(if fast_on {
                        p.sidebar_row_active
                    } else {
                        Color::TRANSPARENT
                    })
                    .hover(p.sidebar_row_hover)
                    .cursor(Cursor::Pointer)
                    .label("Fast speed")
                    .on_press(|s: &mut UiState| {
                        if !s.composer.fast_mode {
                            s.dispatch(UiAction::ToggleFastMode);
                        }
                    })
                    .child(icon(&ZAP_ICON, 10.5).color(if fast_on {
                        p.text
                    } else {
                        p.icon_muted
                    }))
                    .child(
                        text("Fast")
                            .font(ty.xs_medium)
                            .color(if fast_on { p.text } else { p.text_muted }),
                    ),
            )
    } else {
        el().w(1.0).h(1.0)
    };

    let perm_mode = state.composer.permission_mode;
    let perm_ic = icons::by_name(perm_mode.icon_name()).unwrap_or(&icons::LOCK);
    let perm_menu_open = state.model_picker_permissions_menu_open;

    let perm_trigger = row()
        .key("mp-permissions-dropdown")
        .h(26.0)
        .px(8.0)
        .gap(6.0)
        .items_center()
        .radius(radii::MD)
        .fill(if perm_menu_open {
            p.sidebar_row_active
        } else {
            Color::TRANSPARENT
        })
        .hover(p.sidebar_row_hover)
        .cursor(Cursor::Pointer)
        .label(format!("Permission mode: {}", perm_mode.label()))
        .help(perm_mode.description())
        .on_press(|s: &mut UiState| {
            s.model_picker_permissions_menu_open = !s.model_picker_permissions_menu_open;
        })
        .child(icon(perm_ic, 12.5).color(p.icon_muted))
        .child(text(perm_mode.label()).font(ty.xs_medium).color(p.text_muted))
        .child(
            icon(
                if perm_menu_open {
                    &icons::CHEVRON_DOWN
                } else {
                    &icons::CHEVRON_UP
                },
                11.5,
            )
            .color(p.icon_muted),
        );

    let footer = row()
        .w_full()
        .h(40.0)
        .px(10.0)
        .items_center()
        .justify_between()
        .border_sides([1.0, 0.0, 0.0, 0.0], p.border)
        .child(speed_toggle)
        .child(perm_trigger);

    let mut card = col()
        .key("composer-model-picker")
        .w(layout::MODEL_PICKER_W)
        .h(layout::MODEL_PICKER_H)
        .radius(radii::XL)
        .clip_rounded(radii::XL)
        .fill(p.surface_overlay)
        .border(1.0, p.input)
        .border_layout()
        .child(
            row()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .items_start()
                .child(provider_rail)
                .child(center_col)
                .child(effort_col),
        )
        .child(footer);

    // Selectable 4-mode permissions popover floating above the footer-right trigger.
    if perm_menu_open {
        let mut menu = col()
            .key("mp-permissions-menu")
            .w(264.0)
            .padding(6.0)
            .gap(2.0)
            .radius(radii::LG)
            .fill(p.surface_overlay)
            .border(1.0, p.input)
            .border_layout();

        for shadow in dialog_shadows(theme.mode) {
            menu = menu.box_shadow(shadow);
        }

        for mode in PermissionMode::ALL {
            let active = mode == perm_mode;
            let ic = icons::by_name(mode.icon_name()).unwrap_or(&icons::LOCK);
            let tint = if mode == PermissionMode::FullAccess {
                p.warning_fg
            } else if active {
                p.accent
            } else {
                p.icon_muted
            };

            menu = menu.child(
                col()
                    .key(format!("mp-perm-opt-{mode:?}"))
                    .w_full()
                    .px(8.0)
                    .py(6.0)
                    .gap(2.0)
                    .radius(radii::MD)
                    .fill(if active {
                        p.sidebar_row_active
                    } else {
                        Color::TRANSPARENT
                    })
                    .hover(p.sidebar_row_hover)
                    .cursor(Cursor::Pointer)
                    .label(format!("Select {} permission mode", mode.label()))
                    .on_press(move |s: &mut UiState| {
                        s.dispatch(UiAction::SetPermissionMode(mode));
                        s.model_picker_permissions_menu_open = false;
                    })
                    .child(
                        row()
                            .w_full()
                            .items_center()
                            .justify_between()
                            .child(
                                row()
                                    .gap(6.0)
                                    .items_center()
                                    .child(icon(ic, 12.5).color(tint))
                                    .child(text(mode.label()).font(ty.xs_medium).color(p.text)),
                            )
                            .child(if active {
                                icon(&icons::CHECK, 12.5).color(p.accent)
                            } else {
                                el().size(12.5, 12.5)
                            }),
                    )
                    .child(
                        text(mode.description())
                            .font(ty.t2xs)
                            .color(p.text_muted)
                            .wrap(),
                    ),
            );
        }

        card = card.child(menu.pin(None, None, Some(10.0), Some(44.0)));
    }

    for shadow in dialog_shadows(theme.mode) {
        card = card.box_shadow(shadow);
    }

    Some(card)
}

fn model_row_view(state: &UiState, prov: &ProviderVm, m: &ModelVm, theme: &ResolvedTheme) -> El {
    let p = &theme.palette;
    let ty = &theme.ty;
    let is_current = state.composer.model_id == m.id && state.composer.provider_id == prov.id;
    let pid_sel = prov.id.clone();
    let mid_sel = m.id.clone();
    let mlabel_sel = m.short_label.clone();
    let pid_fav = prov.id.clone();
    let mid_fav = m.id.clone();
    let brand = provider_brand_color(&prov.id, theme.mode);

    let fav_btn = row()
        .key(format!("mp-fav-{}-{}", prov.id, m.id))
        .label(if m.favorite {
            format!("Remove {} from favorites", m.label)
        } else {
            format!("Add {} to favorites", m.label)
        })
        .size(22.0, 22.0)
        .center()
        .radius(radii::SM)
        .hover(p.sidebar_row_hover)
        .group_opacity(0.0, 1.0)
        .cursor(Cursor::Pointer)
        .on_press(move |s: &mut UiState| {
            s.dispatch(UiAction::ToggleModelFavorite {
                provider_id: pid_fav.clone(),
                model_id: mid_fav.clone(),
            });
        })
        .child(
            icon(if m.favorite { &STAR_FILLED } else { &icons::STAR }, 11.5).color(if m.favorite {
                p.warning_fg
            } else {
                p.icon_muted
            }),
        );

    let mut left_info = row()
        .gap(8.0)
        .items_center()
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .child(icon(icons::provider_icon(&prov.id), 14.0).color(brand))
        .child(text(&m.label).font(ty.sm).color(p.text).truncate());

    if is_current {
        left_info = left_info.child(icon(&icons::CHECK, 13.0).color(p.text_muted));
    }

    row()
        .key(format!("mp-model-{}-{}", prov.id, m.id))
        .w_full()
        .h(32.0)
        .px(8.0)
        .gap(6.0)
        .items_center()
        .justify_between()
        .radius(radii::MD)
        .fill(Color::TRANSPARENT)
        .hover(p.sidebar_row_hover)
        .hover_group()
        .cursor(Cursor::Pointer)
        .label(format!("Select model {}", m.label))
        .on_press(move |s: &mut UiState| {
            s.dispatch(UiAction::SelectModel {
                provider_id: pid_sel.clone(),
                model_id: mid_sel.clone(),
                model_label: mlabel_sel.clone(),
            });
        })
        .child(left_info)
        .child(fav_btn)
}

#[allow(clippy::too_many_arguments)]
fn rail_icon_btn(
    key: String,
    label: impl Into<String>,
    ic: &'static Icon,
    tint: Color,
    active: bool,
    opacity: f32,
    theme: &ResolvedTheme,
    on_press: impl Fn(&mut UiState) + 'static,
) -> El {
    let p = &theme.palette;
    let label_str = label.into();
    let mut btn = row()
        .key(key)
        .w_full()
        .h(34.0)
        .items_center()
        .justify_between()
        .cursor(Cursor::Pointer)
        .label(label_str.clone())
        .help(label_str)
        .on_press(on_press)
        .child(el().w(2.0).h(18.0))
        .child(
            row()
                .size(30.0, 30.0)
                .center()
                .radius(radii::MD)
                .fill(if active {
                    p.sidebar_row_active
                } else {
                    Color::TRANSPARENT
                })
                .hover(p.sidebar_row_hover)
                .child(icon(ic, 16.0).color(tint)),
        )
        .child(
            el().w(2.0)
                .h(18.0)
                .radius(1.0)
                .fill(if active { p.accent } else { Color::TRANSPARENT }),
        );
    if opacity < 0.99 {
        btn = btn.opacity(opacity);
    }
    btn
}
