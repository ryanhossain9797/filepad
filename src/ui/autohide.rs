pub const HIDE_AFTER: f64 = 3.0;

pub struct AutoHide {
    pub visible: bool,
    last_activity: Option<f64>,
}

impl Default for AutoHide {
    fn default() -> Self {
        Self {
            visible: true,
            last_activity: None,
        }
    }
}

impl AutoHide {
    pub fn touch(&mut self, now: f64) {
        self.last_activity = Some(now);
    }

    pub fn show(&mut self, now: f64) {
        self.visible = true;
        self.touch(now);
    }

    pub fn hide(&mut self) {
        self.visible = false;
    }

    pub fn tick(&mut self, now: f64) -> Option<f64> {
        if !self.visible {
            return None;
        }
        let remaining = HIDE_AFTER - (now - *self.last_activity.get_or_insert(now));
        if remaining <= 0.0 {
            self.hide();
            None
        } else {
            Some(remaining)
        }
    }
}
