mod app;
mod dev;
mod embedded;
mod files;
mod input;
mod platform;
mod settings;
mod ui;
mod update;

#[cfg(test)]
mod tests;

fn main() -> eframe::Result {
    if std::env::args_os()
        .nth(1)
        .is_some_and(|arg| arg == "--self-check")
    {
        println!("{}", app::VERSION);
        return Ok(());
    }
    let fit_to_output = platform::prepare();

    let viewport = egui::ViewportBuilder::default()
        .with_title(app::VERSION)
        .with_app_id("filepad")
        .with_maximized(true)
        .with_inner_size([1280.0, 800.0])
        .with_min_inner_size([640.0, 400.0]);

    eframe::run_native(
        "Filepad",
        eframe::NativeOptions {
            viewport,
            ..Default::default()
        },
        Box::new(move |cc| Ok(Box::new(app::Filepad::new(cc, fit_to_output)))),
    )
}
