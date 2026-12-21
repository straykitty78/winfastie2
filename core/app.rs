use crate::{
    config::settings::{AppEntry, Settings},
    modules::{
        hardware::{HardwareManager, HardwareSnapshot},
        winget::{self, InstallJob, InstallOutput, JobKind},
    },
};
use eframe::egui;
use std::{
    collections::{HashSet, VecDeque},
    time::{Duration, Instant},
};

const MAX_OUTPUT_LINES: usize = 200;
const ICON_SLOT_SIZE: f32 = 40.0;

// The two views serve separate purposes; switching pages preserves selections and installations.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Hardware,
    Apps,
    Debloat,
    Links,
}

pub struct WinfastieApp {
    settings: Settings,
    hardware_manager: HardwareManager,
    hardware: HardwareSnapshot,
    // Package IDs, rather than row indexes, preserve selections when switching categories.
    selected_packages: HashSet<String>,
    // The queue contains only selected apps; the GUI starts one Winget process at a time.
    install_queue: VecDeque<AppEntry>,
    page: Page,
    category_index: usize,
    debloat_acknowledged: bool,
    last_refresh: Instant,
    install_job: Option<InstallJob>,
    output: VecDeque<String>,
    status: String,
}

impl WinfastieApp {
    pub fn new(settings: Settings) -> Self {
        let mut hardware_manager = HardwareManager::new();
        let hardware = hardware_manager.refresh();

        let mut app = Self {
            settings,
            hardware_manager,
            hardware,
            selected_packages: HashSet::new(),
            install_queue: VecDeque::new(),
            page: Page::Hardware,
            category_index: 0,
            debloat_acknowledged: false,
            last_refresh: Instant::now(),
            install_job: None,
            output: VecDeque::new(),
            status: "Ready".to_string(),
        };
        app.ensure_winget();
        app
    }

    fn refresh_hardware(&mut self) {
        self.hardware = self.hardware_manager.refresh();
        self.last_refresh = Instant::now();
    }

    fn refresh_all_hardware(&mut self) {
        self.hardware_manager.refresh_windows_details();
        self.refresh_hardware();
    }

    fn push_output(&mut self, message: String) {
        // Keep the log bounded so long output cannot grow memory indefinitely.
        if self.output.len() == MAX_OUTPUT_LINES {
            self.output.pop_front();
        }
        self.output.push_back(message);
    }

