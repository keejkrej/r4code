//! Usage & Limits modal (`1280x820 px`, `r: 16 px`) matching real T3 Code 1:1
//! (`t3code-usage-view.png`, `t3code-usage-tokens.png`, `t3code-usage-limits.png`):
//! - Header: `Usage / All environments v / All providers v` | `[Past 24h | 7 days | 30 days | 90 days]`
//!   (hidden on Limits tab) + `[Cost | Tokens | Limits]` + refresh + close
//! - Hero: Left big `$8.87` (Cost) or `3.52M` (Tokens) + provider share rows;
//!   Right smooth multi-series `Daily cost` / `Daily processed tokens` line chart (`rune::canvas(Shape)`)
//! - Flat 5-column `Totals` row, 4-segment `Cost by type` / `Tokens by type` bar
//!   (`Input`, `Cache read`, `Cache write`, `Output`), and `Breakdown [Model | Day]` table
//!   with inline provider-colored proportion bars
//! - Dedicated `Limits` tab view for Provider Quota Limits

use std::cell::Cell;

use rune::{
    Color, Cursor, El, LineCap, ScrollSpec, Shape, TextStyle, canvas, col, el, icon, row, spacer,
    text,
};
use rune_kit::{ControlSize, IconButton, IconButtonVariant, ScrollBar};

use crate::ui::state::{UiAction, UiState, UsageMetric, UsagePeriod};
use crate::ui::theme::{
    ResolvedTheme, dialog_shadows, icons, layout, provider_brand_color, provider_chart_color,
    radii, rgb,
};

thread_local! {
    static BREAKDOWN_BY_DAY: Cell<bool> = const { Cell::new(false) };
}

