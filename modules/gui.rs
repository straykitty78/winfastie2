use std::error::Error;

use crate::{app_core::app::WinfastieApp, config::settings::Settings};

// Create the native window and delegate drawing to `WinfastieApp`.
// Propagate eframe errors to `main` so a window failure is not reported as success.
pub fn run() -> eframe::Result<()> {
    let icon_image = image::load_from_memory(include_bytes!("../assets/winfastie.ico"))
        .map_err(|error| eframe::Error::AppCreation(Box::new(error)))?
        .into_rgba8();
    let native_options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default().with_icon(eframe::egui::IconData {
            width: icon_image.width(),
            height: icon_image.height(),
            rgba: icon_image.into_raw(),
        }),
        ..Default::default()
    };

    eframe::run_native(
        "Winfastie, made by: straykitty78",
        native_options,
        Box::new(|creation_context| {
            // Enable HTTP loading and decoding for SVG and ICO image formats.
            egui_extras::install_image_loaders(&creation_context.egui_ctx);

            // Stop startup with a visible error if the JSON or user folder cannot be read,
            // rather than showing a misleading empty catalog.
            let settings = Settings::load()
                .map_err(|error| Box::new(error) as Box<dyn Error + Send + Sync>)?;

            // Pass validated settings to the window; do not reload the file on every frame.
            Ok(Box::new(WinfastieApp::new(settings)))
        }),
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn bundled_icon_decodes_for_the_native_window() {
        let icon = image::load_from_memory(include_bytes!("../assets/winfastie.ico"))
            .expect("bundled icon should be a valid ICO");
        assert!(!icon.into_rgba8().into_raw().is_empty());
    }
}
