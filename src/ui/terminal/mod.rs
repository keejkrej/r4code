//! Integrated bottom terminal drawer and VT100 cell-grid viewport.

pub mod drawer;
pub mod viewport;

use rune::{Cx, El};

use crate::ui::state::UiState;
use crate::ui::theme::ResolvedTheme;

/// Public entrypoint for the bottom resizable Terminal Drawer (`Mod+J`).
pub fn terminal_drawer_view(state: &UiState, theme: &ResolvedTheme, cx: &mut Cx<UiState>) -> El {
    drawer::terminal_drawer_view(state, theme, cx)
}
