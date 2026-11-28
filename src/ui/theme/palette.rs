//! Exact 6 dual-mode theme palettes (12 palettes), diff color schemes,
//! 8-state thread status pill colors, terminal ANSI palettes, and Rune/Kit builders
//! matching `docs/parity-spec.md` §1 pixel-for-pixel.

use rune::color::srgb_decode;
use rune::{Anim, Color, Curve, Easing, Spring, Theme};
use rune_kit::{Kit, PaletteFocus, PaletteSeed, StateColors};
use serde::{Deserialize, Serialize};

use super::typography::{TypographyConfig, build_kit_type, radii};

/// The 6 built-in dual-mode theme presets from T3 Code.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ThemePreset {
    #[default]
    Stock,
    T3Chat,
    Grove,
    Ocean,
    Ember,
    Iris,
}

impl ThemePreset {
    pub const ALL: [ThemePreset; 6] = [
        ThemePreset::Stock,
        ThemePreset::T3Chat,
        ThemePreset::Grove,
        ThemePreset::Ocean,
        ThemePreset::Ember,
        ThemePreset::Iris,
    ];

    pub const fn id(self) -> &'static str {
        match self {
            ThemePreset::Stock => "stock",
            ThemePreset::T3Chat => "t3-chat",
            ThemePreset::Grove => "grove",
            ThemePreset::Ocean => "ocean",
            ThemePreset::Ember => "ember",
            ThemePreset::Iris => "iris",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            ThemePreset::Stock => "T3 Code",
            ThemePreset::T3Chat => "T3 Chat",
            ThemePreset::Grove => "Grove",
            ThemePreset::Ocean => "Ocean",
            ThemePreset::Ember => "Ember",
            ThemePreset::Iris => "Iris",
        }
    }

    pub fn from_id(id: &str) -> Option<ThemePreset> {
        match id {
            "stock" | "t3-code" => Some(ThemePreset::Stock),
            "t3-chat" => Some(ThemePreset::T3Chat),
            "grove" => Some(ThemePreset::Grove),
            "ocean" => Some(ThemePreset::Ocean),
            "ember" => Some(ThemePreset::Ember),
            "iris" => Some(ThemePreset::Iris),
            _ => None,
        }
    }

    /// Four preview swatch colors `(canvas, sidebar, accent, message_action)` for Settings theme cards.
    pub fn swatches(self, mode: ThemeMode) -> [Color; 4] {
        let p = palette(self, mode);
        [p.canvas, p.sidebar, p.accent, p.message_action]
    }

    /// Dual spherical gradient orb tokens `(light_orb, dark_orb)` matching real T3 Code's Settings -> Appearance cards.
    pub fn orbs(self) -> ThemeOrbs {
        match self {
            ThemePreset::Stock => ThemeOrbs {
                light_top: rgb(0xffffff),
                light_bottom: rgb(0xc7d2fe),
                dark_top: rgb(0x272b3a),
                dark_bottom: rgb(0x050508),
            },
            ThemePreset::T3Chat => ThemeOrbs {
                light_top: rgb(0xff5ca8),
                light_bottom: rgb(0xfbcfe8),
                dark_top: rgb(0x9d0b4f),
                dark_bottom: rgb(0x260717),
            },
            ThemePreset::Grove => ThemeOrbs {
                light_top: rgb(0x6ee7b7),
                light_bottom: rgb(0xe6e3c8),
                dark_top: rgb(0x34a86e),
                dark_bottom: rgb(0x3b4028),
            },
            ThemePreset::Ocean => ThemeOrbs {
                light_top: rgb(0x38bdf8),
                light_bottom: rgb(0xdbeafe),
                dark_top: rgb(0x3b8299),
                dark_bottom: rgb(0x173242),
            },
            ThemePreset::Ember => ThemeOrbs {
                light_top: rgb(0xd97742),
                light_bottom: rgb(0xf5e1d2),
                dark_top: rgb(0x9a5a32),
                dark_bottom: rgb(0x2e1b12),
            },
            ThemePreset::Iris => ThemeOrbs {
                light_top: rgb(0xa78bfa),
                light_bottom: rgb(0xede9fe),
                dark_top: rgb(0x6d4fc2),
                dark_bottom: rgb(0x241942),
            },
        }
    }
}

/// Dual spherical gradient orb palette for Settings -> Appearance theme cards.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ThemeOrbs {
    pub light_top: Color,
    pub light_bottom: Color,
    pub dark_top: Color,
    pub dark_bottom: Color,
}

/// Resolved color appearance.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeMode {
    #[default]
    Dark,
    Light,
}

/// User-facing appearance preference.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AppearanceMode {
    #[default]
    System,
    Dark,
    Light,
}

impl AppearanceMode {
    pub const fn resolve(self, system_dark: bool) -> ThemeMode {
        match self {
            AppearanceMode::System => {
                if system_dark {
                    ThemeMode::Dark
                } else {
                    ThemeMode::Light
                }
            }
            AppearanceMode::Dark => ThemeMode::Dark,
            AppearanceMode::Light => ThemeMode::Light,
        }
    }

    pub const fn cycle(self) -> AppearanceMode {
        match self {
            AppearanceMode::System => AppearanceMode::Dark,
            AppearanceMode::Dark => AppearanceMode::Light,
            AppearanceMode::Light => AppearanceMode::System,
        }
    }
}

/// Diff colorblind scheme from `docs/parity-spec.md` §1.4.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DiffColorScheme {
    #[default]
    RedGreen,
    BlueOrange,
}

/// Chat lane width preset from `docs/parity-spec.md` §2.1.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ChatWidth {
    #[default]
    Comfortable,
    Wide,
    Full,
}

impl ChatWidth {
    pub const fn max_width_px(self) -> Option<f32> {
        match self {
            ChatWidth::Comfortable => Some(736.0),
            ChatWidth::Wide => Some(1152.0),
            ChatWidth::Full => None,
        }
    }
}

/// Thread status pill states in strict evaluation priority order (`docs/parity-spec.md` §1.5).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ThreadStatusKind {
    PendingApproval,
    AwaitingInput,
    GuestRequest,
    Offline,
    Working,
    Waiting,
    Failed,
    PlanReady,
    Completed,
    #[default]
    Idle,
}

impl ThreadStatusKind {
    /// Lower number = higher display priority (1..=9; 10 for Idle).
    pub const fn priority(self) -> u8 {
        match self {
            ThreadStatusKind::PendingApproval => 1,
            ThreadStatusKind::AwaitingInput => 2,
            ThreadStatusKind::GuestRequest => 3,
            ThreadStatusKind::Offline => 4,
            ThreadStatusKind::Working => 5,
            ThreadStatusKind::Waiting => 6,
            ThreadStatusKind::Failed => 7,
            ThreadStatusKind::PlanReady => 8,
            ThreadStatusKind::Completed => 9,
            ThreadStatusKind::Idle => 10,
        }
    }

    pub const fn default_label(self) -> &'static str {
        match self {
            ThreadStatusKind::PendingApproval => "Pending Approval",
            ThreadStatusKind::AwaitingInput => "Awaiting Input",
            ThreadStatusKind::GuestRequest => "Guest Request",
            ThreadStatusKind::Offline => "Offline",
            ThreadStatusKind::Working => "Working",
            ThreadStatusKind::Waiting => "Waiting",
            ThreadStatusKind::Failed => "Failed",
            ThreadStatusKind::PlanReady => "Plan Ready",
            ThreadStatusKind::Completed => "Completed",
            ThreadStatusKind::Idle => "",
        }
    }
}

/// Flags used to compute the winning thread status pill in strict priority order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ThreadStatusInputs {
    pub has_pending_approval: bool,
    pub has_pending_user_input: bool,
    pub has_guest_request: bool,
    pub is_offline_or_reconnecting: bool,
    pub is_working: bool,
    pub is_waiting_subagent: bool,
    pub has_unseen_failure: bool,
    pub has_plan_ready: bool,
    pub has_unseen_completion: bool,
}

