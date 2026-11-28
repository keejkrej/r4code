//! Layout geometry constants, spacing, radii, shadows, and typography scale
//! matching `docs/parity-spec.md` §2.

use rune::{Family, Shadow, TextStyle};
use rune_kit::Type;
use serde::{Deserialize, Serialize};

use super::palette::{ThemeMode, rgba};

/// Exact panel dimensions and breakpoints (`docs/parity-spec.md` §2.1).
pub mod layout {
    pub const WINDOW_DEFAULT_W: f32 = 1440.0;
    pub const WINDOW_DEFAULT_H: f32 = 900.0;
    pub const WINDOW_MIN_W: f32 = 840.0;
    pub const WINDOW_MIN_H: f32 = 600.0;

    pub const TITLEBAR_HEIGHT: f32 = 52.0;
    pub const TITLEBAR_MIN_HEIGHT: f32 = 40.0;

    pub const SIDEBAR_DEFAULT_W: f32 = 256.0;
    pub const SIDEBAR_MIN_W: f32 = 208.0;
    pub const MAIN_MIN_W: f32 = 640.0;
    pub const MAIN_WITH_RIGHT_PANEL_MIN_W: f32 = 360.0;

    pub const CHAT_COMFORTABLE_MAX_W: f32 = 736.0;
    pub const CHAT_WIDE_MAX_W: f32 = 1152.0;
    pub const CHAT_PAD_X: f32 = 48.0;
    pub const CHAT_PAD_X_NARROW: f32 = 12.0;
    pub const CHAT_NARROW_BREAKPOINT: f32 = 640.0;

    pub const THREAD_DETAILS_W: f32 = 280.0;
    pub const THREAD_DETAILS_CARD_H: f32 = 231.0;
    pub const THREAD_DETAILS_CARD_RADIUS: f32 = 14.0;
    pub const THREAD_DETAILS_POPOVER_BREAKPOINT: f32 = 980.0;

    pub const RIGHT_PANEL_DEFAULT_W: f32 = 540.0;
    pub const RIGHT_PANEL_MIN_W: f32 = 360.0;
    pub const RIGHT_PANEL_MAX_VW_FRAC: f32 = 0.70;
    pub const RIGHT_PANEL_TABS_H: f32 = 36.0;
    pub const DIFF_FILE_TREE_W: f32 = 220.0;

    pub const TERMINAL_DEFAULT_H: f32 = 260.0;
    pub const TERMINAL_MIN_H: f32 = 180.0;
    pub const TERMINAL_MAX_VH_FRAC: f32 = 0.75;
    pub const TERMINAL_HEADER_H: f32 = 32.0;

    pub const SETTINGS_MODAL_MAX_W: f32 = 1280.0;
    pub const SETTINGS_MODAL_H: f32 = 820.0;
    pub const USAGE_MODAL_MAX_W: f32 = 1280.0;
    pub const USAGE_MODAL_H: f32 = 820.0;
    pub const SETTINGS_NAV_W: f32 = 240.0;
    pub const SETTINGS_NAV_RAIL_W: f32 = 56.0;

    pub const COMMAND_PALETTE_W: f32 = 576.0;
    pub const COMMAND_PALETTE_H: f32 = 420.0;
    pub const COMMAND_PALETTE_MIN_W: f32 = 360.0;
    pub const COMMAND_PALETTE_MAX_W: f32 = 640.0;
    pub const COMMAND_PALETTE_LIST_MAX_H: f32 = 340.0;
    pub const COMMAND_PALETTE_TALL_LIST_MAX_H: f32 = 480.0;

    pub const MODEL_PICKER_W: f32 = 556.0;
    pub const MODEL_PICKER_H: f32 = 345.0;
    pub const MODEL_PICKER_RAIL_W: f32 = 44.0;
    pub const SEND_CTA_SIZE: f32 = 32.0;

    pub const SCROLLBAR_W: f32 = 6.0;
    pub const SCROLLBAR_RADIUS: f32 = 3.0;

