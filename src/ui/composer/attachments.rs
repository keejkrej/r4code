//! Attachment chip strip inside the composer (`docs/parity-spec.md` §3.4).

use rune::{Cursor, El, icon, row, text};

use crate::ui::state::{ComposerAttachmentKind, ComposerAttachmentVm, UiAction, UiState};
use crate::ui::theme::{ResolvedTheme, icons, radii};

/// Render horizontal wrapped image/file/folder/terminal-selection attachment chips.
pub fn attachments_strip_view(
    attachments: &[ComposerAttachmentVm],
    theme: &ResolvedTheme,
) -> Option<El> {
    if attachments.is_empty() {
        return None;
    }

    let p = &theme.palette;
    let ty = &theme.ty;
    let mut strip = row()
        .key("composer-attachments")
        .w_full()
        .px(12.0)
        .pt(8.0)
        .gap(6.0)
        .flex_wrap()
        .items_center();

    for att in attachments {
        let id_rm = att.id.clone();
        let ic = match att.kind {
            ComposerAttachmentKind::Image => &icons::EYE,
            ComposerAttachmentKind::File => &icons::FILE_TEXT,
            ComposerAttachmentKind::Folder => &icons::FOLDER,
            ComposerAttachmentKind::TerminalSelection => &icons::TERMINAL,
        };
        let chip_h = if att.kind == ComposerAttachmentKind::Image {
            34.0
        } else {
            24.0
        };

        strip = strip.child(
            row()
                .key(format!("att-{}", att.id))
                .h(chip_h)
                .px(8.0)
                .gap(6.0)
                .items_center()
                .radius(radii::MD)
                .fill(p.surface_raised)
                .border(1.0, p.border)
                .border_layout()
                .child(icon(ic, 12.0).color(p.icon_muted))
                .child(text(&att.label).font(ty.t2xs_medium).color(p.text))
                .child(
                    row()
                        .key(format!("att-rm-{}", att.id))
                        .size(16.0, 16.0)
                        .center()
                        .radius(radii::SM)
                        .hover(p.sidebar_row_hover)
                        .cursor(Cursor::Pointer)
                        .label("Remove attachment")
                        .on_press(move |s: &mut UiState| {
                            s.dispatch(UiAction::RemoveAttachment(id_rm.clone()));
                        })
                        .child(icon(&icons::X, 11.0).color(p.icon_muted)),
                ),
        );
    }

    Some(strip)
}
