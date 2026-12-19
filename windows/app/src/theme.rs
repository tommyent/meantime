//! Windows app-theme plugin: supplies `AppsUseLightTheme` on every pass so secondary
//! viewports (Settings, Timer Panel) stay in sync with Windows' Light/Dark setting.

use eframe::egui::{Context, FullOutput, Plugin, RawInput, Theme};

pub struct WindowsAppTheme<F> {
    read: F,
    depth: usize,
    theme: Option<Theme>,
}

impl<F> WindowsAppTheme<F> {
    pub fn new(read: F) -> Self {
        Self {
            read,
            depth: 0,
            theme: None,
        }
    }
}

impl<F: Fn() -> Option<Theme> + Send + Sync + 'static> Plugin for WindowsAppTheme<F> {
    fn debug_name(&self) -> &'static str {
        "Windows app theme"
    }

    fn input_hook(&mut self, _: &Context, input: &mut RawInput) {
        if self.depth == 0 {
            self.theme = (self.read)().or(input.system_theme);
        }
        input.system_theme = self.theme;
        self.depth += 1;
    }

    fn output_hook(&mut self, _: &Context, _: &mut FullOutput) {
        self.depth -= 1;
    }
}
