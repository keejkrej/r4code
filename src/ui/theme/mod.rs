//! Theme palettes, tokens, layout constants, typography, and SVG icon registry for `r4code`.

pub mod icons;
pub mod palette;
pub mod typography;

pub use palette::{
    AppearanceMode, ChatWidth, DiffColorScheme, DiffPalette, StatusPillStyle, ThemeMode,
    ThemeOrbs, ThemePreset, ThreadStatusInputs, ThreadStatusKind, UiPalette, build_kit,
    build_rune_theme, diff_palette, palette, project_monogram_colors, provider_brand_color,
    provider_chart_color, resolve_thread_status_pill, rgb, rgba, running_terminal_indicator,
    status_pill_style, terminal_ansi_palette,
};
pub use typography::{
    TypeScale, TypographyConfig, build_kit_type, composer_shadows, dialog_shadows, layout, radii,
};

use rune::Theme;
use rune_kit::Kit;

/// Fully resolved theme bundle consumed by all Wave 3 Rune UI views.
#[derive(Clone, Debug)]
pub struct ResolvedTheme {
    pub preset: ThemePreset,
    pub mode: ThemeMode,
    pub palette: UiPalette,
    pub diff: DiffPalette,
    pub rune_theme: Theme,
    pub kit: Kit,
    pub ty: TypeScale,
}

impl ResolvedTheme {
    pub fn resolve(
        preset: ThemePreset,
        appearance: AppearanceMode,
        system_dark: bool,
        diff_scheme: DiffColorScheme,
        ty_cfg: TypographyConfig,
    ) -> Self {
        let mode = appearance.resolve(system_dark);
        let pal = palette(preset, mode);
        let diff = diff_palette(diff_scheme, mode);
        let rune_theme = build_rune_theme(preset, mode);
        let kit = build_kit(&pal, mode, ty_cfg);
        let ty = TypeScale::from_config(ty_cfg);
        Self {
            preset,
            mode,
            palette: pal,
            diff,
            rune_theme,
            kit,
            ty,
        }
    }