/// Render the Usage & Limits modal overlay (`1280x820`, `r: 16px`, blurred scrim).
pub fn usage_modal_view(state: &UiState, theme: &ResolvedTheme) -> El {
    let pal = &theme.palette;
    let u = &state.usage;

    let env_label = u
        .env_filter
        .as_deref()
        .and_then(|id| state.environments.iter().find(|e| e.id == id))
        .map(|e| e.label.as_str())
        .or(u.env_filter.as_deref())
        .unwrap_or("All environments");

    let next_env: Option<String> = {
        let mut opts: Vec<Option<String>> = vec![None];
        for e in &state.environments {
            opts.push(Some(e.id.clone()));
        }
        let pos = opts
            .iter()
            .position(|o| o.as_deref() == u.env_filter.as_deref())
            .unwrap_or(0);
        opts[(pos + 1) % opts.len()].clone()
    };

    let prov_label = u
        .provider_filter
        .as_deref()
        .and_then(|id| {
            state
                .providers
                .iter()
                .find(|p| p.id == id)
                .map(|p| p.name.as_str())
                .or_else(|| {
                    u.provider_shares
                        .iter()
                        .find(|s| s.provider_id == id)
                        .map(|s| s.label.as_str())
                })
        })
        .or(u.provider_filter.as_deref())
        .unwrap_or("All providers");

    let next_prov: Option<String> = {
        let mut opts: Vec<Option<String>> = vec![None];
        for s in &u.provider_shares {
            if !opts.iter().any(|o| o.as_deref() == Some(s.provider_id.as_str())) {
                opts.push(Some(s.provider_id.clone()));
            }
        }
        for p in &state.providers {
            if p.enabled && !opts.iter().any(|o| o.as_deref() == Some(p.id.as_str())) {
                opts.push(Some(p.id.clone()));
            }
        }
        let pos = opts
            .iter()
            .position(|o| o.as_deref() == u.provider_filter.as_deref())
            .unwrap_or(0);
        opts[(pos + 1) % opts.len()].clone()
    };

    let breadcrumb = row()
        .gap(8.0)
        .center_y()
        .child(text("Usage").font(theme.ty.sm).color(pal.text_muted))
        .child(text("/").font(theme.ty.sm).color(pal.text_muted.alpha(0.5)))
        .child(
            row()
                .key("usage-env-filter")
                .role("button")
                .label(format!("Environment filter: {env_label}"))
                .h(26.0)
                .px(6.0)
                .gap(4.0)
                .center_y()
                .radius(radii::SM)
                .hover_fill(pal.sidebar_row_hover)
                .cursor(Cursor::Pointer)
                .on_press(move |s: &mut UiState| {
                    s.dispatch(UiAction::SetUsageEnvFilter(next_env.clone()));
                })
                .child(text(env_label).font(theme.ty.sm_medium).color(pal.text))
                .child(icon(&icons::CHEVRON_DOWN, 12.0).color(pal.icon_muted)),
        )
        .child(text("/").font(theme.ty.sm).color(pal.text_muted.alpha(0.5)))
        .child(
            row()
                .key("usage-provider-filter")
                .role("button")
                .label(format!("Provider filter: {prov_label}"))
                .h(26.0)
                .px(6.0)
                .gap(4.0)
                .center_y()
                .radius(radii::SM)
                .hover_fill(pal.sidebar_row_hover)
                .cursor(Cursor::Pointer)
                .on_press(move |s: &mut UiState| {
                    s.dispatch(UiAction::SetUsageProviderFilter(next_prov.clone()));
                })
                .child(text(prov_label).font(theme.ty.sm_medium).color(pal.text))
                .child(icon(&icons::CHEVRON_DOWN, 12.0).color(pal.icon_muted)),
        );

    let period_tabs = [
        (UsagePeriod::Day, "Past 24h"),
        (UsagePeriod::Week, "7 days"),
        (UsagePeriod::Month, "30 days"),
        (UsagePeriod::Quarter, "90 days"),
    ];
    let mut period_strip = row()
        .key("usage-period-strip")
        .gap(2.0)
        .center_y()
        .padding(2.0)
        .radius(radii::MD)
        .fill(pal.surface);
    for (p, label) in period_tabs {
        let active = u.period == p;
        period_strip = period_strip.child(
            row()
                .key(format!("usage-period-{label}"))
                .role("tab")
                .h(24.0)
                .px(9.0)
                .center()
                .radius(radii::SM)
                .fill(if active {
                    pal.sidebar_row_active
                } else {
                    Color::TRANSPARENT
                })
                .hover_fill(pal.sidebar_row_hover)
                .cursor(Cursor::Pointer)
                .on_press(move |s: &mut UiState| s.dispatch(UiAction::SetUsagePeriod(p)))
                .child(
                    text(label)
                        .font(if active {
                            theme.ty.xs_medium
                        } else {
                            theme.ty.xs
                        })
                        .color(if active { pal.text } else { pal.text_muted }),
                ),
        );
    }

    let metric_tabs = [
        (UsageMetric::Cost, "Cost"),
        (UsageMetric::Tokens, "Tokens"),
        (UsageMetric::Limits, "Limits"),
    ];
    let mut metric_strip = row()
        .key("usage-metric-strip")
        .gap(2.0)
        .center_y()
        .padding(2.0)
        .radius(radii::MD)
        .fill(pal.surface);
    for (m, label) in metric_tabs {
        let active = u.metric == m;
        metric_strip = metric_strip.child(
            row()
                .key(format!("usage-metric-{label}"))
                .role("tab")
                .h(24.0)
                .px(10.0)
                .center()
                .radius(radii::SM)
                .fill(if active {
                    pal.sidebar_row_active
                } else {
                    Color::TRANSPARENT
                })
                .hover_fill(pal.sidebar_row_hover)
                .cursor(Cursor::Pointer)
                .on_press(move |s: &mut UiState| s.dispatch(UiAction::SetUsageMetric(m)))
                .child(
                    text(label)
                        .font(if active {
                            theme.ty.xs_medium
                        } else {
                            theme.ty.xs
                        })
                        .color(if active { pal.text } else { pal.text_muted }),
                ),
        );
    }

    let mut header = row()
        .key("usage-modal-header")
        .w_full()
        .h(52.0)
        .px(20.0)
        .gap(12.0)
        .center_y()
        .border_sides([0.0, 0.0, 1.0, 0.0], pal.border)
        .border_layout()
        .child(breadcrumb)
        .child(spacer());

    if u.metric != UsageMetric::Limits {
        header = header.child(period_strip);
    }

    let refresh_period = u.period;
    let refresh_env = u.env_filter.clone();
    let refresh_prov = u.provider_filter.clone();
    header = header
        .child(metric_strip)
        .child(
            IconButton::new(&icons::REFRESH_CW)
                .variant(IconButtonVariant::GhostMuted)
                .control_size(ControlSize::Regular)
                .label("Refresh usage")
                .on_press(move |s: &mut UiState| {
                    s.dispatch(UiAction::RefreshUsage {
                        period: refresh_period,
                        env_filter: refresh_env.clone(),
                        provider_filter: refresh_prov.clone(),
                    });
                })
                .build(&theme.kit)
                .key("usage-refresh-btn"),
        )
        .child(
            IconButton::new(&icons::X)
                .variant(IconButtonVariant::GhostMuted)
                .control_size(ControlSize::Regular)
                .label("Close usage")
                .on_press(|s: &mut UiState| s.dispatch(UiAction::CloseUsage))
                .build(&theme.kit)
                .key("usage-close-btn"),
        );

    let body = if u.metric == UsageMetric::Limits {
        limits_tab_body(state, theme)
    } else {
        cost_or_tokens_body(state, theme)
    };

    let mut modal = col()
        .key("usage-modal-panel")
        .role("dialog")
        .label("Usage")
        .w(layout::USAGE_MODAL_MAX_W)
        .max_w(layout::USAGE_MODAL_MAX_W)
        .h(layout::USAGE_MODAL_H)
        .max_h(layout::USAGE_MODAL_H)
        .min_h(0.0)
        .radius(radii::XXL)
        .fill(pal.dialog_bg)
        .border(1.0, pal.border)
        .border_layout()
        .modal(true, |s: &mut UiState| s.dispatch(UiAction::CloseUsage))
        .child(
            col()
                .w_full()
                .h_full()
                .min_h(0.0)
                .clip_rounded(radii::XXL - 1.0)
                .child(header)
                .child(
                    col()
                        .w_full()
                        .grow(1.0)
                        .min_h(0.0)
                        .child(
                            body.key("usage-modal-body")
                                .w_full()
                                .grow(1.0)
                                .min_h(0.0)
                                .scroll(ScrollSpec::default())
                                .scroll_bar(&theme.kit),
                        ),
                ),
        );

    for sh in dialog_shadows(theme.mode) {
        modal = modal.box_shadow(sh);
    }

    el().key("usage-modal-overlay")
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .child(
            el().key("usage-modal-scrim")
                .absolute(0.0, 0.0)
                .w_full()
                .h_full()
                .fill(pal.dialog_scrim)
                .backdrop_blur(10.0)
                .on_background_press(|s: &mut UiState| s.dispatch(UiAction::CloseUsage)),
        )
        .child(
            col()
                .key("usage-modal-center")
                .absolute(0.0, 0.0)
                .w_full()
                .h_full()
                .center()
                .child(modal),
        )
}

