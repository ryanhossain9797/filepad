use raw_window_handle::HasDisplayHandle;

pub struct Clipboard(egui_winit::clipboard::Clipboard);

impl Clipboard {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let display = cc.display_handle().ok().map(|handle| handle.as_raw());
        // SAFETY: the display belongs to Filepad's only window, which lives as long as the app and this clipboard. ~keep
        Self(unsafe { egui_winit::clipboard::Clipboard::new(display) })
    }

    pub fn text(&mut self) -> Option<String> {
        self.0.get().filter(|text| !text.is_empty())
    }

    pub fn set_text(&mut self, text: String) {
        self.0.set_text(text);
    }
}