/// Resolves the highest-priority status pill according to `Sidebar.logic.ts::resolveThreadStatusPill`.
pub const fn resolve_thread_status_pill(inputs: ThreadStatusInputs) -> Option<ThreadStatusKind> {
    if inputs.has_pending_approval {
        Some(ThreadStatusKind::PendingApproval)
    } else if inputs.has_pending_user_input {
        Some(ThreadStatusKind::AwaitingInput)
    } else if inputs.has_guest_request {
        Some(ThreadStatusKind::GuestRequest)
    } else if inputs.is_offline_or_reconnecting {
        Some(ThreadStatusKind::Offline)
    } else if inputs.is_working {
        Some(ThreadStatusKind::Working)
    } else if inputs.is_waiting_subagent {
        Some(ThreadStatusKind::Waiting)
    } else if inputs.has_unseen_failure {
        Some(ThreadStatusKind::Failed)
    } else if inputs.has_plan_ready {
        Some(ThreadStatusKind::PlanReady)
    } else if inputs.has_unseen_completion {
        Some(ThreadStatusKind::Completed)
    } else {
        None
    }
}

/// Visual tokens for a thread status pill.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StatusPillStyle {
    pub label: &'static str,
    pub dot: Color,
    pub text: Color,
    pub pulse: bool,
}

/// Exact dot/text/pulse tokens for each thread status pill (`docs/parity-spec.md` §1.5).
pub fn status_pill_style(kind: ThreadStatusKind, mode: ThemeMode) -> StatusPillStyle {
    let dark = mode == ThemeMode::Dark;
    match kind {
        ThreadStatusKind::PendingApproval => StatusPillStyle {
            label: "Pending Approval",
            dot: if dark { rgba(252, 211, 77, 0.90) } else { rgb(0xf59e0b) },
            text: if dark { rgba(252, 211, 77, 0.90) } else { rgb(0xd97706) },
            pulse: false,
        },
        ThreadStatusKind::AwaitingInput => StatusPillStyle {
            label: "Awaiting Input",
            dot: if dark { rgba(165, 180, 252, 0.90) } else { rgb(0x6366f1) },
            text: if dark { rgba(165, 180, 252, 0.90) } else { rgb(0x4f46e5) },
            pulse: false,
        },
        ThreadStatusKind::GuestRequest => StatusPillStyle {
            label: "Guest Request",
            dot: rgb(0xd946ef),
            text: if dark { rgb(0xf0abfc) } else { rgb(0xc026d3) },
            pulse: false,
        },
        ThreadStatusKind::Offline => StatusPillStyle {
            label: "Offline",
            dot: if dark { rgb(0xa3a3a3) } else { rgb(0x71717b) },
            text: if dark { rgb(0xa3a3a3) } else { rgb(0x71717b) },
            pulse: false,
        },
        ThreadStatusKind::Working => StatusPillStyle {
            label: "Working",
            dot: if dark { rgba(125, 211, 252, 0.80) } else { rgb(0x0ea5e9) },
            text: if dark { rgba(125, 211, 252, 0.80) } else { rgb(0x0284c7) },
            pulse: true,
        },
        ThreadStatusKind::Waiting => StatusPillStyle {
            label: "Waiting",
            dot: if dark { rgb(0xa3a3a3) } else { rgb(0x71717b) },
            text: if dark { rgb(0xa3a3a3) } else { rgb(0x71717b) },
            pulse: false,
        },
        ThreadStatusKind::Failed => StatusPillStyle {
            label: "Failed",
            dot: if dark { rgba(252, 165, 165, 0.90) } else { rgb(0xef4444) },
            text: if dark { rgba(252, 165, 165, 0.90) } else { rgb(0xdc2626) },
            pulse: false,
        },
        ThreadStatusKind::PlanReady => StatusPillStyle {
            label: "Plan Ready",
            dot: if dark { rgba(196, 181, 253, 0.90) } else { rgb(0x8b5cf6) },
            text: if dark { rgba(196, 181, 253, 0.90) } else { rgb(0x7c3aed) },
            pulse: false,
        },
        ThreadStatusKind::Completed => StatusPillStyle {
            label: "Completed",
            dot: if dark { rgba(110, 231, 183, 0.90) } else { rgb(0x10b981) },
            text: if dark { rgba(110, 231, 183, 0.90) } else { rgb(0x059669) },
            pulse: false,
        },
        ThreadStatusKind::Idle => StatusPillStyle {
            label: "",
            dot: Color::TRANSPARENT,
            text: Color::TRANSPARENT,
            pulse: false,
        },
    }
}

/// Inline pulsing running-terminal icon color (`docs/parity-spec.md` §1.5).
pub fn running_terminal_indicator(mode: ThemeMode) -> Color {
    match mode {
        ThemeMode::Dark => rgba(94, 234, 212, 0.90),
        ThemeMode::Light => rgb(0x0d9488),
    }
}

/// Theme-independent diff semantic colors (`docs/parity-spec.md` §1.4).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DiffPalette {
    pub add_accent: Color,
    pub add_fg: Color,
    pub add_line_bg: Color,
    pub add_word_bg: Color,
    pub del_accent: Color,
    pub del_fg: Color,
    pub del_line_bg: Color,
    pub del_word_bg: Color,
    pub modified_icon: Color,
}

pub fn diff_palette(scheme: DiffColorScheme, mode: ThemeMode) -> DiffPalette {
    let dark = mode == ThemeMode::Dark;
    match (scheme, dark) {
        (DiffColorScheme::RedGreen, true) => DiffPalette {
            add_accent: rgb(0x10b981),
            add_fg: rgb(0x34d399),
            add_line_bg: rgba(16, 185, 129, 0.14),
            add_word_bg: rgba(16, 185, 129, 0.28),
            del_accent: rgb(0xfb414a),
            del_fg: rgb(0xf87171),
            del_line_bg: rgba(239, 68, 68, 0.15),
            del_word_bg: rgba(239, 68, 68, 0.30),
            modified_icon: rgba(96, 165, 250, 0.65),
        },
        (DiffColorScheme::RedGreen, false) => DiffPalette {
            add_accent: rgb(0x10b981),
            add_fg: rgb(0x047857),
            add_line_bg: rgba(16, 185, 129, 0.12),
            add_word_bg: rgba(16, 185, 129, 0.26),
            del_accent: rgb(0xef4444),
            del_fg: rgb(0xb91c1c),
            del_line_bg: rgba(239, 68, 68, 0.12),
            del_word_bg: rgba(239, 68, 68, 0.24),
            modified_icon: rgb(0x4764a6),
        },
        (DiffColorScheme::BlueOrange, true) => DiffPalette {
            add_accent: rgb(0x60a5fa),
            add_fg: rgb(0x60a5fa),
            add_line_bg: rgba(96, 165, 250, 0.14),
            add_word_bg: rgba(96, 165, 250, 0.28),
            del_accent: rgb(0xfb923c),
            del_fg: rgb(0xfb923c),
            del_line_bg: rgba(251, 146, 60, 0.15),
            del_word_bg: rgba(251, 146, 60, 0.30),
            modified_icon: rgba(163, 163, 163, 0.65),
        },
        (DiffColorScheme::BlueOrange, false) => DiffPalette {
            add_accent: rgb(0x2563eb),
            add_fg: rgb(0x2563eb),
            add_line_bg: rgba(37, 99, 235, 0.12),
            add_word_bg: rgba(37, 99, 235, 0.24),
            del_accent: rgb(0xea580c),
            del_fg: rgb(0xea580c),
            del_line_bg: rgba(234, 88, 12, 0.12),
            del_word_bg: rgba(234, 88, 12, 0.24),
            modified_icon: rgb(0x71717b),
        },
    }
}

