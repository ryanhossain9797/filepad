use std::sync::Arc;

use egui::{Context, Id, Ui, ViewportId};

fn marker() -> Id {
    Id::unique("filepad-root-pass")
}

pub(super) fn watch(ctx: &Context) {
    ctx.on_begin_pass(
        "filepad-root-pass",
        Arc::new(|ui: &mut Ui| {
            if ui.ctx().viewport_id() == ViewportId::ROOT {
                ui.ctx().data_mut(|data| data.insert_temp(marker(), true));
            }
        }),
    );
}

pub(super) fn take(ctx: &Context) -> bool {
    ctx.data_mut(|data| data.remove_temp::<bool>(marker()))
        .is_some()
}

#[cfg(test)]
mod tests;