    pub const TOPBAR_ICON_BTN: f32 = 28.0;
    pub const SIDEBAR_SEARCH_H: f32 = 32.0;
    pub const SIDEBAR_PAD: f32 = 8.0;
    pub const SIDEBAR_ROW_PAD_X: f32 = 10.0;
    pub const COMPOSER_MAX_H: f32 = 220.0;
    pub const COMPOSER_CHIP_SM_H: f32 = 28.0;
    pub const COMPOSER_CHIP_XS_H: f32 = 24.0;
}

/// Border radii scale (`--radius: 8px`, `docs/parity-spec.md` §2.2).
pub mod radii {
    pub const SM: f32 = 4.0;
    pub const MD: f32 = 6.0;
    pub const LG: f32 = 8.0;
    pub const XL: f32 = 12.0;
    pub const XXL: f32 = 16.0;
    pub const FULL: f32 = 9999.0;
}

/// Configurable base font sizes matching `settings.ts` (`docs/parity-spec.md` §2.3).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct TypographyConfig {
    /// Interface base size (`12..=20`, default `16.0`).
    pub interface_px: f32,
    /// Composer prompt input size (`12..=20`, default `14.0`).
    pub prompt_px: f32,
    /// Code & diff font size (`10..=18`, default `13.0`).
    pub code_px: f32,
    /// Terminal font size (`8..=20`, default `12.0`).
    pub terminal_px: f32,
}

impl Default for TypographyConfig {
    fn default() -> Self {
        Self {
            interface_px: 16.0,
            prompt_px: 14.0,
            code_px: 13.0,
            terminal_px: 12.0,
        }
    }
}

impl TypographyConfig {
    pub fn clamped(self) -> Self {
        Self {
            interface_px: self.interface_px.clamp(12.0, 20.0),
            prompt_px: self.prompt_px.clamp(12.0, 20.0),
            code_px: self.code_px.clamp(10.0, 18.0),
            terminal_px: self.terminal_px.clamp(8.0, 20.0),
        }
    }

    /// Relative scale factor vs the `16 px` baseline interface size.
    pub fn scale(self) -> f32 {
        self.clamped().interface_px / 16.0
    }
}

const TNUM: &str = "'tnum' 1";

/// Full T3 Code typography ramp (`docs/parity-spec.md` §2.3).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TypeScale {
    pub t5xs: TextStyle,
    pub t4xs: TextStyle,
    pub t3xs: TextStyle,
    pub t2xs: TextStyle,
    pub t2xs_medium: TextStyle,
    pub xs: TextStyle,
    pub xs_medium: TextStyle,
    pub sm: TextStyle,
    pub sm_medium: TextStyle,
    pub sm_semibold: TextStyle,
    pub base: TextStyle,
    pub base_medium: TextStyle,
    pub h1: TextStyle,
    pub h2: TextStyle,
    pub h3: TextStyle,
    pub h4: TextStyle,
    pub prompt: TextStyle,
    pub code: TextStyle,
    pub code_medium: TextStyle,
    pub terminal: TextStyle,
    pub tnum_2xs: TextStyle,
    pub tnum_xs: TextStyle,
    pub tnum_sm: TextStyle,
    pub tnum_kpi: TextStyle,
}