/// Complete semantic UI palette matching `docs/parity-spec.md` §1.1–1.3 and §1.6.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UiPalette {
    pub canvas: Color,
    pub sidebar: Color,
    pub toolbar: Color,
    pub toolbar_border: Color,
    pub toolbar_control: Color,
    pub toolbar_control_hover: Color,
    pub surface: Color,
    pub surface_raised: Color,
    pub surface_overlay: Color,
    pub message_surface: Color,
    pub message_foreground: Color,
    pub sidebar_row_hover: Color,
    pub sidebar_row_selected: Color,
    pub sidebar_row_active: Color,
    pub border: Color,
    pub sidebar_border: Color,
    pub input: Color,
    pub text: Color,
    pub text_muted: Color,
    pub sidebar_foreground: Color,
    pub sidebar_muted_fg: Color,
    pub secondary_label: Color,
    pub icon_muted: Color,
    pub placeholder: Color,
    pub accent: Color,
    pub accent_fg: Color,
    pub focus: Color,
    pub message_action: Color,
    pub message_action_hover: Color,
    pub message_action_fg: Color,
    pub accent_surface: Color,
    pub accent_surface_fg: Color,
    pub secondary: Color,
    pub muted: Color,
    pub error: Color,
    pub error_fg: Color,
    pub error_surface: Color,
    pub warning: Color,
    pub warning_fg: Color,
    pub warning_surface: Color,
    pub success: Color,
    pub success_fg: Color,
    pub info: Color,
    pub info_fg: Color,
    pub guest: Color,
    pub guest_fg: Color,
    pub guest_surface: Color,
    pub update: Color,
    pub update_fg: Color,
    pub update_surface: Color,
    pub code_bg: Color,
    pub code_fg: Color,
    pub terminal_bg: Color,
    pub terminal_fg: Color,
    pub terminal_cursor: Color,
    pub terminal_selection: Color,
    pub scrollbar_thumb: Color,
    pub scrollbar_hover: Color,
    pub search_match: Color,
    pub search_match_fg: Color,
    pub search_match_active: Color,
    pub search_match_active_fg: Color,
    pub dialog_scrim: Color,
    pub dialog_bg: Color,
    pub command_palette_bg: Color,
    pub sidebar_brand_top: Color,
    pub sidebar_brand_mid: Color,
    pub sidebar_brand_glow: Color,
    pub sidebar_brand_fg: Color,
    pub send_cta_bg: Color,
    pub send_cta_border: Color,
    pub send_cta_glow: Color,
    pub send_cta_fg: Color,
    pub stop_cta_bg: Color,
    pub stop_cta_fg: Color,
    pub approval_amber: Color,
    pub approval_amber_bg: Color,
    pub terminal_ansi: [Color; 16],
}

/// Exact provider brand accent color matching `t3code`'s `ProviderInstanceIcon.tsx`
/// and `packages/provider-*/src/client.ts` (`fill.light` / `fill.dark`).
pub fn provider_brand_color(provider_id: &str, mode: ThemeMode) -> Color {
    let lower = provider_id.trim().to_ascii_lowercase();
    if lower.contains("claude") {
        rgb(0xd97757)
    } else if lower.contains("antigravity") || lower.contains("agy") {
        rgb(0x5b87bf)
    } else if lower.contains("kiro") {
        rgb(0x9046ff)
    } else if lower.contains("muse") {
        rgb(0x0081fb)
    } else if lower.contains("gemini") || lower.contains("google") {
        rgb(0x4285f4)
    } else if lower.contains("deepseek") {
        rgb(0x4d6bfe)
    } else if lower.contains("cursor") {
        match mode {
            ThemeMode::Dark => rgb(0xedecec),
            ThemeMode::Light => rgb(0x26251e),
        }
    } else if lower.contains("opencode") {
        match mode {
            ThemeMode::Dark => rgb(0xf1ecec),
            ThemeMode::Light => rgb(0x211e1e),
        }
    } else if lower.contains("codex")
        || lower.contains("openai")
        || lower == "pi"
        || lower.starts_with("pi-")
        || lower.starts_with("pi_")
        || lower.contains("grok")
        || lower == "xai"
        || lower == "fx"
        || lower.starts_with("fx-")
        || lower.contains("acp")
        || lower.contains("anthropic")
        || lower.contains("openrouter")
        || lower.contains("ollama")
        || lower.contains("copilot")
        || lower.contains("github")
    {
        match mode {
            ThemeMode::Dark => rgb(0xf5f5f5),
            ThemeMode::Light => rgb(0x0f0f0f),
        }
    } else {
        match mode {
            ThemeMode::Dark => rgb(0xa1a1aa),
            ThemeMode::Light => rgb(0x52525b),
        }
    }
}

/// High-contrast series color for Usage charts and breakdown proportion bars.
pub fn provider_chart_color(provider_id: &str, mode: ThemeMode) -> Color {
    let lower = provider_id.trim().to_ascii_lowercase();
    if lower.contains("codex") || lower.contains("openai") {
        match mode {
            ThemeMode::Dark => rgb(0xe5e5ea),
            ThemeMode::Light => rgb(0x27272a),
        }
    } else if lower == "pi" || lower.starts_with("pi-") || lower.starts_with("pi_") {
        rgb(0xa78bfa)
    } else if lower.contains("cursor") {
        rgb(0x38bdf8)
    } else if lower.contains("opencode") {
        rgb(0x34d399)
    } else if lower.contains("grok") || lower == "xai" {
        rgb(0xfbbf24)
    } else {
        provider_brand_color(provider_id, mode)
    }
}

/// Project monogram badge `(background, foreground)` calibrated for dark and light modes.
pub fn project_monogram_colors(hue: u16, mode: ThemeMode) -> (Color, Color) {
    let dark = mode == ThemeMode::Dark;
    match hue % 360 {
        0..=59 => {
            if dark {
                (rgba(245, 158, 11, 0.18), rgb(0xfbbf24))
            } else {
                (rgba(217, 119, 6, 0.14), rgb(0xb45309))
            }
        }
        60..=179 => {
            if dark {
                (rgba(16, 185, 129, 0.18), rgb(0x34d399))
            } else {
                (rgba(5, 150, 105, 0.14), rgb(0x047857))
            }
        }
        180..=259 => {
            if dark {
                (rgba(59, 130, 246, 0.20), rgb(0x60a5fa))
            } else {
                (rgba(37, 99, 235, 0.14), rgb(0x1d4ed8))
            }
        }
        260..=319 => {
            if dark {
                (rgba(168, 85, 247, 0.20), rgb(0xc084fc))
            } else {
                (rgba(147, 51, 234, 0.14), rgb(0x7e22ce))
            }
        }
        _ => {
            if dark {
                (rgba(244, 63, 94, 0.20), rgb(0xfb7185))
            } else {
                (rgba(225, 29, 72, 0.14), rgb(0xbe123c))
            }
        }
    }
}

/// Convert a 24-bit sRGB hex (`0xRRGGBB`) to linear `rune::Color`.
#[inline]
pub fn rgb(hex24: u32) -> Color {
    let r = ((hex24 >> 16) & 0xff) as f32 / 255.0;
    let g = ((hex24 >> 8) & 0xff) as f32 / 255.0;
    let b = (hex24 & 0xff) as f32 / 255.0;
    Color {
        r: srgb_decode(r),
        g: srgb_decode(g),
        b: srgb_decode(b),
        a: 1.0,
    }
}

/// Convert sRGB bytes + straight alpha (`0.0..=1.0`) to linear `rune::Color`.
#[inline]
pub fn rgba(r: u8, g: u8, b: u8, a: f32) -> Color {
    Color {
        r: srgb_decode(r as f32 / 255.0),
        g: srgb_decode(g as f32 / 255.0),
        b: srgb_decode(b as f32 / 255.0),
        a,
    }
}

