//! One app, shown in several windows. Each window draws from the same state
//! and redraws by itself.

use std::sync::{Arc, Mutex};

use crate::app::App;

pub struct Shared(Arc<Mutex<Local>>);

struct Local(App);

// The windows' callbacks have to be `Send`, but eframe calls all of them on
// the one thread with the event loop, which is also where the app is made and
// dropped. Nothing else is given this value.
unsafe impl Send for Local {}

impl Shared {
    pub fn new(app: App) -> Self {
        Self(Arc::new(Mutex::new(Local(app))))
    }

    #[cfg(test)]
    pub fn app(&self) -> std::sync::MutexGuard<'_, impl std::ops::DerefMut<Target = App>> {
        self.0.lock().unwrap()
    }
}

impl std::ops::Deref for Local {
    type Target = App;
    fn deref(&self) -> &App {
        &self.0
    }
}

impl std::ops::DerefMut for Local {
    fn deref_mut(&mut self) -> &mut App {
        &mut self.0
    }
}

impl eframe::App for Shared {
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        let open = {
            let mut app = self.0.lock().unwrap();
            app.update(ctx, frame);
            app.open_panes()
        };
        // Not while the app is locked: some systems draw them right here.
        // Without real windows, as in tests, they would cover each other.
        let open = if ctx.embed_viewports() {
            Vec::new()
        } else {
            open
        };
        for (pane, id, window) in open {
            let app = self.0.clone();
            ctx.show_viewport_deferred(id, window, move |ctx, _| {
                app.lock().unwrap().pane_window(ctx, pane);
            });
        }
    }
}
