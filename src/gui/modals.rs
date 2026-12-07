use crate::gui::theme::primary_button;
use egui::{Id, Modal, RichText, ScrollArea, Ui};
use std::time::Instant;

#[derive(Clone, Debug)]
pub struct ReviewModal {
    pub content: Result<String, String>,
}

#[derive(Clone, Debug)]
pub struct PendingPreview {
    pub token: String,
    pub remaining: Option<u64>,
    pub state: String,
    pub last_error: Option<String>,
    pub last_polled: Instant,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModalAction {
    None,
    CloseReview,
    StartTest,
    KeepChanges,
    RevertNow,
    RefreshStatus,
    DismissNonPending,
    SaveAndClose,
    DiscardAndClose,
    CancelClosePrompt,
    ForceClosePending,
    ConfirmDisable,
    CancelDisable,
}

pub fn show_review_modal(ui: &Ui, review: &ReviewModal, demo: bool, busy: bool) -> ModalAction {
    let mut action = ModalAction::None;
    let modal = Modal::new(Id::unique("review_apply_modal")).show(ui.ctx(), |ui| {
        ui.set_max_width(680.0);
        ui.heading("Review changes");
        ui.add_space(4.0);

        if demo {
            ui.label(
                RichText::new("Demo preview. System changes are disabled.")
                    .color(ui.visuals().warn_fg_color),
            );
            ui.add_space(4.0);
        }

        let max_h = (ui.ctx().content_rect().height() * 0.52).clamp(180.0, 440.0);
        ScrollArea::vertical()
            .id_salt("review_diff_scroll")
            .max_height(max_h)
            .show(ui, |ui| match &review.content {
                Ok(text) => {
                    let (summary, details) = text
                        .split_once("Generated file replacements (- previous / + proposed):")
                        .unwrap_or((text, ""));
                    ui.add(egui::Label::new(summary.trim()).wrap().selectable(true));
                    if !details.trim().is_empty() {
                        ui.add_space(12.0);
                        egui::CollapsingHeader::new("Configuration details").show(ui, |ui| {
                            ui.add(
                                egui::Label::new(RichText::new(details.trim()).monospace())
                                    .wrap()
                                    .selectable(true),
                            );
                        });
                    }
                }
                Err(err) => {
                    ui.label(
                        RichText::new("Cannot apply until these blockers are resolved:")
                            .strong()
                            .color(ui.visuals().error_fg_color),
                    );
                    ui.add_space(6.0);
                    ui.add(
                        egui::Label::new(
                            RichText::new(err)
                                .monospace()
                                .color(ui.visuals().error_fg_color),
                        )
                        .wrap()
                        .selectable(true),
                    );
                }
            });

        ui.add_space(10.0);
        ui.separator();
        ui.add_space(6.0);

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let can_apply = !demo && !busy && review.content.is_ok();
            let start_btn = ui.add_enabled(can_apply, primary_button(ui, "Start 45s test"));
            if demo {
                start_btn.on_disabled_hover_text(
                    "Disabled in demo mode: no system changes are allowed.",
                );
            } else if review.content.is_err() {
                start_btn
                    .on_disabled_hover_text("Resolve review blockers before starting the test.");
            } else if busy {
                start_btn.on_disabled_hover_text("Operation in progress.");
            } else if start_btn.clicked() {
                action = ModalAction::StartTest;
            }

            if ui.add_enabled(!busy, egui::Button::new("Close")).clicked() {
                action = ModalAction::CloseReview;
            }

            if busy {
                ui.spinner();
            }
        });
    });

    if !busy && action == ModalAction::None && modal.should_close() {
        action = ModalAction::CloseReview;
    }
    action
}