/// Terminal 16-color ANSI palette (`docs/parity-spec.md` §1.6).
pub fn terminal_ansi_palette(mode: ThemeMode) -> [Color; 16] {
    match mode {
        ThemeMode::Dark => [
            rgb(0x000000),
            rgb(0xcd3131),
            rgb(0x0dbc79),
            rgb(0xe5e510),
            rgb(0x2472c8),
            rgb(0xbc3fbc),
            rgb(0x11a8cd),
            rgb(0xe5e5e5),
            rgb(0x666666),
            rgb(0xf14c4c),
            rgb(0x23d18b),
            rgb(0xf5f543),
            rgb(0x3b8eea),
            rgb(0xd670d6),
            rgb(0x29b8db),
            rgb(0xe5e5e5),
        ],
        ThemeMode::Light => [
            rgb(0x000000),
            rgb(0xcd3131),
            rgb(0x107c10),
            rgb(0x949800),
            rgb(0x0451a5),
            rgb(0xbc05bc),
            rgb(0x0598bc),
            rgb(0x555555),
            rgb(0x666666),
            rgb(0xcd3131),
            rgb(0x14ce14),
            rgb(0xb5ba00),
            rgb(0x0451a5),
            rgb(0xbc05bc),
            rgb(0x0598bc),
            rgb(0xa5a5a5),
        ],
    }
}

/// Returns the exact semantic palette for any of the 6 presets x 2 appearances.
pub fn palette(preset: ThemePreset, mode: ThemeMode) -> UiPalette {
    match (preset, mode) {
        (ThemePreset::Stock, ThemeMode::Dark) => stock_dark(),
        (ThemePreset::Stock, ThemeMode::Light) => stock_light(),
        (ThemePreset::T3Chat, ThemeMode::Dark) => t3_chat_dark(),
        (ThemePreset::T3Chat, ThemeMode::Light) => t3_chat_light(),
        (ThemePreset::Grove, ThemeMode::Dark) => grove_dark(),
        (ThemePreset::Grove, ThemeMode::Light) => grove_light(),
        (ThemePreset::Ocean, ThemeMode::Dark) => ocean_dark(),
        (ThemePreset::Ocean, ThemeMode::Light) => ocean_light(),
        (ThemePreset::Ember, ThemeMode::Dark) => ember_dark(),
        (ThemePreset::Ember, ThemeMode::Light) => ember_light(),
        (ThemePreset::Iris, ThemeMode::Dark) => iris_dark(),
        (ThemePreset::Iris, ThemeMode::Light) => iris_light(),
    }
}

fn stock_dark() -> UiPalette {
    UiPalette {
        canvas: rgb(0x000000),
        sidebar: rgb(0x000000),
        toolbar: rgb(0x000000),
        toolbar_border: rgba(255, 255, 255, 0.08),
        toolbar_control: rgb(0x111111),
        toolbar_control_hover: rgb(0x141414),
        surface: rgb(0x111111),
        surface_raised: rgb(0x111111),
        surface_overlay: rgb(0x111111),
        message_surface: rgb(0x141414),
        message_foreground: rgb(0xf5f5f5),
        sidebar_row_hover: rgba(255, 255, 255, 0.08),
        sidebar_row_selected: rgba(255, 255, 255, 0.07),
        sidebar_row_active: rgba(255, 255, 255, 0.11),
        border: rgba(255, 255, 255, 0.08),
        sidebar_border: rgba(255, 255, 255, 0.08),
        input: rgba(255, 255, 255, 0.11),
        text: rgb(0xf5f5f5),
        text_muted: rgb(0x818181),
        sidebar_foreground: rgb(0xf1f3f7),
        sidebar_muted_fg: rgb(0xa3a3a3),
        secondary_label: rgb(0x8f8f8f),
        icon_muted: rgb(0x818181),
        placeholder: rgb(0x818181),
        accent: rgb(0x346bf1),
        accent_fg: rgb(0xffffff),
        focus: rgb(0x346bf1),
        message_action: rgb(0x346bf1),
        message_action_hover: rgb(0x3061d9),
        message_action_fg: rgb(0xffffff),
        accent_surface: rgb(0x141414),
        accent_surface_fg: rgb(0xf5f5f5),
        secondary: rgb(0x111111),
        muted: rgb(0x111111),
        error: rgb(0xfb414a),
        error_fg: rgb(0xff6467),
        error_surface: rgb(0x301214),
        warning: rgb(0xfe9a00),
        warning_fg: rgb(0xffb900),
        warning_surface: rgb(0x312108),
        success: rgb(0x10b981),
        success_fg: rgb(0x34d399),
        info: rgb(0x3b82f6),
        info_fg: rgb(0x60a5fa),
        guest: rgb(0xd946ef),
        guest_fg: rgb(0xf0abfc),
        guest_surface: rgba(217, 70, 239, 0.14),
        update: rgb(0x346bf1),
        update_fg: rgb(0x51a2ff),
        update_surface: rgb(0x121b34),
        code_bg: rgb(0x111111),
        code_fg: rgb(0xf5f5f5),
        terminal_bg: rgb(0x0a0a0a),
        terminal_fg: rgb(0xf5f5f5),
        terminal_cursor: rgb(0xb4cbff),
        terminal_selection: rgba(180, 203, 255, 0.25),
        scrollbar_thumb: rgba(255, 255, 255, 0.36),
        scrollbar_hover: rgba(255, 255, 255, 0.45),
        search_match: rgb(0x8c6c1f),
        search_match_fg: rgb(0xf5f5f5),
        search_match_active: rgb(0xeea52b),
        search_match_active_fg: rgb(0x21180a),
        dialog_scrim: rgba(0, 0, 0, 0.64),
        dialog_bg: rgb(0x000000),
        command_palette_bg: rgba(0, 0, 0, 0.84),
        sidebar_brand_top: rgb(0x141233),
        sidebar_brand_mid: rgb(0x282159),
        sidebar_brand_glow: rgba(110, 92, 231, 0.44),
        sidebar_brand_fg: rgb(0xffffff),
        send_cta_bg: rgb(0x2d2b73),
        send_cta_border: rgba(139, 134, 255, 0.55),
        send_cta_glow: rgba(99, 102, 241, 0.45),
        send_cta_fg: rgb(0xe4e6ff),
        stop_cta_bg: rgb(0xdc2626),
        stop_cta_fg: rgb(0xffffff),
        approval_amber: rgb(0xf59e0b),
        approval_amber_bg: rgba(245, 158, 11, 0.14),
        terminal_ansi: terminal_ansi_palette(ThemeMode::Dark),
    }
}