    fn draw_hardware(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if ui.button("Refresh hardware details").clicked() {
                self.refresh_all_hardware();
            }
        });

        egui::ScrollArea::vertical()
            .id_salt("hardware-details")
            .show(ui, |ui| {
                ui.heading("System");
                ui.label(format!(
                    "Computer: {}",
                    self.hardware
                        .computer_name
                        .as_deref()
                        .unwrap_or("Unavailable")
                ));
                ui.label(format!(
                    "System model: {}",
                    self.hardware
                        .system_model
                        .as_deref()
                        .unwrap_or("Unavailable")
                ));
                ui.label(format!(
                    "Operating system: {}",
                    self.hardware
                        .operating_system
                        .as_deref()
                        .unwrap_or("Unavailable")
                ));
                ui.label(format!("Architecture: {}", self.hardware.architecture));
                ui.label(format!(
                    "Kernel: {}",
                    self.hardware
                        .kernel_version
                        .as_deref()
                        .unwrap_or("Unavailable")
                ));
                ui.label(format!(
                    "Uptime: {}",
                    format_uptime(self.hardware.uptime_seconds)
                ));

                ui.separator();
                ui.heading("Processor");
                ui.label(format!(
                    "Model: {}",
                    self.hardware
                        .processor_name
                        .as_deref()
                        .unwrap_or("Unavailable")
                ));
                ui.label(format!(
                    "Cores: {} physical / {} logical",
                    self.hardware
                        .physical_core_count
                        .map_or_else(|| "Unavailable".to_string(), |count| count.to_string()),
                    self.hardware.logical_processor_count
                ));
                ui.label(format!(
                    "Reported frequency: {}",
                    self.hardware
                        .processor_frequency_mhz
                        .map_or_else(|| "Unavailable".to_string(), |mhz| format!("{mhz} MHz"))
                ));
                ui.label(format!(
                    "Overall CPU usage: {:.1}%",
                    self.hardware.processor_usage_percent
                ));

                ui.separator();
                ui.heading("Memory");
                ui.label(format!(
                    "Used: {} / {}",
                    format_bytes(self.hardware.memory_used_bytes),
                    format_bytes(self.hardware.memory_total_bytes)
                ));
                ui.label(format!(
                    "Available: {}",
                    format_bytes(self.hardware.memory_available_bytes)
                ));

                ui.separator();
                ui.heading("Graphics");
                match &self.hardware.graphics_adapters {
                    Ok(adapters) if adapters.is_empty() => {
                        ui.label("Windows did not report any graphics adapters.");
                    }
                    Ok(adapters) => {
                        for adapter in adapters {
                            ui.label(format!("GPU: {}", adapter.name));
                            ui.label(format!(
                                "Driver: {}",
                                adapter.driver_version.as_deref().unwrap_or("Unavailable")
                            ));
                        }
                    }
                    Err(error) => {
                        ui.colored_label(
                            egui::Color32::RED,
                            format!("Could not retrieve graphics details: {error}"),
                        );
                    }
                }

                ui.separator();
                ui.heading("Motherboard and BIOS");
                ui.label(format!(
                    "Motherboard: {}",
                    self.hardware
                        .motherboard
                        .as_deref()
                        .unwrap_or("Unavailable")
                ));
                ui.label(format!(
                    "BIOS: {}",
                    self.hardware.bios.as_deref().unwrap_or("Unavailable")
                ));

                ui.separator();
                ui.heading("Storage");
                if self.hardware.disks.is_empty() {
                    ui.label("No storage volumes were detected.");
                }
                for disk in &self.hardware.disks {
                    let used_bytes = disk.total_bytes.saturating_sub(disk.available_bytes);
                    ui.label(format!(
                        "{} — {} ({})",
                        disk.mount_point, disk.name, disk.file_system
                    ));
                    ui.label(format!(
                        "Used: {} / {} — available: {}",
                        format_bytes(used_bytes),
                        format_bytes(disk.total_bytes),
                        format_bytes(disk.available_bytes)
                    ));
                }

                ui.separator();
                ui.heading("Network adapters");
                if self.hardware.network_interfaces.is_empty() {
                    ui.label("No network adapters were detected.");
                } else {
                    for interface in &self.hardware.network_interfaces {
                        ui.label(interface);
                    }
                }
            });
    }

    fn draw_links(&self, ui: &mut egui::Ui) {
        ui.heading("My accounts,");
        ui.label("thank you for using my app!!! leave a good review pls :(");

        if self.settings.links().is_empty() {
            ui.label("No account links are configured.");
            return;
        }

        for link in self.settings.links() {
            let button = if link.icon_url.is_empty() {
                ui.button(&link.name)
            } else {
                ui.add(egui::Button::image_and_text(
                    egui::Image::from_uri(link.icon_url.as_str())
                        .fit_to_exact_size(egui::Vec2::splat(18.0)),
                    &link.name,
                ))
            };
            if button.clicked() {
                ui.ctx().open_url(egui::OpenUrl::new_tab(&link.url));
            }
        }
    }

    fn draw_debloat(&mut self, ui: &mut egui::Ui) {
        let vertical_space = (ui.available_height() - 440.0).max(0.0) / 2.0;
        ui.add_space(vertical_space);

        ui.vertical_centered(|ui| {
            ui.heading(egui::RichText::new("Debloat Windows").size(30.0));
            ui.add_space(12.0);
            ui.label("Launch the optional Win11Debloat customization tool.");
            ui.hyperlink_to(
                "Review the tool and its source",
                "https://debloat.raphi.re/",
            );
            ui.add_space(12.0);
            ui.colored_label(
                egui::Color32::YELLOW,
                "This downloads and runs a PowerShell script from the internet with your user privileges. Review it before continuing.",
            );
            ui.add_space(12.0);
            ui.checkbox(
                &mut self.debloat_acknowledged,
                "I understand and want to launch Win11Debloat.",
            );
            ui.add_space(18.0);

            let button_width = ui.available_width().min(640.0);
            if ui
                .add_enabled(
                    self.debloat_acknowledged,
                    egui::Button::new(egui::RichText::new("Launch Win11Debloat").size(28.0))
                        .min_size(egui::vec2(button_width, 190.0)),
                )
                .clicked()
            {
                self.debloat_acknowledged = false;
                match crate::modules::debloat::launch() {
                    Ok(()) => self.status = "Launched Win11Debloat".to_string(),
                    Err(error) => self.status = format!("Could not launch Win11Debloat: {error}"),
                }
            }
        });
    }

    fn draw_apps(&mut self, ui: &mut egui::Ui) {
        if self.settings.categories.is_empty() {
            ui.label("No categories are configured.");
            return;
        }

        self.category_index = self.category_index.min(self.settings.categories.len() - 1);
        let current_category = &self.settings.categories[self.category_index];

        egui::ComboBox::from_label("Category")
            .selected_text(format!(
                "{} {}",
                current_category.icon, current_category.name
            ))
            .show_ui(ui, |ui| {
                for (index, category) in self.settings.categories.iter().enumerate() {
                    ui.selectable_value(
                        &mut self.category_index,
                        index,
                        format!("{} {}", category.icon, category.name),
                    );
                }
            });

        // Count selections across all categories, not only the currently visible one.
        let selected_count = self.selected_packages.len();
        ui.horizontal(|ui| {
            ui.label(format!("{selected_count} apps selected"));
            if ui
                .add_enabled(
                    selected_count > 0 && !self.is_installing(),
                    egui::Button::new("Install selected"),
                )
                .clicked()
            {
                self.queue_selected_apps();
            }
        });

        egui::ScrollArea::vertical()
            .id_salt("app-catalog")
            .max_height(360.0)
            .show(ui, |ui| {
                let category = &self.settings.categories[self.category_index];
                for app in &category.apps {
                    draw_app_row(ui, app, &mut self.selected_packages);
                }
            });

        ui.separator();
        ui.label("Installation messages");
        egui::ScrollArea::vertical()
            .id_salt("install-output")
            .max_height(150.0)
            .stick_to_bottom(true)
            .show(ui, |ui| {
                for line in &self.output {
                    ui.label(line);
                }
            });
    }

    fn queue_selected_apps(&mut self) {
        // Copy selected apps into the queue so changing screens cannot alter an installation
        // that is already in progress.
        self.install_queue = self
            .settings
            .categories
            .iter()
            .flat_map(|category| &category.apps)
            .filter(|app| self.selected_packages.contains(&app.package_id))
            .cloned()
            .collect();
        self.selected_packages.clear();
        self.output.clear();
        self.push_output(format!(
            "Queued {} installations.",
            self.install_queue.len()
        ));
        self.start_next_install();
    }

    fn start_next_install(&mut self) {
        while let Some(app) = self.install_queue.pop_front() {
            match winget::is_available() {
                Ok(true) => {}
                Ok(false) => {
                    self.install_queue.push_front(app);
                    self.start_winget_setup();
                    return;
                }
                Err(error) => {
                    self.status = format!("Could not check for Winget: {error}");
                    self.push_output(format!("{}: {error}", app.name));
                    self.selected_packages.insert(app.package_id);
                    continue;
                }
            }

            match winget::start_install(&app.name, &app.package_id) {
                Ok(job) => {
                    self.status = format!("Installing {}", job.app_name);
                    self.install_job = Some(job);
                    return;
                }
                Err(error) => {
                    // An invalid package ID does not block the other selected apps.
                    self.status = format!("Failed to start Winget: {error}");
                    self.push_output(format!("{}: {error}", app.name));
                }
            }
        }
        self.status = "Installation queue finished".to_string();
    }

    fn ensure_winget(&mut self) {
        match winget::is_available() {
            Ok(true) => {}
            Ok(false) => self.start_winget_setup(),
            Err(error) => {
                self.status = format!("Could not check for Winget: {error}");
                self.push_output(self.status.clone());
            }
        }
    }

    fn start_winget_setup(&mut self) {
        match winget::start_winget_setup() {
            Ok(job) => {
                self.status = "Setting up Winget".to_string();
                self.push_output(
                    "Winget was not found. Starting its Windows package setup.".to_string(),
                );
                self.install_job = Some(job);
            }
            Err(error) => {
                self.status = format!("Could not start Winget setup: {error}");
                self.push_output(self.status.clone());
                self.restore_queued_selections();
            }
        }
    }

    fn restore_queued_selections(&mut self) {
        for app in self.install_queue.drain(..) {
            self.selected_packages.insert(app.package_id);
        }
    }

    fn is_installing(&self) -> bool {
        self.install_job.is_some() || !self.install_queue.is_empty()
    }

    fn poll_installation(&mut self) {
        let Some(mut job) = self.install_job.take() else {
            return;
        };

        self.drain_job_output(&job);

        // Drain the channel first; when the process exits, join the readers and collect any final lines.
        // try_complete does not wait: if Winget is still running, the UI checks again next frame.
        match job.try_complete() {
            Ok(Some(status)) => {
                if let Err(error) = job.join_readers() {
                    self.push_output(format!("Failed to read Winget output: {error}"));
                }
                self.drain_job_output(&job);

                if job.kind == JobKind::WingetSetup {
                    if status.success() {
                        match winget::is_available() {
                            Ok(true) => {
                                self.status = "Winget is ready".to_string();
                                self.push_output(self.status.clone());
                                if !self.install_queue.is_empty() {
                                    self.start_next_install();
                                }
                            }
                            Ok(false) => {
                                self.status =
                                    "Winget setup finished, but Winget is still unavailable."
                                        .to_string();
                                self.push_output(self.status.clone());
                                self.restore_queued_selections();
                            }
                            Err(error) => {
                                self.status = format!("Could not verify Winget setup: {error}");
                                self.push_output(self.status.clone());
                                self.restore_queued_selections();
                            }
                        }
                    } else {
                        self.status = format!("Winget setup failed ({status})");
                        self.push_output(self.status.clone());
                        self.restore_queued_selections();
                    }
                    return;
                }

                if status.success() {
                    self.status = format!("{} installed successfully", job.app_name);
                    self.push_output(self.status.clone());
                } else {
                    self.status = format!("Installation of {} failed ({status})", job.app_name);
                    self.push_output(self.status.clone());
                }

                self.start_next_install();
            }
            Ok(None) => self.install_job = Some(job),
            Err(error) => {
                self.status = format!("Could not check Winget: {error}");
                self.push_output(self.status.clone());
                self.install_job = Some(job);
            }
        }
    }

    fn drain_job_output(&mut self, job: &InstallJob) {
        while let Some(message) = job.try_read_output() {
            let line = match message {
                InstallOutput::Stdout(line) => line,
                InstallOutput::Stderr(line) => format!("Winget: {line}"),
                InstallOutput::ReadError(error) => format!("Failed to read output: {error}"),
            };
            self.push_output(line);
        }
    }
}