fn cost_or_tokens_body(state: &UiState, theme: &ResolvedTheme) -> El {
    let pal = &theme.palette;
    let u = &state.usage;
    let is_tokens = u.metric == UsageMetric::Tokens;

    let hero_val = if is_tokens {
        format_compact_tokens(u.total_tokens)
    } else {
        format_usd(u.total_cost_usd)
    };
    let sessions = if u.total_sessions > 0 {
        u.total_sessions
    } else {
        state.threads.iter().filter(|t| !t.archived).count() as u32
    };
    let hero_sub = if is_tokens {
        format!("{sessions} sessions")
    } else {
        format!("{sessions} sessions · API estimate")
    };

    let total_tokens_denom = u.total_tokens.max(1) as f64;
    let total_cost_denom = u.total_cost_usd.max(0.0001);

    let mut left_col = col()
        .key("usage-hero-left")
        .w(300.0)
        .gap(16.0)
        .child(
            col()
                .gap(4.0)
                .child(
                    text(hero_val)
                        .font(TextStyle::new(36.0, 600.0).lh(40.0).features("'tnum' 1"))
                        .color(pal.text),
                )
                .child(text(hero_sub).font(theme.ty.xs).color(pal.text_muted)),
        );

    for share in &u.provider_shares {
        if let Some(pf) = u.provider_filter.as_deref() {
            if share.provider_id != pf {
                continue;
            }
        }
        let dot_col = provider_chart_color(&share.provider_id, theme.mode);
        let brand_col = provider_brand_color(&share.provider_id, theme.mode);
        let metric_str = if is_tokens {
            format_compact_tokens(share.tokens)
        } else {
            format_usd(share.cost_usd)
        };
        let sess_str = if share.sessions > 0 {
            format!("{} sessions", share.sessions)
        } else {
            String::new()
        };
        let pct = if is_tokens {
            (share.tokens as f64 / total_tokens_denom * 100.0).clamp(0.0, 100.0)
        } else {
            if share.share_pct > 0.0 {
                share.share_pct as f64
            } else {
                (share.cost_usd / total_cost_denom * 100.0).clamp(0.0, 100.0)
            }
        };
        let sub_line = if is_tokens {
            format!("{pct:.1}% of tokens · {}", format_usd(share.cost_usd))
        } else {
            format!(
                "{pct:.1}% of cost · {} tokens",
                format_compact_tokens(share.tokens)
            )
        };

        left_col = left_col.child(
            col()
                .key(format!("usage-share-{}", share.provider_id))
                .w_full()
                .gap(3.0)
                .child(
                    row()
                        .w_full()
                        .gap(7.0)
                        .center_y()
                        .child(el().size(7.0, 7.0).radius(radii::FULL).fill(dot_col))
                        .child(icon(icons::provider_icon(&share.provider_id), 14.0).color(brand_col))
                        .child(text(share.label.clone()).font(theme.ty.sm_medium).color(pal.text))
                        .child(text(sess_str).font(theme.ty.xs).color(pal.text_muted))
                        .child(spacer())
                        .child(text(metric_str).font(theme.ty.sm_semibold).color(pal.text)),
                )
                .child(text(sub_line).font(theme.ty.xs).color(pal.text_muted)),
        );
    }

    let chart_col = daily_line_chart_section(state, theme);

    let hero_row = row()
        .key("usage-hero-row")
        .w_full()
        .gap(36.0)
        .child(left_col)
        .child(chart_col);

    // Flat 5-column `Totals` section (matches `t3code-usage-view.png` & `t3code-usage-tokens.png`)
    let cached_in = if u.cached_input_tokens > 0 {
        u.cached_input_tokens
    } else if u.cache_read_tokens > 0 {
        u.cache_read_tokens
    } else {
        ((u.input_tokens as f64) * (u.cached_pct as f64 / 100.0)).round() as u64
    };
    let uncached_in = if u.uncached_input_tokens > 0 {
        u.uncached_input_tokens
    } else {
        u.input_tokens.saturating_sub(cached_in)
    };
    let totals_section = col()
        .key("usage-totals-section")
        .w_full()
        .gap(12.0)
        .child(text("Totals").font(theme.ty.sm_semibold).color(pal.text))
        .child(
            row()
                .w_full()
                .gap(20.0)
                .child(flat_metric(
                    "Processed tokens",
                    format_compact_tokens(u.total_tokens),
                    theme,
                ))
                .child(flat_metric(
                    "Cached input",
                    format_compact_tokens(cached_in),
                    theme,
                ))
                .child(flat_metric(
                    "Uncached input",
                    format_compact_tokens(uncached_in),
                    theme,
                ))
                .child(flat_metric(
                    "Output",
                    format_compact_tokens(u.output_tokens),
                    theme,
                ))
                .child(flat_metric(
                    "Cache savings",
                    format_usd(u.cache_savings_usd),
                    theme,
                )),
        );

    // 4-segment `Tokens by type` / `Cost by type` bar (`t3code-usage-tokens.png` & `t3code-usage-view.png`)
    let by_type_section = usage_by_type_section(state, cached_in, uncached_in, theme);
    let breakdown = breakdown_table_section(state, theme);

    col()
        .w_full()
        .max_w(1020.0)
        .px(120.0)
        .py(32.0)
        .gap(32.0)
        .child(hero_row)
        .child(totals_section)
        .child(by_type_section)
        .child(breakdown)
}