fn stock_light() -> UiPalette {
    UiPalette {
        canvas: rgb(0xfcfcfc),
        sidebar: rgb(0xfafafa),
        toolbar: rgb(0xfcfcfc),
        toolbar_border: rgb(0xe4e4e7),
        toolbar_control: rgb(0xffffff),
        toolbar_control_hover: rgb(0xf4f4f5),
        surface: rgb(0xffffff),
        surface_raised: rgb(0xfcfcfc),
        surface_overlay: rgb(0xffffff),
        message_surface: rgb(0xf4f4f5),
        message_foreground: rgb(0x27272a),
        sidebar_row_hover: rgb(0xfcfcfc),
        sidebar_row_selected: rgb(0xffffff),
        sidebar_row_active: rgb(0xffffff),
        border: rgb(0xe4e4e7),
        sidebar_border: rgb(0xe4e4e7),
        input: rgb(0xd4d4d8),
        text: rgb(0x27272a),
        text_muted: rgb(0x71717b),
        sidebar_foreground: rgb(0x27272a),
        sidebar_muted_fg: rgb(0x71717b),
        secondary_label: rgb(0x71717b),
        icon_muted: rgb(0x71717b),
        placeholder: rgb(0x71717b),
        accent: rgb(0x1b4ed8),
        accent_fg: rgb(0xffffff),
        focus: rgb(0x1b4ed8),
        message_action: rgb(0x1b4ed8),
        message_action_hover: rgb(0x3160db),
        message_action_fg: rgb(0xffffff),
        accent_surface: rgb(0xf4f4f5),
        accent_surface_fg: rgb(0x18181b),
        secondary: rgb(0xfafafa),
        muted: rgb(0xfafafa),
        error: rgb(0xfb2c36),
        error_fg: rgb(0xc10007),
        error_surface: rgb(0xfcebec),
        warning: rgb(0xfe9a00),
        warning_fg: rgb(0xbb4d00),
        warning_surface: rgb(0xfcf4e8),
        success: rgb(0x10b981),
        success_fg: rgb(0x047857),
        info: rgb(0x3b82f6),
        info_fg: rgb(0x1d4ed8),
        guest: rgb(0xd946ef),
        guest_fg: rgb(0xc026d3),
        guest_surface: rgba(217, 70, 239, 0.14),
        update: rgb(0x1b4ed8),
        update_fg: rgb(0x1b4ed8),
        update_surface: rgb(0xe0e6f7),
        code_bg: rgb(0xffffff),
        code_fg: rgb(0x27272a),
        terminal_bg: rgb(0xfcfcfc),
        terminal_fg: rgb(0x27272a),
        terminal_cursor: rgb(0x26384e),
        terminal_selection: rgba(37, 63, 99, 0.20),
        scrollbar_thumb: rgb(0xd9d9d9),
        scrollbar_hover: rgb(0xbfbfbf),
        search_match: rgb(0xffde8b),
        search_match_fg: rgb(0x21180a),
        search_match_active: rgb(0xeea52b),
        search_match_active_fg: rgb(0x21180a),
        dialog_scrim: rgba(252, 252, 252, 0.60),
        dialog_bg: rgb(0xffffff),
        command_palette_bg: rgba(255, 255, 255, 0.94),
        sidebar_brand_top: rgb(0x141233),
        sidebar_brand_mid: rgb(0x282159),
        sidebar_brand_glow: rgba(110, 92, 231, 0.44),
        sidebar_brand_fg: rgb(0xffffff),
        send_cta_bg: rgb(0x4f46e5),
        send_cta_border: rgba(99, 102, 241, 0.45),
        send_cta_glow: rgba(79, 70, 229, 0.30),
        send_cta_fg: rgb(0xffffff),
        stop_cta_bg: rgb(0xdc2626),
        stop_cta_fg: rgb(0xffffff),
        approval_amber: rgb(0xd97706),
        approval_amber_bg: rgba(245, 158, 11, 0.14),
        terminal_ansi: terminal_ansi_palette(ThemeMode::Light),
    }
}

fn t3_chat_dark() -> UiPalette {
    let base = stock_dark();
    UiPalette {
        canvas: rgb(0x1f1a24),
        sidebar: rgb(0x171018),
        toolbar: rgb(0x1f1a24),
        toolbar_border: rgb(0x27242c),
        toolbar_control: rgb(0x29232d),
        toolbar_control_hover: rgb(0x362d3d),
        surface: rgb(0x29232d),
        surface_raised: rgb(0x2c2631),
        surface_overlay: rgb(0x100a0e),
        message_surface: rgb(0x2b2431),
        message_foreground: rgb(0xf2ebfa),
        sidebar_row_hover: rgb(0x261922),
        sidebar_row_selected: rgb(0x261922),
        sidebar_row_active: rgb(0x261922),
        border: rgb(0x27242c),
        sidebar_border: rgb(0x322028),
        input: rgb(0x302029),
        text: rgb(0xf9f8fb),
        text_muted: rgb(0xe7d0dd),
        sidebar_foreground: rgb(0xf4f4f5),
        sidebar_muted_fg: rgb(0xe7d0dd),
        secondary_label: rgb(0xe7d0dd),
        icon_muted: rgb(0x968d9f),
        placeholder: rgb(0x968d9f),
        accent: rgb(0xa3004c),
        accent_fg: rgb(0xfbd0e8),
        focus: rgb(0xdb2777),
        message_action: rgb(0xa3004c),
        message_action_hover: rgb(0xa2004c),
        message_action_fg: rgb(0xfbd0e8),
        accent_surface: rgb(0x463753),
        accent_surface_fg: rgb(0xf9f8fb),
        secondary: rgb(0x362d3d),
        muted: rgb(0x423a45),
        error: rgb(0x9d174d),
        error_fg: rgb(0xfbd0e8),
        error_surface: rgb(0x331a2b),
        warning: rgb(0xf59e0b),
        warning_fg: rgb(0xfbbf24),
        warning_surface: rgb(0x412f20),
        code_bg: rgb(0x1f1a24),
        code_fg: rgb(0xd8c3ef),
        terminal_bg: rgb(0x1f1a24),
        terminal_fg: rgb(0xf9f8fb),
        terminal_cursor: rgb(0xdb2777),
        terminal_selection: rgb(0x362d3d),
        ..base
    }
}

fn t3_chat_light() -> UiPalette {
    let base = stock_light();
    UiPalette {
        canvas: rgb(0xfdf7fd),
        sidebar: rgb(0xf2e1f4),
        toolbar: rgb(0xfdf7fd),
        toolbar_border: rgb(0xeee1ed),
        toolbar_control: rgb(0xfaf3fb),
        toolbar_control_hover: rgb(0xf3e6f5),
        surface: rgb(0xfaf3fb),
        surface_raised: rgb(0xfdfafd),
        surface_overlay: rgb(0xffffff),
        message_surface: rgb(0xf7def2),
        message_foreground: rgb(0x492c61),
        sidebar_row_hover: rgb(0xf8f8f7),
        sidebar_row_selected: rgb(0xf8f8f7),
        sidebar_row_active: rgb(0xf8f8f7),
        border: rgb(0xeee1ed),
        sidebar_border: rgb(0xeceae9),
        input: rgb(0xe7c1dc),
        text: rgb(0x501854),
        text_muted: rgb(0xac1668),
        sidebar_foreground: rgb(0x454554),
        sidebar_muted_fg: rgb(0xac1668),
        secondary_label: rgb(0xac1668),
        icon_muted: rgb(0x8b5f90),
        placeholder: rgb(0x8b5f90),
        accent: rgb(0xdb2777),
        accent_fg: rgb(0xffffff),
        focus: rgb(0xdb2777),
        message_action: rgb(0xdb2777),
        message_action_hover: rgb(0xc12269),
        message_action_fg: rgb(0xffffff),
        accent_surface: rgb(0xf3e6f5),
        accent_surface_fg: rgb(0x501854),
        secondary: rgb(0xf1c4e6),
        muted: rgb(0xeaa7cb),
        error: rgb(0xf7086c),
        error_fg: rgb(0x9d174d),
        error_surface: rgb(0xfde4f1),
        warning: rgb(0xf59e0b),
        warning_fg: rgb(0xb05109),
        warning_surface: rgb(0xfcf0ea),
        code_bg: rgb(0xf5ecf9),
        code_fg: rgb(0x673c8b),
        terminal_bg: rgb(0xfdf7fd),
        terminal_fg: rgb(0x501854),
        terminal_cursor: rgb(0xdb2777),
        terminal_selection: rgb(0xf1c4e6),
        ..base
    }
}