pub fn show_pending_modal(ui: &Ui, pending: &PendingPreview, busy: bool) -> ModalAction {
    let mut action = ModalAction::None;
    Modal::new(Id::unique("pending_confirm_modal")).show(ui.ctx(), |ui| {
        ui.set_max_width(540.0);
        ui.heading("Test active — confirm your keyboard works");
        ui.add_space(6.0);

        match pending.state.as_str() {
            "pending" => {
                let remaining_line = match pending.remaining {
                    Some(secs) => format!("About {}s remaining (estimate since last helper receipt).", secs.saturating_sub(pending.last_polled.elapsed().as_secs())),
                    None => format!("Test accepted. Up to {}s since the reply (estimate); the helper owns the actual deadline.", 45_u64.saturating_sub(pending.last_polled.elapsed().as_secs())),
                };
                ui.label(RichText::new(remaining_line).strong());
            }
            "expired" => {
                ui.label(
                    RichText::new("Helper reports the test window expired; independent recovery restores previous mappings.")
                        .strong()
                        .color(ui.visuals().warn_fg_color),
                );
            }
            other => {
                ui.label(
                    RichText::new(format!(
                        "Helper transaction status is {other} (actual live state could not be confirmed)."
                    ))
                    .strong()
                    .color(ui.visuals().warn_fg_color),
                );
            }
        }

        ui.add_space(4.0);
        ui.label("Test your updated keys in another window. The independent rollback helper owns the deadline — closing this editor will not cancel rollback.");
        ui.label(
            RichText::new(format!("Transaction token: {}", pending.token))
                .small()
                .monospace()
                .weak(),
        );

        if let Some(err) = &pending.last_error {
            ui.add_space(6.0);
            ui.group(|ui| {
                ui.label(
                    RichText::new(format!("Last helper error (token preserved for retry): {err}"))
                        .color(ui.visuals().error_fg_color),
                );
            });
        }

        ui.add_space(10.0);
        ui.separator();
        ui.add_space(6.0);

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let keep = ui.add_enabled(!busy, primary_button(ui, "Keep changes"));
            if keep.clicked() {
                action = ModalAction::KeepChanges;
            }
            let revert = ui.add_enabled(!busy, egui::Button::new("Revert now"));
            if revert.clicked() {
                action = ModalAction::RevertNow;
            }
            let refresh = ui.add_enabled(!busy, egui::Button::new("Refresh status"));
            if refresh.clicked() {
                action = ModalAction::RefreshStatus;
            }
            if pending.state != "pending" {
                let dismiss = ui.add_enabled(!busy, egui::Button::new("Return to editor"));
                if dismiss.clicked() {
                    action = ModalAction::DismissNonPending;
                }
            }
            if busy {
                ui.spinner();
            }
        });
    });
    action
}

pub fn show_unsaved_close_modal(
    ui: &Ui,
    dirty: bool,
    has_pending: bool,
    busy: bool,
) -> ModalAction {
    let mut action = ModalAction::None;
    let modal = Modal::new(Id::unique("unsaved_close_modal")).show(ui.ctx(), |ui| {
        ui.set_max_width(460.0);
        if busy {
            ui.heading("Operation in progress");
            ui.label("Wait for this operation to finish before closing. Any unconfirmed keyboard test retains independent rollback.");
        } else if dirty {
            ui.heading("Unsaved draft changes");
            ui.add_space(6.0);
            ui.label("Save your draft before closing, or discard unsaved edits.");
        } else if has_pending {
            ui.heading("45-second test still pending");
            ui.add_space(6.0);
            ui.label("Closing now leaves the independent rollback helper armed to revert unconfirmed changes.");
        } else {
            ui.heading("Ready to close");
            ui.label("The operation has finished. Your draft is saved.");
        }

        ui.add_space(10.0);
        ui.separator();
        ui.add_space(6.0);

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if dirty {
                if ui
                    .add_enabled(!busy, primary_button(ui, "Save & close"))
                    .clicked()
                {
                    action = ModalAction::SaveAndClose;
                }
                if ui
                    .add_enabled(!busy, egui::Button::new("Discard & close"))
                    .clicked()
                {
                    action = ModalAction::DiscardAndClose;
                }
            } else if ui
                    .add_enabled(!busy, primary_button(ui, if has_pending { "Close anyway" } else { "Close window" }))
                    .clicked()
            {
                action = ModalAction::ForceClosePending;
            }

            if ui.add_enabled(!busy, egui::Button::new("Cancel")).clicked() {
                action = ModalAction::CancelClosePrompt;
            }
            if busy {
                ui.spinner();
            }
        });
    });

    if !busy && action == ModalAction::None && modal.should_close() {
        action = ModalAction::CancelClosePrompt;
    }
    action
}

pub fn show_disable_confirm_modal(ui: &Ui, busy: bool) -> ModalAction {
    let mut action = ModalAction::None;
    let modal = Modal::new(Id::unique("confirm_disable_modal")).show(ui.ctx(), |ui| {
        ui.set_max_width(460.0);
        ui.heading("Disable active mappings");
        ui.add_space(6.0);
        ui.label("This removes all keyd configurations managed by omarchy-keylayers and restores original keyboard behavior. Your saved draft files stay intact.");
        ui.add_space(10.0);
        ui.separator();
        ui.add_space(6.0);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .add_enabled(!busy, primary_button(ui, "Disable mappings"))
                .clicked()
            {
                action = ModalAction::ConfirmDisable;
            }
            if ui.add_enabled(!busy, egui::Button::new("Cancel")).clicked() {
                action = ModalAction::CancelDisable;
            }
            if busy {
                ui.spinner();
            }
        });
    });

    if !busy && action == ModalAction::None && modal.should_close() {
        action = ModalAction::CancelDisable;
    }
    action
}