fn usage_by_type_section(
    state: &UiState,
    cached_in: u64,
    uncached_in: u64,
    theme: &ResolvedTheme,
) -> El {
    let pal = &theme.palette;
    let u = &state.usage;
    let is_tokens = u.metric == UsageMetric::Tokens;

    let col_input = rgb(0x71717a);
    let col_cache_read = rgb(0x52525b);
    let col_cache_write = rgb(0xa1a1aa);
    let col_output = pal.text;

    let segments: Vec<(&'static str, f64, String, Color)> = if is_tokens {
        let input_v = uncached_in as f64;
        let cache_r = if u.cache_read_tokens > 0 {
            u.cache_read_tokens
        } else {
            cached_in
        } as f64;
        let cache_w = u.cache_write_tokens as f64;
        let out_v = u.output_tokens as f64;
        vec![
            ("Input", input_v, format_compact_tokens(input_v as u64), col_input),
            ("Cache read", cache_r, format_compact_tokens(cache_r as u64), col_cache_read),
            ("Cache write", cache_w, format_compact_tokens(cache_w as u64), col_cache_write),
            ("Output", out_v, format_compact_tokens(out_v as u64), col_output),
        ]
    } else {
        let sum_explicit =
            u.input_cost_usd + u.cache_read_cost_usd + u.cache_write_cost_usd + u.output_cost_usd;
        let (in_c, cr_c, cw_c, out_c) = if sum_explicit > 0.0001 {
            (
                u.input_cost_usd,
                u.cache_read_cost_usd,
                u.cache_write_cost_usd,
                u.output_cost_usd,
            )
        } else if u.total_cost_usd > 0.0 {
            // Derive a weighted split from token proportions when explicit cost buckets are absent.
            let tot = (uncached_in + cached_in + u.cache_write_tokens + u.output_tokens).max(1) as f64;
            let w_in = (uncached_in as f64 * 1.0) / tot;
            let w_cr = (cached_in as f64 * 0.15) / tot;
            let w_cw = (u.cache_write_tokens as f64 * 1.25) / tot;
            let w_out = (u.output_tokens as f64 * 4.0) / tot;
            let w_sum = (w_in + w_cr + w_cw + w_out).max(0.0001);
            (
                u.total_cost_usd * (w_in / w_sum),
                u.total_cost_usd * (w_cr / w_sum),
                u.total_cost_usd * (w_cw / w_sum),
                u.total_cost_usd * (w_out / w_sum),
            )
        } else {
            (0.0, 0.0, 0.0, 0.0)
        };
        vec![
            ("Input", in_c, format_usd(in_c), col_input),
            ("Cache read", cr_c, format_usd(cr_c), col_cache_read),
            ("Cache write", cw_c, format_usd(cw_c), col_cache_write),
            ("Output", out_c, format_usd(out_c), col_output),
        ]
    };

    let total_v: f64 = segments.iter().map(|(_, v, _, _)| *v).sum();
    let bar_w = 460.0_f32;
    let mut bar = row()
        .w(bar_w)
        .h(7.0)
        .gap(2.0)
        .radius(radii::FULL)
        .fill(pal.surface)
        .clip_rounded(radii::FULL);

    if total_v > 0.0 {
        for (lbl, v, _, c) in &segments {
            if *v <= 0.0 {
                continue;
            }
            let frac = (*v / total_v).clamp(0.02, 1.0) as f32;
            bar = bar.child(
                el().key(format!("usage-seg-{lbl}"))
                    .w(bar_w * frac)
                    .h_full()
                    .radius(2.0)
                    .fill(*c),
            );
        }
    } else {
        bar = bar.child(el().w_full().h_full().fill(pal.border));
    }

    let mut legend = row().w_full().gap(14.0).center_y();
    for (lbl, _, val_str, c) in &segments {
        legend = legend.child(
            row()
                .key(format!("usage-leg-{lbl}"))
                .gap(5.0)
                .center_y()
                .child(el().size(7.0, 7.0).radius(2.0).fill(*c))
                .child(text(*lbl).font(theme.ty.xs).color(pal.text_muted))
                .child(text(val_str.clone()).font(theme.ty.tnum_xs).color(pal.text)),
        );
    }

    col()
        .key("usage-cost-by-type")
        .w_full()
        .gap(8.0)
        .child(
            text(if is_tokens {
                "Tokens by type"
            } else {
                "Cost by type"
            })
            .font(theme.ty.sm_semibold)
            .color(pal.text),
        )
        .child(bar)
        .child(legend)
}