fn grove_dark() -> UiPalette {
    let base = stock_dark();
    UiPalette {
        canvas: rgb(0x1b2821),
        sidebar: rgb(0x21362b),
        toolbar: rgb(0x1b2821),
        toolbar_border: rgb(0x415f4f),
        toolbar_control: rgb(0x2a4b39),
        toolbar_control_hover: rgb(0x325c46),
        surface: rgb(0x1b2821),
        surface_raised: rgb(0x36413c),
        surface_overlay: rgb(0x444d49),
        message_surface: rgb(0x37664d),
        message_foreground: rgb(0xfffaff),
        sidebar_row_hover: rgb(0x2a4938),
        sidebar_row_selected: rgb(0x325c46),
        sidebar_row_active: rgb(0x2f5641),
        border: rgb(0x415f4f),
        sidebar_border: rgb(0x6f7a75),
        input: rgb(0x4f725f),
        text: rgb(0xfffaff),
        text_muted: rgb(0x919595),
        sidebar_foreground: rgb(0xfffaff),
        sidebar_muted_fg: rgb(0x9da3a2),
        secondary_label: rgb(0x919595),
        icon_muted: rgb(0xa9abab),
        placeholder: rgb(0xa9abab),
        accent: rgb(0x69d69a),
        accent_fg: rgb(0x241523),
        focus: rgb(0x69d69a),
        message_action: rgb(0xe3b34e),
        message_action_hover: rgb(0xe6bc63),
        message_action_fg: rgb(0x241523),
        accent_surface: rgb(0x325c46),
        accent_surface_fg: rgb(0xfffaff),
        secondary: rgb(0x2a4b39),
        muted: rgb(0x253e31),
        error: rgb(0xfb414a),
        error_fg: rgb(0xff6668),
        error_surface: rgb(0x3f2c28),
        warning: rgb(0xfe9a00),
        warning_fg: rgb(0xffb900),
        warning_surface: rgb(0x3f3a1c),
        code_bg: rgb(0x28342e),
        code_fg: rgb(0xfffaff),
        terminal_bg: rgb(0x1b2821),
        terminal_fg: rgb(0xfffaff),
        terminal_cursor: rgb(0x69d69a),
        terminal_selection: rgb(0x36654c),
        ..base
    }
}

fn grove_light() -> UiPalette {
    let base = stock_light();
    UiPalette {
        canvas: rgb(0xf3f7f4),
        sidebar: rgb(0xe2ede7),
        toolbar: rgb(0xf3f7f4),
        toolbar_border: rgb(0xcbd5d1),
        toolbar_control: rgb(0xecefed),
        toolbar_control_hover: rgb(0xd5e6dd),
        surface: rgb(0xf3f7f4),
        surface_raised: rgb(0xecefed),
        surface_overlay: rgb(0xe7e9e8),
        message_surface: rgb(0xcce1d7),
        message_foreground: rgb(0x241523),
        sidebar_row_hover: rgb(0xcae0d5),
        sidebar_row_selected: rgb(0xb2d2c3),
        sidebar_row_active: rgb(0xbad7c9),
        border: rgb(0xcbd5d1),
        sidebar_border: rgb(0xcbd3d0),
        input: rgb(0xbecbc5),
        text: rgb(0x241523),
        text_muted: rgb(0x746c73),
        sidebar_foreground: rgb(0x241523),
        sidebar_muted_fg: rgb(0x6b666c),
        secondary_label: rgb(0x746c73),
        icon_muted: rgb(0x716971),
        placeholder: rgb(0x716971),
        accent: rgb(0x1b7d50),
        accent_fg: rgb(0xfffaff),
        focus: rgb(0x1b7d50),
        message_action: rgb(0x8f6410),
        message_action_hover: rgb(0x7e580e),
        message_action_fg: rgb(0xfffaff),
        accent_surface: rgb(0xd5e6dd),
        accent_surface_fg: rgb(0x241523),
        secondary: rgb(0xe2ede7),
        muted: rgb(0xe6f0ea),
        error: rgb(0xfb2c36),
        error_fg: rgb(0xc10007),
        error_surface: rgb(0xf4e7e5),
        warning: rgb(0xfe9a00),
        warning_fg: rgb(0xb64a00),
        warning_surface: rgb(0xf4f0e1),
        code_bg: rgb(0xeef1ef),
        code_fg: rgb(0x241523),
        terminal_bg: rgb(0xf3f7f4),
        terminal_fg: rgb(0x241523),
        terminal_cursor: rgb(0x1b7d50),
        terminal_selection: rgb(0xcce1d7),
        ..base
    }
}

fn ocean_dark() -> UiPalette {
    let base = stock_dark();
    UiPalette {
        canvas: rgb(0x17212b),
        sidebar: rgb(0x1e2d3b),
        toolbar: rgb(0x17212b),
        toolbar_border: rgb(0x405567),
        toolbar_control: rgb(0x293f52),
        toolbar_control_hover: rgb(0x324e66),
        surface: rgb(0x17212b),
        surface_raised: rgb(0x333b45),
        surface_overlay: rgb(0x414851),
        message_surface: rgb(0x375871),
        message_foreground: rgb(0xfffaff),
        sidebar_row_hover: rgb(0x283e50),
        sidebar_row_selected: rgb(0x324f66),
        sidebar_row_active: rgb(0x2f495f),
        border: rgb(0x405567),
        sidebar_border: rgb(0x6d757f),
        input: rgb(0x4f677b),
        text: rgb(0xfffaff),
        text_muted: rgb(0x8d8f97),
        sidebar_foreground: rgb(0xfffaff),
        sidebar_muted_fg: rgb(0x989ca5),
        secondary_label: rgb(0x8d8f97),
        icon_muted: rgb(0xa4a4ac),
        placeholder: rgb(0xa4a4ac),
        accent: rgb(0x70b9ee),
        accent_fg: rgb(0x241523),
        focus: rgb(0x70b9ee),
        message_action: rgb(0x5bd0d6),
        message_action_hover: rgb(0x6fd6db),
        message_action_fg: rgb(0x241523),
        accent_surface: rgb(0x324e66),
        accent_surface_fg: rgb(0xfffaff),
        secondary: rgb(0x293f52),
        muted: rgb(0x233544),
        error: rgb(0xfb414a),
        error_fg: rgb(0xff6467),
        error_surface: rgb(0x3c2630),
        warning: rgb(0xfe9a00),
        warning_fg: rgb(0xffb900),
        warning_surface: rgb(0x3c3424),
        code_bg: rgb(0x252e38),
        code_fg: rgb(0xfffaff),
        terminal_bg: rgb(0x17212b),
        terminal_fg: rgb(0xfffaff),
        terminal_cursor: rgb(0x70b9ee),
        terminal_selection: rgb(0x36566f),
        ..base
    }
}

fn ocean_light() -> UiPalette {
    let base = stock_light();
    UiPalette {
        canvas: rgb(0xf5f7f8),
        sidebar: rgb(0xe4ecf2),
        toolbar: rgb(0xf5f7f8),
        toolbar_border: rgb(0xcdd4dc),
        toolbar_control: rgb(0xedeff1),
        toolbar_control_hover: rgb(0xd8e4ee),
        surface: rgb(0xf5f7f8),
        surface_raised: rgb(0xedeff1),
        surface_overlay: rgb(0xe8e9eb),
        message_surface: rgb(0xd0dfeb),
        message_foreground: rgb(0x241523),
        sidebar_row_hover: rgb(0xcdddea),
        sidebar_row_selected: rgb(0xb7cfe2),
        sidebar_row_active: rgb(0xbed4e5),
        border: rgb(0xcdd4dc),
        sidebar_border: rgb(0xcdd2d9),
        input: rgb(0xc0c9d4),
        text: rgb(0x241523),
        text_muted: rgb(0x746c75),
        sidebar_foreground: rgb(0x241523),
        sidebar_muted_fg: rgb(0x6c6570),
        secondary_label: rgb(0x746c75),
        icon_muted: rgb(0x716972),
        placeholder: rgb(0x716972),
        accent: rgb(0x2672af),
        accent_fg: rgb(0xfffaff),
        focus: rgb(0x2672af),
        message_action: rgb(0x0a6f75),
        message_action_hover: rgb(0x096267),
        message_action_fg: rgb(0xfffaff),
        accent_surface: rgb(0xd8e4ee),
        accent_surface_fg: rgb(0x241523),
        secondary: rgb(0xe4ecf2),
        muted: rgb(0xe8eff4),
        error: rgb(0xfb2c36),
        error_fg: rgb(0xc10007),
        error_surface: rgb(0xf5e6e9),
        warning: rgb(0xfe9a00),
        warning_fg: rgb(0xb74b00),
        warning_surface: rgb(0xf6efe4),
        code_bg: rgb(0xf0f1f3),
        code_fg: rgb(0x241523),
        terminal_bg: rgb(0xf5f7f8),
        terminal_fg: rgb(0x241523),
        terminal_cursor: rgb(0x2672af),
        terminal_selection: rgb(0xd0dfeb),
        ..base
    }
}