    pub fn is_dark(&self) -> bool {
        self.mode == ThemeMode::Dark
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_12_palettes_resolve_with_exact_spec_tokens() {
        for preset in ThemePreset::ALL {
            for mode in [ThemeMode::Dark, ThemeMode::Light] {
                let resolved = ResolvedTheme::resolve(
                    preset,
                    match mode {
                        ThemeMode::Dark => AppearanceMode::Dark,
                        ThemeMode::Light => AppearanceMode::Light,
                    },
                    true,
                    DiffColorScheme::RedGreen,
                    TypographyConfig::default(),
                );
                assert_eq!(resolved.preset, preset);
                assert_eq!(resolved.mode, mode);
                assert_eq!(resolved.palette.terminal_ansi.len(), 16);
                assert_eq!(resolved.kit.radius.lg, radii::LG);
                assert_eq!(resolved.kit.radius.sm, radii::SM);
                assert_eq!(resolved.kit.radius.md, radii::MD);
                assert_eq!(resolved.kit.radius.xl, radii::XL);
                // Ensure text and canvas have distinct luminance in every preset x mode.
                assert!(
                    (resolved.palette.text.luminance() - resolved.palette.canvas.luminance()).abs()
                        > 0.2,
                    "low contrast for {:?} {:?}",
                    preset,
                    mode
                );
                // Ensure ButtonVariant::Contrast tokens map to accent/accent_fg with readable
                // contrast across rest, hover, and pressed states.
                assert_eq!(resolved.kit.c.bg_contrast, resolved.palette.accent);
                assert_eq!(resolved.kit.c.text_contrast, resolved.palette.accent_fg);
                assert_eq!(resolved.kit.c.icon_contrast, resolved.palette.accent_fg);
                let composite_over = |top: rune::Color, bottom: rune::Color| -> rune::Color {
                    let a = top.a + bottom.a * (1.0 - top.a);
                    if a <= 0.0 {
                        return rune::Color::TRANSPARENT;
                    }
                    let (enc, dec): (fn(f32) -> f32, fn(f32) -> f32) =
                        if rune::theme::blends_srgb() {
                            (rune::theme::srgb_encode, rune::theme::srgb_decode)
                        } else {
                            (|c| c, |c| c)
                        };
                    let mix = |t: f32, b: f32| {
                        dec((enc(t) * top.a + enc(b) * bottom.a * (1.0 - top.a)) / a)
                    };
                    rune::Color {
                        r: mix(top.r, bottom.r),
                        g: mix(top.g, bottom.g),
                        b: mix(top.b, bottom.b),
                        a,
                    }
                };
                let bg = resolved.kit.c.bg_contrast;
                let fg = resolved.kit.c.text_contrast;
                let hover_bg =
                    composite_over(resolved.kit.on(resolved.kit.c.contrast_hover, bg), bg);
                let pressed_bg =
                    composite_over(resolved.kit.on(resolved.kit.c.contrast_pressed, bg), bg);
                for (state_name, surface) in [
                    ("rest", bg),
                    ("hover", hover_bg),
                    ("pressed", pressed_bg),
                ] {
                    let l1 = surface.luminance();
                    let l2 = fg.luminance();
                    let contrast_ratio = (l1.max(l2) + 0.05) / (l1.min(l2) + 0.05);
                    assert!(
                        contrast_ratio >= 4.5,
                        "unreadable contrast button {state_name} ratio {contrast_ratio:.2} for {:?} {:?}",
                        preset,
                        mode
                    );
                }
            }
        }

        // Exact Stock Dark / Light spot checks from docs/parity-spec.md §1.1.
        let sd = palette(ThemePreset::Stock, ThemeMode::Dark);
        assert_eq!(sd.canvas.hex(), "#000000ff");
        assert_eq!(sd.sidebar.hex(), "#000000ff");
        assert_eq!(sd.surface.hex(), "#111111ff");
        assert_eq!(sd.message_surface.hex(), "#141414ff");
        assert_eq!(sd.accent.hex(), "#346bf1ff");

        let sl = palette(ThemePreset::Stock, ThemeMode::Light);
        assert_eq!(sl.canvas.hex(), "#fcfcfcff");
        assert_eq!(sl.sidebar.hex(), "#fafafaff");
        assert_eq!(sl.message_surface.hex(), "#f4f4f5ff");
        assert_eq!(sl.accent.hex(), "#1b4ed8ff");
        assert_eq!(sl.border.hex(), "#e4e4e7ff");

        // Named preset spot checks from §1.2 & §1.3.
        assert_eq!(
            palette(ThemePreset::T3Chat, ThemeMode::Dark).accent.hex(),
            "#a3004cff"
        );
        assert_eq!(
            palette(ThemePreset::Grove, ThemeMode::Dark).canvas.hex(),
            "#1b2821ff"
        );
        assert_eq!(
            palette(ThemePreset::Ocean, ThemeMode::Light).accent.hex(),
            "#2672afff"
        );
        assert_eq!(
            palette(ThemePreset::Ember, ThemeMode::Dark).accent.hex(),
            "#f09a64ff"
        );
        assert_eq!(
            palette(ThemePreset::Iris, ThemeMode::Light).sidebar.hex(),
            "#edeaf4ff"
        );
    }

    #[test]
    fn status_pill_priority_order_is_strict() {
        let all_on = ThreadStatusInputs {
            has_pending_approval: true,
            has_pending_user_input: true,
            has_guest_request: true,
            is_offline_or_reconnecting: true,
            is_working: true,
            is_waiting_subagent: true,
            has_unseen_failure: true,
            has_plan_ready: true,
            has_unseen_completion: true,
        };
        assert_eq!(
            resolve_thread_status_pill(all_on),
            Some(ThreadStatusKind::PendingApproval)
        );

        let mut flags = all_on;
        flags.has_pending_approval = false;
        assert_eq!(
            resolve_thread_status_pill(flags),
            Some(ThreadStatusKind::AwaitingInput)
        );
        flags.has_pending_user_input = false;
        assert_eq!(
            resolve_thread_status_pill(flags),
            Some(ThreadStatusKind::GuestRequest)
        );
        flags.has_guest_request = false;
        assert_eq!(
            resolve_thread_status_pill(flags),
            Some(ThreadStatusKind::Offline)
        );
        flags.is_offline_or_reconnecting = false;
        assert_eq!(
            resolve_thread_status_pill(flags),
            Some(ThreadStatusKind::Working)
        );
        assert!(status_pill_style(ThreadStatusKind::Working, ThemeMode::Dark).pulse);
        flags.is_working = false;
        assert_eq!(
            resolve_thread_status_pill(flags),
            Some(ThreadStatusKind::Waiting)
        );
        flags.is_waiting_subagent = false;
        assert_eq!(
            resolve_thread_status_pill(flags),
            Some(ThreadStatusKind::Failed)
        );
        flags.has_unseen_failure = false;
        assert_eq!(
            resolve_thread_status_pill(flags),
            Some(ThreadStatusKind::PlanReady)
        );
        flags.has_plan_ready = false;
        assert_eq!(
            resolve_thread_status_pill(flags),
            Some(ThreadStatusKind::Completed)
        );
        flags.has_unseen_completion = false;
        assert_eq!(resolve_thread_status_pill(flags), None);
    }

    #[test]
    fn icon_registry_resolves_core_icons_and_providers() {
        for name in [
            "panel-left",
            "panel-right",
            "panel-bottom",
            "git-branch",
            "git-pull-request",
            "terminal",
            "shield-check",
            "settings",
            "search",
            "r4-mark",
            "shield-alert",
            "shield-question",
            "sun",
            "moon",
            "paintbrush",
            "copy",
            "wrap-text",
            "rust-file",
            "flask-conical",
            "external-link",
            "list-todo",
            "diff",
            "github",
        ] {
            assert!(icons::by_name(name).is_some(), "missing icon {name}");
        }
        assert_eq!(ThemePreset::Stock.label(), "T3 Code");
        assert_eq!(icons::language_icon("src/main.rs").name, "rust-file");
        assert_eq!(
            provider_brand_color("claude", ThemeMode::Dark).hex(),
            "#d97757ff"
        );
        for preset in ThemePreset::ALL {
            let orbs = preset.orbs();
            assert_ne!(orbs.light_top.hex(), orbs.dark_bottom.hex());
        }
        assert_eq!(icons::provider_icon("claude").name, "provider-claude");
        assert_eq!(icons::provider_icon("claudeAgent").name, "provider-claude");
        assert_eq!(icons::provider_icon("codex").name, "provider-codex");
        assert_eq!(icons::provider_icon("openai").name, "provider-codex");
        assert_eq!(icons::provider_icon("pi").name, "provider-pi");
        assert_eq!(icons::provider_icon("agy").name, "provider-agy");
        assert_eq!(icons::provider_icon("antigravity").name, "provider-agy");
        assert_eq!(icons::provider_icon("cursor").name, "provider-cursor");
        assert_eq!(icons::provider_icon("opencode").name, "provider-opencode");
        assert_eq!(icons::provider_icon("grok").name, "provider-grok");
        assert_eq!(icons::provider_icon("kiro").name, "provider-kiro");
        assert_eq!(icons::provider_icon("muse").name, "provider-muse");
        assert_eq!(icons::provider_icon("fx").name, "provider-fx");
        assert_eq!(icons::provider_icon("acp-registry").name, "provider-acp");
        assert_eq!(icons::provider_icon("anthropic").name, "provider-anthropic");
        assert_eq!(icons::provider_icon("openrouter").name, "provider-openrouter");
        assert_eq!(icons::provider_icon("ollama").name, "provider-ollama");
        assert_eq!(icons::provider_icon("copilot").name, "provider-copilot");
        assert_eq!(icons::provider_icon("github").name, "github");
        assert_eq!(icons::provider_icon("gemini").name, "provider-gemini");
        assert_eq!(icons::provider_icon("deepseek").name, "provider-deepseek");

        // Every custom SVG icon must have a valid resolved viewBox for Rune's rasterizer.
        for id in [
            "claude", "codex", "pi", "antigravity", "cursor", "opencode", "grok", "kiro",
            "muse", "fx", "acp", "anthropic", "openrouter", "ollama", "copilot", "github",
            "gemini", "deepseek",
        ] {
            let ic = icons::provider_icon(id);
            assert!(ic.view_box().is_some(), "invalid viewBox for {id}");
        }
        assert!(icons::R4_MARK.view_box().is_some());
        assert!(icons::RUST_FILE.view_box().is_some());
        assert!(icons::TS_FILE.view_box().is_some());
        assert!(icons::TOML_FILE.view_box().is_some());
        assert!(icons::MD_FILE.view_box().is_some());
    }
}
