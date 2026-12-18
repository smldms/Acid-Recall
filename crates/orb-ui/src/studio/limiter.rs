use crate::app::App;

impl App {
    pub(crate) fn master_limiter_enabled(&self) -> bool {
        !self.studio.limiter_bypassed
    }

    /// The bypass belongs to the current session, outside scenes and projects.
    pub fn set_master_limiter(&mut self, on: bool) {
        self.studio.limiter_bypassed = !on;
        if let Some(link) = &mut self.link {
            link.player().set_master_limiter(on);
        }
    }

    pub(crate) fn limiter_reduction_db(&self) -> f32 {
        if self.master_limiter_enabled() {
            self.link.as_ref().map_or(0.0, |l| l.limiter_reduction_db())
        } else {
            0.0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Panel;

    #[test]
    fn limiter_starts_on_and_a_deliberate_bypass_survives_studio_reset() {
        let mut app = App::new(Panel::new(), None);
        assert!(app.master_limiter_enabled());
        app.set_master_limiter(false);
        app.reset_studio();
        assert!(!app.master_limiter_enabled());
        assert_eq!(app.limiter_reduction_db(), 0.0);
        app.set_master_limiter(true);
        assert!(app.master_limiter_enabled());
    }
}