impl TypeScale {
    pub fn from_config(cfg: TypographyConfig) -> Self {
        let cfg = cfg.clamped();
        let s = cfg.scale();
        let px = |v: f32| (v * s * 2.0).round() * 0.5;
        let mono_family = Family::SystemMono;

        let t2xs = TextStyle::new(px(11.0), 400.0).lh(px(16.0));
        let xs = TextStyle::new(px(12.0), 400.0).lh(px(16.0));
        let sm = TextStyle::new(px(14.0), 400.0).lh(px(20.0));
        let base = TextStyle::new(px(15.0), 400.0).lh(px(24.0));

        Self {
            t5xs: TextStyle::new(px(7.0), 500.0).lh(px(7.0)),
            t4xs: TextStyle::new(px(8.0), 500.0).lh(px(8.0)),
            t3xs: TextStyle::new(px(10.0), 500.0).lh(px(14.0)),
            t2xs,
            t2xs_medium: TextStyle::new(px(11.0), 500.0).lh(px(16.0)),
            xs,
            xs_medium: TextStyle::new(px(12.0), 500.0).lh(px(16.0)),
            sm,
            sm_medium: TextStyle::new(px(14.0), 500.0).lh(px(20.0)),
            sm_semibold: TextStyle::new(px(14.0), 600.0).lh(px(20.0)),
            base,
            base_medium: TextStyle::new(px(15.0), 500.0).lh(px(24.0)),
            h1: TextStyle::new(px(20.0), 600.0).lh(px(26.0)),
            h2: TextStyle::new(px(18.0), 600.0).lh(px(23.5)),
            h3: TextStyle::new(px(16.0), 600.0).lh(px(21.0)),
            h4: TextStyle::new(px(14.0), 600.0).lh(px(18.0)),
            prompt: TextStyle::new(cfg.prompt_px, 400.0).lh((cfg.prompt_px * 1.45).round()),
            code: TextStyle::new(cfg.code_px, 400.0)
                .family(mono_family)
                .lh((cfg.code_px * 1.45).round()),
            code_medium: TextStyle::new(cfg.code_px, 500.0)
                .family(mono_family)
                .lh((cfg.code_px * 1.45).round()),
            terminal: TextStyle::new(cfg.terminal_px, 400.0)
                .family(mono_family)
                .lh((cfg.terminal_px * 1.35).round())
                .features(TNUM),
            tnum_2xs: t2xs.features(TNUM),
            tnum_xs: xs.features(TNUM),
            tnum_sm: sm.features(TNUM),
            tnum_kpi: TextStyle::new(px(22.0), 600.0)
                .lh(px(28.0))
                .features(TNUM),
        }
    }
}

/// Maps `TypographyConfig` onto `rune_kit::Type`.
pub fn build_kit_type(cfg: TypographyConfig) -> Type {
    let ts = TypeScale::from_config(cfg);
    Type {
        ui: ts.sm,
        ui_medium: ts.sm_medium,
        ui_compact: TextStyle::new(ts.sm.size, 400.0).lh(16.0),
        small: ts.t2xs,
        small_medium: ts.t2xs_medium,
        body: ts.base,
        body_medium: ts.base_medium,
        text_small: ts.xs,
        text_small_medium: ts.xs_medium,
        text_xsmall: ts.xs,
        text_xsmall_medium: ts.xs_medium,
        mono: ts.code,
    }
}

/// Elevation shadows for the composer card (`docs/parity-spec.md` §2.2).
pub fn composer_shadows(mode: ThemeMode) -> Vec<Shadow> {
    match mode {
        ThemeMode::Light => vec![Shadow {
            x: 0.0,
            y: 1.0,
            blur: 2.0,
            spread: 0.0,
            color: rgba(0, 0, 0, 0.05),
            inset: false,
        }],
        ThemeMode::Dark => vec![Shadow {
            x: 0.0,
            y: 14.0,
            blur: 32.0,
            spread: -18.0,
            color: rgba(0, 0, 0, 0.75),
            inset: false,
        }],
    }
}

/// Elevation shadows for modal dialogs & command palette (`docs/parity-spec.md` §2.2).
pub fn dialog_shadows(mode: ThemeMode) -> Vec<Shadow> {
    match mode {
        ThemeMode::Light => vec![Shadow {
            x: 0.0,
            y: 24.0,
            blur: 64.0,
            spread: -24.0,
            color: rgba(0, 0, 0, 0.65),
            inset: false,
        }],
        ThemeMode::Dark => vec![
            Shadow {
                x: 0.0,
                y: 1.0,
                blur: 0.0,
                spread: 0.0,
                color: rgba(255, 255, 255, 0.04),
                inset: true,
            },
            Shadow {
                x: 0.0,
                y: 24.0,
                blur: 72.0,
                spread: -20.0,
                color: rgba(0, 0, 0, 0.90),
                inset: false,
            },
        ],
    }
}