fn ember_dark() -> UiPalette {
    let base = stock_dark();
    UiPalette {
        canvas: rgb(0x291e1a),
        sidebar: rgb(0x39281f),
        toolbar: rgb(0x291e1a),
        toolbar_border: rgb(0x664c3f),
        toolbar_control: rgb(0x513728),
        toolbar_control_hover: rgb(0x644330),
        surface: rgb(0x291e1a),
        surface_raised: rgb(0x433835),
        surface_overlay: rgb(0x4f4543),
        message_surface: rgb(0x704b34),
        message_foreground: rgb(0xfffaff),
        sidebar_row_hover: rgb(0x4f3528),
        sidebar_row_selected: rgb(0x654330),
        sidebar_row_active: rgb(0x5d3f2d),
        border: rgb(0x664c3f),
        sidebar_border: rgb(0x7e716e),
        input: rgb(0x7a5d4d),
        text: rgb(0xfffaff),
        text_muted: rgb(0x968e8f),
        sidebar_foreground: rgb(0xfffaff),
        sidebar_muted_fg: rgb(0xa49998),
        secondary_label: rgb(0x968e8f),
        icon_muted: rgb(0xaba3a5),
        placeholder: rgb(0xaba3a5),
        accent: rgb(0xf09a64),
        accent_fg: rgb(0x241523),
        focus: rgb(0xf09a64),
        message_action: rgb(0xf78a7a),
        message_action_hover: rgb(0xf8988a),
        message_action_fg: rgb(0x241523),
        accent_surface: rgb(0x644330),
        accent_surface_fg: rgb(0xfffaff),
        secondary: rgb(0x513728),
        muted: rgb(0x432e23),
        error: rgb(0xfb414a),
        error_fg: rgb(0xff6467),
        error_surface: rgb(0x4a2321),
        warning: rgb(0xfe9a00),
        warning_fg: rgb(0xffb900),
        warning_surface: rgb(0x4b3215),
        code_bg: rgb(0x362b27),
        code_fg: rgb(0xfffaff),
        terminal_bg: rgb(0x291e1a),
        terminal_fg: rgb(0xfffaff),
        terminal_cursor: rgb(0xf09a64),
        terminal_selection: rgb(0x6e4934),
        ..base
    }
}

fn ember_light() -> UiPalette {
    let base = stock_light();
    UiPalette {
        canvas: rgb(0xf9f7f5),
        sidebar: rgb(0xf3eae5),
        toolbar: rgb(0xf9f7f5),
        toolbar_border: rgb(0xddd2ce),
        toolbar_control: rgb(0xf1efee),
        toolbar_control_hover: rgb(0xeee0d9),
        surface: rgb(0xf9f7f5),
        surface_raised: rgb(0xf1efee),
        surface_overlay: rgb(0xece9e9),
        message_surface: rgb(0xebdad1),
        message_foreground: rgb(0x241523),
        sidebar_row_hover: rgb(0xead8cf),
        sidebar_row_selected: rgb(0xe2c6b8),
        sidebar_row_active: rgb(0xe5ccc0),
        border: rgb(0xddd2ce),
        sidebar_border: rgb(0xdad0ce),
        input: rgb(0xd4c6c1),
        text: rgb(0x241523),
        text_muted: rgb(0x766c74),
        sidebar_foreground: rgb(0x241523),
        sidebar_muted_fg: rgb(0x71646b),
        secondary_label: rgb(0x766c74),
        icon_muted: rgb(0x736971),
        placeholder: rgb(0x736971),
        accent: rgb(0xae552a),
        accent_fg: rgb(0xfffaff),
        focus: rgb(0xae552a),
        message_action: rgb(0xb23535),
        message_action_hover: rgb(0x9d2f2f),
        message_action_fg: rgb(0xfffaff),
        accent_surface: rgb(0xeee0d9),
        accent_surface_fg: rgb(0x241523),
        secondary: rgb(0xf3eae5),
        muted: rgb(0xf4ede9),
        error: rgb(0xfb2c36),
        error_fg: rgb(0xc10007),
        error_surface: rgb(0xf9e7e6),
        warning: rgb(0xfe9a00),
        warning_fg: rgb(0xb84b00),
        warning_surface: rgb(0xf9efe2),
        code_bg: rgb(0xf3f1f0),
        code_fg: rgb(0x241523),
        terminal_bg: rgb(0xf9f7f5),
        terminal_fg: rgb(0x241523),
        terminal_cursor: rgb(0xae552a),
        terminal_selection: rgb(0xebdad1),
        ..base
    }
}

fn iris_dark() -> UiPalette {
    let base = stock_dark();
    UiPalette {
        canvas: rgb(0x1d1929),
        sidebar: rgb(0x272139),
        toolbar: rgb(0x1d1929),
        toolbar_border: rgb(0x4d4366),
        toolbar_control: rgb(0x362d51),
        toolbar_control_hover: rgb(0x433765),
        surface: rgb(0x1d1929),
        surface_raised: rgb(0x383443),
        surface_overlay: rgb(0x454250),
        message_surface: rgb(0x4b3d72),
        message_foreground: rgb(0xfffaff),
        sidebar_row_hover: rgb(0x352c4f),
        sidebar_row_selected: rgb(0x433766),
        sidebar_row_active: rgb(0x3f345e),
        border: rgb(0x4d4366),
        sidebar_border: rgb(0x736d7e),
        input: rgb(0x5d527b),
        text: rgb(0xfffaff),
        text_muted: rgb(0x8e8a95),
        sidebar_foreground: rgb(0xfffaff),
        sidebar_muted_fg: rgb(0x9792a0),
        secondary_label: rgb(0x8e8a95),
        icon_muted: rgb(0xa29ea8),
        placeholder: rgb(0xa29ea8),
        accent: rgb(0x9d7df2),
        accent_fg: rgb(0x241523),
        focus: rgb(0x9d7df2),
        message_action: rgb(0xf099d8),
        message_action_hover: rgb(0xf2a5dd),
        message_action_fg: rgb(0x241523),
        accent_surface: rgb(0x433765),
        accent_surface_fg: rgb(0xfffaff),
        secondary: rgb(0x362d51),
        muted: rgb(0x2d2643),
        error: rgb(0xfb414a),
        error_fg: rgb(0xff6467),
        error_surface: rgb(0x40202e),
        warning: rgb(0xfe9a00),
        warning_fg: rgb(0xffb900),
        warning_surface: rgb(0x412e23),
        code_bg: rgb(0x2a2736),
        code_fg: rgb(0xfffaff),
        terminal_bg: rgb(0x1d1929),
        terminal_fg: rgb(0xfffaff),
        terminal_cursor: rgb(0x9d7df2),
        terminal_selection: rgb(0x4a3c70),
        ..base
    }
}