fn flat_metric(label: &str, value: String, theme: &ResolvedTheme) -> El {
    let pal = &theme.palette;
    col()
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .gap(4.0)
        .child(text(label).font(theme.ty.xs).color(pal.text_muted))
        .child(text(value).font(theme.ty.h3).color(pal.text))
}

/// Smooth multi-series Daily Cost / Daily Processed Tokens line chart built with `rune::canvas(Shape)`.
fn daily_line_chart_section(state: &UiState, theme: &ResolvedTheme) -> El {
    let pal = &theme.palette;
    let u = &state.usage;
    let is_tokens = u.metric == UsageMetric::Tokens;

    let chart_w = 560.0_f32;
    let chart_h = 200.0_f32;
    let pts = &u.daily_points;

    let (claude_vals, codex_vals, y_max) = if is_tokens {
        let mut c_vals = Vec::with_capacity(pts.len());
        let mut x_vals = Vec::with_capacity(pts.len());
        for p in pts {
            let cost_sum = p.claude_cost_usd + p.codex_cost_usd;
            let (ct, xt) = if cost_sum > 0.0001 {
                let c_ratio = p.claude_cost_usd / cost_sum;
                (p.tokens as f64 * c_ratio, p.tokens as f64 * (1.0 - c_ratio))
            } else {
                (p.tokens as f64, 0.0)
            };
            c_vals.push(ct);
            x_vals.push(xt);
        }
        let max_t = c_vals
            .iter()
            .chain(x_vals.iter())
            .copied()
            .fold(150_000.0_f64, f64::max);
        let step = if max_t >= 1_000_000.0 {
            500_000.0
        } else if max_t >= 100_000.0 {
            100_000.0
        } else {
            10_000.0
        };
        let ymax = ((max_t / step).ceil() * step).max(step);
        (c_vals, x_vals, ymax)
    } else {
        let c_vals: Vec<f64> = pts.iter().map(|p| p.claude_cost_usd).collect();
        let x_vals: Vec<f64> = pts.iter().map(|p| p.codex_cost_usd).collect();
        let max_val = pts
            .iter()
            .map(|p| p.cost_usd.max(p.claude_cost_usd).max(p.codex_cost_usd))
            .fold(6.0_f64, f64::max);
        let ymax = ((max_val / 2.0).ceil() * 2.0).max(2.0);
        (c_vals, x_vals, ymax)
    };

    let mut shape = Shape::new();
    let grid_col = pal.border;
    for step in 0..=3 {
        let y = (step as f32 / 3.0) * (chart_h - 4.0) + 2.0;
        let line_col = if step == 3 {
            pal.text_muted.alpha(0.55)
        } else {
            grid_col
        };
        shape = shape.line([0.0, y], [chart_w, y], 1.0, LineCap::Butt, line_col);
    }

    if pts.len() >= 2 {
        let claude_curve = smooth_series_points(&claude_vals, y_max, chart_w, chart_h - 4.0);
        let codex_curve = smooth_series_points(&codex_vals, y_max, chart_w, chart_h - 4.0);

        let claude_col = provider_chart_color("claude", theme.mode);
        let codex_col = provider_chart_color("codex", theme.mode);

        let show_codex = u
            .provider_filter
            .as_deref()
            .is_none_or(|pf| pf == "codex");
        let show_claude = u
            .provider_filter
            .as_deref()
            .is_none_or(|pf| pf == "claude");

        if show_codex && codex_curve.len() >= 2 {
            shape = shape.stroke(codex_curve, 1.75, codex_col);
        }
        if show_claude && claude_curve.len() >= 2 {
            shape = shape.stroke(claude_curve, 1.75, claude_col);
        }
    }

    let fmt_tick = |v: f64| -> String {
        if is_tokens {
            format_compact_tokens(v.round() as u64)
        } else {
            format!("${v:.2}")
        }
    };

    let y_labels = col()
        .h(chart_h)
        .w(46.0)
        .justify_between()
        .items_end()
        .pr(6.0)
        .child(text(fmt_tick(y_max)).font(theme.ty.tnum_2xs).color(pal.text_muted))
        .child(
            text(fmt_tick(y_max * 2.0 / 3.0))
                .font(theme.ty.tnum_2xs)
                .color(pal.text_muted),
        )
        .child(
            text(fmt_tick(y_max / 3.0))
                .font(theme.ty.tnum_2xs)
                .color(pal.text_muted),
        )
        .child(text("0").font(theme.ty.tnum_2xs).color(pal.text_muted));

    let first_lbl = pts.first().map(|p| p.label.to_uppercase()).unwrap_or_default();
    let mid_lbl = pts
        .get(pts.len() / 2)
        .map(|p| p.label.to_uppercase())
        .unwrap_or_default();
    let last_lbl = pts.last().map(|p| p.label.to_uppercase()).unwrap_or_default();

    let x_labels = row()
        .w(chart_w)
        .pl(46.0)
        .pt(6.0)
        .justify_between()
        .child(text(first_lbl).font(theme.ty.t3xs).color(pal.text_muted))
        .child(text(mid_lbl).font(theme.ty.t3xs).color(pal.text_muted))
        .child(text(last_lbl).font(theme.ty.t3xs).color(pal.text_muted));

    col()
        .key("usage-daily-line-chart")
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .gap(8.0)
        .child(
            text(if is_tokens {
                "Daily processed tokens"
            } else {
                "Daily cost"
            })
            .font(theme.ty.sm_medium)
            .color(pal.text),
        )
        .child(
            row()
                .w_full()
                .items_start()
                .child(y_labels)
                .child(canvas(shape).size(chart_w, chart_h)),
        )
        .child(x_labels)
}

