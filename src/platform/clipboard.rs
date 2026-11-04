use raw_window_handle::HasDisplayHandle;

pub struct Clipboard {
    system: Option<egui_winit::clipboard::Clipboard>,
    local: String,
}

impl Clipboard {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let display = cc.display_handle().ok().map(|handle| handle.as_raw());
        Self {
            // SAFETY: the display belongs to Filepad's only window, which lives as long as the app and this clipboard. ~keep
            system: Some(unsafe { egui_winit::clipboard::Clipboard::new(display) }),
            local: String::new(),
        }
    }

    #[cfg(test)]
    pub fn local() -> Self {
        Self {
            system: None,
            local: String::new(),
        }
    }

    pub fn text(&mut self) -> Option<String> {
        match &mut self.system {
            Some(system) => system.get(),
            None => Some(self.local.clone()),
        }
        .filter(|text| !text.is_empty())
    }

    pub fn set_text(&mut self, text: String) {
        match &mut self.system {
            Some(system) => system.set_text(text),
            None => self.local = text,
        }
    }
}