impl eframe::App for WinfastieApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Poll non-blocking work on each GUI update.
        self.poll_installation();

        let refresh_interval = Duration::from_secs(self.settings.refresh_interval_seconds.max(1));
        if self.last_refresh.elapsed() >= refresh_interval {
            self.refresh_hardware();
        }

        egui::TopBottomPanel::top("navigation").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.heading("Winfastie");
                ui.separator();
                ui.selectable_value(&mut self.page, Page::Hardware, "Hardware");
                ui.selectable_value(&mut self.page, Page::Apps, "App");
                ui.selectable_value(&mut self.page, Page::Debloat, "Debloat Windows");
                ui.selectable_value(&mut self.page, Page::Links, "Links");
            });
        });

        egui::CentralPanel::default().show(ctx, |ui| match self.page {
            Page::Hardware => self.draw_hardware(ui),
            Page::Apps => self.draw_apps(ui),
            Page::Debloat => self.draw_debloat(ui),
            Page::Links => self.draw_links(ui),
        });

        egui::TopBottomPanel::bottom("status").show(ctx, |ui| {
            ui.label(&self.status);
        });

        // Repaint frequently for logs and spinners only while an installation is running.
        // Otherwise, wait until the next process refresh to avoid unnecessary work.
        let repaint_after = if self.is_installing() {
            Duration::from_millis(100)
        } else {
            refresh_interval.saturating_sub(self.last_refresh.elapsed())
        };
        ctx.request_repaint_after(repaint_after);
    }
}