/// Interpolate a smooth spline curve (clamped non-negative) across daily data points.
fn smooth_series_points(values: &[f64], y_max: f64, width: f32, height: f32) -> Vec<[f32; 2]> {
    let n = values.len();
    if n < 2 {
        return Vec::new();
    }
    let raw: Vec<[f32; 2]> = values
        .iter()
        .enumerate()
        .map(|(i, &v)| {
            let x = (i as f32 / (n - 1) as f32) * width;
            let frac = (v / y_max).clamp(0.0, 1.0) as f32;
            let y = height - frac * (height - 8.0) + 2.0;
            [x, y]
        })
        .collect();

    let mut out = Vec::with_capacity(n * 8);
    let steps = 8usize;
    for i in 0..(n - 1) {
        let p0 = raw[i.saturating_sub(1)];
        let p1 = raw[i];
        let p2 = raw[i + 1];
        let p3 = raw[(i + 2).min(n - 1)];
        for s in 0..steps {
            let t = s as f32 / steps as f32;
            let t2 = t * t;
            let t3 = t2 * t;
            let x = 0.5
                * ((2.0 * p1[0])
                    + (-p0[0] + p2[0]) * t
                    + (2.0 * p0[0] - 5.0 * p1[0] + 4.0 * p2[0] - p3[0]) * t2
                    + (-p0[0] + 3.0 * p1[0] - 3.0 * p2[0] + p3[0]) * t3);
            let y = 0.5
                * ((2.0 * p1[1])
                    + (-p0[1] + p2[1]) * t
                    + (2.0 * p0[1] - 5.0 * p1[1] + 4.0 * p2[1] - p3[1]) * t2
                    + (-p0[1] + 3.0 * p1[1] - 3.0 * p2[1] + p3[1]) * t3);
            out.push([x.clamp(0.0, width), y.clamp(2.0, height + 2.0)]);
        }
    }
    if let Some(&last) = raw.last() {
        out.push(last);
    }
    out
}