fn iris_light() -> UiPalette {
    let base = stock_light();
    UiPalette {
        canvas: rgb(0xf8f7f9),
        sidebar: rgb(0xedeaf4),
        toolbar: rgb(0xf8f7f9),
        toolbar_border: rgb(0xd6d1de),
        toolbar_control: rgb(0xf0eff2),
        toolbar_control_hover: rgb(0xe5e0f0),
        surface: rgb(0xf8f7f9),
        surface_raised: rgb(0xf0eff2),
        surface_overlay: rgb(0xebe9ed),
        message_surface: rgb(0xe0d9ee),
        message_foreground: rgb(0x241523),
        sidebar_row_hover: rgb(0xded8ed),
        sidebar_row_selected: rgb(0xcfc6e6),
        sidebar_row_active: rgb(0xd4cce8),
        border: rgb(0xd6d1de),
        sidebar_border: rgb(0xd5d0db),
        input: rgb(0xccc5d6),
        text: rgb(0x241523),
        text_muted: rgb(0x766c76),
        sidebar_foreground: rgb(0x241523),
        sidebar_muted_fg: rgb(0x6f6471),
        secondary_label: rgb(0x766c76),
        icon_muted: rgb(0x736973),
        placeholder: rgb(0x736973),
        accent: rgb(0x7253b9),
        accent_fg: rgb(0xfffaff),
        focus: rgb(0x7253b9),
        message_action: rgb(0xa82c87),
        message_action_hover: rgb(0x942777),
        message_action_fg: rgb(0xfffaff),
        accent_surface: rgb(0xe5e0f0),
        accent_surface_fg: rgb(0x241523),
        secondary: rgb(0xedeaf4),
        muted: rgb(0xf0edf6),
        error: rgb(0xfb2c36),
        error_fg: rgb(0xc10007),
        error_surface: rgb(0xf8e6ea),
        warning: rgb(0xfe9a00),
        warning_fg: rgb(0xb84b00),
        warning_surface: rgb(0xf8efe5),
        code_bg: rgb(0xf2f1f4),
        code_fg: rgb(0x241523),
        terminal_bg: rgb(0xf8f7f9),
        terminal_fg: rgb(0x241523),
        terminal_cursor: rgb(0x7253b9),
        terminal_selection: rgb(0xe0d9ee),
        ..base
    }
}

/// Build a `rune::Theme` JSON-backed theme document for the given preset and mode.
pub fn build_rune_theme(preset: ThemePreset, mode: ThemeMode) -> Theme {
    let p_dark = palette(preset, ThemeMode::Dark);
    let p_light = palette(preset, ThemeMode::Light);
    let doc = serde_json::json!({
        "name": preset.label(),
        "blend": { "mode": "srgb", "over": "canvas" },
        "dark": {
            "canvas": p_dark.canvas.hex(),
            "sidebar": p_dark.sidebar.hex(),
            "surface": p_dark.surface.hex(),
            "border": p_dark.border.hex(),
            "input": p_dark.input.hex(),
            "text": p_dark.text.hex(),
            "text_muted": p_dark.text_muted.hex(),
            "accent": p_dark.accent.hex(),
            "focus": p_dark.focus.hex(),
            "error": p_dark.error.hex(),
            "warning": p_dark.warning.hex(),
            "success": p_dark.success.hex(),
            "info": p_dark.info.hex(),
        },
        "light": {
            "canvas": p_light.canvas.hex(),
            "sidebar": p_light.sidebar.hex(),
            "surface": p_light.surface.hex(),
            "border": p_light.border.hex(),
            "input": p_light.input.hex(),
            "text": p_light.text.hex(),
            "text_muted": p_light.text_muted.hex(),
            "accent": p_light.accent.hex(),
            "focus": p_light.focus.hex(),
            "error": p_light.error.hex(),
            "warning": p_light.warning.hex(),
            "success": p_light.success.hex(),
            "info": p_light.info.hex(),
        },
        "numbers": {
            "radius": radii::LG,
            "titlebar": super::typography::layout::TITLEBAR_HEIGHT,
            "sidebar": super::typography::layout::SIDEBAR_DEFAULT_W,
        }
    });
    Theme::from_value(&doc, mode == ThemeMode::Dark).expect("valid built-in r4code theme JSON")
}

/// Build a `rune_kit::Kit` configured with exact T3 Code semantic tokens, radii, and typography.
pub fn build_kit(pal: &UiPalette, mode: ThemeMode, ty_cfg: TypographyConfig) -> Kit {
    let mut k = Kit::from_palette_focus(
        PaletteSeed {
            bg: pal.canvas,
            fg: pal.text,
            accent: pal.accent,
        },
        PaletteFocus::Custom(pal.focus),
    );

    k.c.page = pal.sidebar;
    k.c.bg_base = pal.canvas;
    k.c.bg_deep = pal.sidebar;
    k.c.layer_01 = pal.surface;
    k.c.layer_02 = pal.surface_raised;
    k.c.layer_03 = pal.surface_overlay;
    k.c.bg_accent = pal.accent;
    k.c.bg_contrast = pal.accent;
    k.c.bg_button_neutral = pal.toolbar_control;
    k.c.text_base = pal.text;
    k.c.text_strong = pal.text;
    k.c.text_muted = pal.text_muted;
    k.c.text_weak = pal.text_muted;
    k.c.text_faint = pal.placeholder;
    k.c.text_accent = pal.accent;
    k.c.text_contrast = pal.accent_fg;
    k.c.icon_base = pal.text;
    k.c.icon_muted = pal.icon_muted;
    k.c.icon_faint = pal.placeholder;
    k.c.icon_accent = pal.accent;
    k.c.icon_contrast = pal.accent_fg;
    k.c.border_base = pal.border;
    k.c.border_muted = pal.sidebar_border;
    k.c.border_strong = pal.input;
    k.c.border_focus = pal.focus;
    k.c.border_weak = pal.border;
    k.c.hover = pal.sidebar_row_hover;
    k.c.pressed = pal.sidebar_row_active;
    let contrast_overlay = if pal.accent_fg.luminance() <= 0.5 {
        Color::WHITE
    } else {
        Color::BLACK
    };
    k.c.contrast_hover = contrast_overlay.alpha(0.10);
    k.c.contrast_pressed = contrast_overlay.alpha(0.20);
    k.c.scrim = pal.dialog_scrim;
    k.c.surface_base = pal.surface;
    k.c.surface_raised = pal.surface_raised;
    k.c.surface_raised_base = pal.surface_raised;
    k.c.surface_float = pal.surface_overlay;

    k.c.danger = StateColors {
        bg: pal.error_surface,
        fg: pal.error_fg,
        border: pal.error,
        icon: pal.error,
    };
    k.c.warning = StateColors {
        bg: pal.warning_surface,
        fg: pal.warning_fg,
        border: pal.warning,
        icon: pal.warning,
    };
    k.c.success = StateColors {
        bg: if mode == ThemeMode::Dark {
            rgba(16, 185, 129, 0.14)
        } else {
            rgba(16, 185, 129, 0.12)
        },
        fg: pal.success_fg,
        border: pal.success,
        icon: pal.success,
    };
    k.c.info = StateColors {
        bg: pal.update_surface,
        fg: pal.info_fg,
        border: pal.info,
        icon: pal.info,
    };

    k.radius.xs = radii::SM;
    k.radius.sm = radii::SM;
    k.radius.md = radii::MD;
    k.radius.lg = radii::LG;
    k.radius.xl = radii::XL;

    k.ty = build_kit_type(ty_cfg);

    // Reduce kit animations to basic, non-bouncy micro-interactions.
    k.motion.control = Spring::new(0.10, 0.0);
    k.motion.overlay = Spring::NONE;
    k.motion.disclosure = Spring::NONE;
    k.motion = k
        .motion
        .hover_motion(Anim::INSTANT, Curve::tween(0.08, Easing::EASE_OUT))
        .press_motion(Anim::INSTANT, Curve::tween(0.08, Easing::EASE_OUT));
    k
}