fn format_bytes(bytes: u64) -> String {
    format!("{:.2} GiB", bytes as f64 / 1_073_741_824.0)
}

fn format_uptime(seconds: u64) -> String {
    let days = seconds / 86_400;
    let hours = (seconds % 86_400) / 3_600;
    let minutes = (seconds % 3_600) / 60;
    format!("{days}d {hours}h {minutes}m")
}

fn draw_app_row(ui: &mut egui::Ui, app: &AppEntry, selected_packages: &mut HashSet<String>) {
    ui.horizontal(|ui| {
        let mut selected = selected_packages.contains(&app.package_id);
        if ui.checkbox(&mut selected, &app.name).changed() {
            if selected {
                selected_packages.insert(app.package_id.clone());
            } else {
                selected_packages.remove(&app.package_id);
            }
        }

        if !app.description.is_empty() {
            ui.small(&app.description);
        }

        // Keep a fixed slot so the icon stays aligned when enlarged on hover.
        let spacer = (ui.available_width() - ICON_SLOT_SIZE).max(0.0);
        ui.add_space(spacer);

        let (slot, response) =
            ui.allocate_exact_size(egui::Vec2::splat(ICON_SLOT_SIZE), egui::Sense::hover());
        let icon_size = if response.hovered() { 32.0 } else { 24.0 };
        let icon_rect = egui::Rect::from_center_size(slot.center(), egui::Vec2::splat(icon_size));

        if !app.icon_url.is_empty() {
            // The URL comes from configuration rather than a hard-coded lookup table.
            // egui loads the image asynchronously and reuses the texture for this URL.
            let image = egui::Image::from_uri(app.icon_url.as_str())
                .fit_to_exact_size(egui::Vec2::splat(icon_size));
            ui.put(icon_rect, image);
        } else if !app.icon.is_empty() {
            ui.painter().text(
                icon_rect.center(),
                egui::Align2::CENTER_CENTER,
                &app.icon,
                egui::FontId::proportional(icon_size * 0.75),
                egui::Color32::WHITE,
            );
        }

        let _ = response.on_hover_text(&app.name);
    });
}