fn breakdown_table_section(state: &UiState, theme: &ResolvedTheme) -> El {
    let pal = &theme.palette;
    let u = &state.usage;
    let is_tokens = u.metric == UsageMetric::Tokens;
    let by_day = BREAKDOWN_BY_DAY.with(|c| c.get());

    let toggle = row()
        .gap(2.0)
        .padding(2.0)
        .radius(radii::MD)
        .fill(pal.surface)
        .child(
            row()
                .key("usage-breakdown-model")
                .role("tab")
                .h(24.0)
                .px(10.0)
                .center()
                .radius(radii::SM)
                .fill(if !by_day {
                    pal.sidebar_row_active
                } else {
                    Color::TRANSPARENT
                })
                .cursor(Cursor::Pointer)
                .on_press(|_: &mut UiState| BREAKDOWN_BY_DAY.with(|c| c.set(false)))
                .child(
                    text("Model")
                        .font(theme.ty.xs_medium)
                        .color(if !by_day { pal.text } else { pal.text_muted }),
                ),
        )
        .child(
            row()
                .key("usage-breakdown-day")
                .role("tab")
                .h(24.0)
                .px(10.0)
                .center()
                .radius(radii::SM)
                .fill(if by_day {
                    pal.sidebar_row_active
                } else {
                    Color::TRANSPARENT
                })
                .cursor(Cursor::Pointer)
                .on_press(|_: &mut UiState| BREAKDOWN_BY_DAY.with(|c| c.set(true)))
                .child(
                    text("Day")
                        .font(theme.ty.xs_medium)
                        .color(if by_day { pal.text } else { pal.text_muted }),
                ),
        );

    let total_cost = u.total_cost_usd.max(0.0001);
    let total_tokens = u.total_tokens.max(1) as f64;
    let mut table = col().w_full().gap(4.0).child(
        row()
            .w_full()
            .py(8.0)
            .gap(12.0)
            .border_sides([0.0, 0.0, 1.0, 0.0], pal.border)
            .border_layout()
            .child(text("#").font(theme.ty.xs).color(pal.text_muted).w(24.0))
            .child(
                text(if by_day { "Day" } else { "Model" })
                    .font(theme.ty.xs)
                    .color(pal.text_muted)
                    .grow(1.0),
            )
            .child(text("Cost").font(theme.ty.xs).color(pal.text_muted).w(80.0))
            .child(text("Share").font(theme.ty.xs).color(pal.text_muted).w(68.0))
            .child(text("Tokens").font(theme.ty.xs).color(pal.text_muted).w(80.0)),
    );

    if by_day {
        for (idx, pt) in u
            .daily_points
            .iter()
            .filter(|p| p.cost_usd > 0.0 || p.tokens > 0)
            .rev()
            .enumerate()
        {
            let share = if is_tokens {
                (pt.tokens as f64 / total_tokens * 100.0).clamp(0.0, 100.0)
            } else {
                (pt.cost_usd / total_cost * 100.0).clamp(0.0, 100.0)
            };
            table = table.child(
                row()
                    .key(format!("usage-day-row-{idx}"))
                    .w_full()
                    .py(10.0)
                    .gap(12.0)
                    .center_y()
                    .border_sides([0.0, 0.0, 1.0, 0.0], pal.border.alpha(0.5))
                    .border_layout()
                    .child(
                        text(format!("{}", idx + 1))
                            .font(theme.ty.tnum_xs)
                            .color(pal.text_muted)
                            .w(24.0),
                    )
                    .child(
                        text(pt.label.clone())
                            .font(theme.ty.sm_medium)
                            .color(pal.text)
                            .grow(1.0),
                    )
                    .child(
                        text(format_usd(pt.cost_usd))
                            .font(theme.ty.tnum_sm)
                            .color(pal.text)
                            .w(80.0),
                    )
                    .child(
                        text(format!("{share:.1}%"))
                            .font(theme.ty.tnum_xs)
                            .color(pal.text_muted)
                            .w(68.0),
                    )
                    .child(
                        text(format_compact_tokens(pt.tokens))
                            .font(theme.ty.tnum_xs)
                            .color(pal.text_muted)
                            .w(80.0),
                    ),
            );
        }
    } else {
        let mut row_idx = 0usize;
        for r in &u.model_rows {
            if let Some(pf) = u.provider_filter.as_deref() {
                if r.provider_id != pf {
                    continue;
                }
            }
            let total_tok = r.input_tokens + r.output_tokens;
            let share = if is_tokens {
                (total_tok as f64 / total_tokens * 100.0).clamp(0.0, 100.0)
            } else {
                (r.cost_usd / total_cost * 100.0).clamp(0.0, 100.0)
            };
            let bar_col = provider_chart_color(&r.provider_id, theme.mode);
            let brand_col = provider_brand_color(&r.provider_id, theme.mode);
            let bar_w = (share as f32 / 100.0 * 320.0).max(24.0);

            table = table.child(
                row()
                    .key(format!("usage-model-row-{row_idx}"))
                    .w_full()
                    .py(12.0)
                    .gap(12.0)
                    .center_y()
                    .border_sides([0.0, 0.0, 1.0, 0.0], pal.border.alpha(0.45))
                    .border_layout()
                    .child(
                        text(format!("{}", row_idx + 1))
                            .font(theme.ty.tnum_xs)
                            .color(pal.text_muted)
                            .w(24.0),
                    )
                    .child(
                        col()
                            .grow(1.0)
                            .shrink()
                            .min_w(0.0)
                            .gap(6.0)
                            .child(
                                row()
                                    .gap(8.0)
                                    .center_y()
                                    .child(
                                        icon(icons::provider_icon(&r.provider_id), 14.0)
                                            .color(brand_col),
                                    )
                                    .child(
                                        text(r.model_label.clone())
                                            .font(theme.ty.sm_medium)
                                            .color(pal.text)
                                            .truncate(),
                                    ),
                            )
                            .child(el().w(bar_w).h(2.0).radius(radii::FULL).fill(bar_col)),
                    )
                    .child(
                        text(format_usd(r.cost_usd))
                            .font(theme.ty.tnum_sm)
                            .color(pal.text)
                            .w(80.0),
                    )
                    .child(
                        text(format!("{share:.1}%"))
                            .font(theme.ty.tnum_xs)
                            .color(pal.text_muted)
                            .w(68.0),
                    )
                    .child(
                        text(format_compact_tokens(total_tok))
                            .font(theme.ty.tnum_xs)
                            .color(pal.text_muted)
                            .w(80.0),
                    ),
            );
            row_idx += 1;
        }
    }

    col()
        .key("usage-breakdown-section")
        .w_full()
        .gap(10.0)
        .child(
            row()
                .w_full()
                .center_y()
                .child(text("Breakdown").font(theme.ty.sm_semibold).color(pal.text))
                .child(spacer())
                .child(toggle),
        )
        .child(table)
}

fn limits_tab_body(state: &UiState, theme: &ResolvedTheme) -> El {
    let pal = &theme.palette;
    let mut page = col()
        .w_full()
        .max_w(1020.0)
        .px(120.0)
        .py(32.0)
        .gap(18.0);

    if state.usage.limits.is_empty() {
        page = page.child(
            text("No provider on the selected environments reports subscription limits.")
                .font(theme.ty.sm)
                .color(pal.text_muted),
        );
        return page;
    }

    page = page.child(
        text("Subscription limits")
            .font(theme.ty.sm_semibold)
            .color(pal.text),
    );

    for (idx, lim) in state.usage.limits.iter().enumerate() {
        let pct = lim.used_pct.clamp(0.0, 100.0);
        let fill_col = if pct >= 90.0 {
            pal.error
        } else if pct >= 75.0 {
            pal.warning
        } else {
            pal.success
        };

        page = page.child(
            col()
                .key(format!("usage-limit-{idx}"))
                .w_full()
                .py(12.0)
                .gap(8.0)
                .border_sides([0.0, 0.0, 1.0, 0.0], pal.border)
                .border_layout()
                .child(
                    row()
                        .w_full()
                        .center_y()
                        .child(
                            text(lim.provider_label.clone())
                                .font(theme.ty.sm_medium)
                                .color(pal.text),
                        )
                        .child(spacer())
                        .child(
                            text(format!(
                                "{} · {:.0}% used · {}",
                                lim.window_label, pct, lim.resets_in
                            ))
                            .font(theme.ty.tnum_xs)
                            .color(pal.text_muted),
                        ),
                )
                .child(
                    row()
                        .w_full()
                        .h(6.0)
                        .radius(radii::FULL)
                        .fill(pal.surface)
                        .clip_rounded(radii::FULL)
                        .child(el().w_frac(pct / 100.0).h_full().fill(fill_col)),
                ),
        );
    }

    page
}

pub fn format_usd(amount: f64) -> String {
    format!("${amount:.2}")
}

pub fn format_compact_tokens(tokens: u64) -> String {
    if tokens >= 1_000_000 {
        format!("{:.2}M", tokens as f64 / 1_000_000.0)
    } else if tokens >= 1_000 {
        format!("{}K", (tokens as f64 / 1_000.0).round() as u64)
    } else {
        tokens.to_string()
    }
}
