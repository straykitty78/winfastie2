use serde::Deserialize;
use std::process::Command;
use sysinfo::{Disks, Networks, System};

#[derive(Clone, Debug)]
pub struct DiskDetails {
    pub name: String,
    pub mount_point: String,
    pub file_system: String,
    pub total_bytes: u64,
    pub available_bytes: u64,
}

#[derive(Clone, Debug)]
pub struct GraphicsAdapter {
    pub name: String,
    pub driver_version: Option<String>,
}

#[derive(Clone, Debug)]
pub struct HardwareSnapshot {
    pub computer_name: Option<String>,
    pub system_model: Option<String>,
    pub operating_system: Option<String>,
    pub kernel_version: Option<String>,
    pub architecture: &'static str,
    pub uptime_seconds: u64,
    pub processor_name: Option<String>,
    pub physical_core_count: Option<usize>,
    pub logical_processor_count: usize,
    pub processor_frequency_mhz: Option<u64>,
    pub processor_usage_percent: f32,
    pub memory_total_bytes: u64,
    pub memory_used_bytes: u64,
    pub memory_available_bytes: u64,
    pub graphics_adapters: Result<Vec<GraphicsAdapter>, String>,
    pub motherboard: Option<String>,
    pub bios: Option<String>,
    pub disks: Vec<DiskDetails>,
    pub network_interfaces: Vec<String>,
}

pub struct HardwareManager {
    system: System,
    disks: Disks,
    networks: Networks,
    windows_details: Result<WindowsHardwareDetails, String>,
}

impl HardwareManager {
    pub fn new() -> Self {
        // `System::new` avoids collecting process data; this screen reports machine-wide hardware only.
        let mut system = System::new();
        system.refresh_cpu_all();
        system.refresh_memory();

        Self {
            system,
            disks: Disks::new_with_refreshed_list(),
            networks: Networks::new_with_refreshed_list(),
            windows_details: query_windows_hardware(),
        }
    }

    pub fn refresh(&mut self) -> HardwareSnapshot {
        // CPU usage is calculated from two samples, so reusing System preserves the previous sample.
        self.system.refresh_cpu_usage();
        self.system.refresh_memory();
        self.disks.refresh(true);
        self.networks.refresh(true);

        let first_cpu = self.system.cpus().first();
        let (graphics_adapters, system_model, motherboard, bios) = match &self.windows_details {
            Ok(details) => (
                Ok(details
                    .graphics_adapters
                    .iter()
                    .filter_map(|adapter| {
                        let name = adapter.name.trim();
                        (!name.is_empty()).then(|| GraphicsAdapter {
                            name: name.to_string(),
                            driver_version: adapter
                                .driver_version
                                .as_deref()
                                .map(str::trim)
                                .filter(|version| !version.is_empty())
                                .map(str::to_string),
                        })
                    })
                    .collect()),
                details.computer_system.as_ref().and_then(|computer| {
                    join_non_empty([computer.manufacturer.as_deref(), computer.model.as_deref()])
                }),
                details.motherboard.as_ref().and_then(|board| {
                    join_non_empty([board.manufacturer.as_deref(), board.product.as_deref()])
                }),
                details.bios.as_ref().and_then(|bios| {
                    join_non_empty([bios.manufacturer.as_deref(), bios.version.as_deref()])
                }),
            ),
            Err(error) => (Err(error.clone()), None, None, None),
        };

        let mut disks: Vec<_> = self
            .disks
            .list()
            .iter()
            .map(|disk| DiskDetails {
                name: disk.name().to_string_lossy().into_owned(),
                mount_point: disk.mount_point().to_string_lossy().into_owned(),
                file_system: disk.file_system().to_string_lossy().into_owned(),
                total_bytes: disk.total_space(),
                available_bytes: disk.available_space(),
            })
            .collect();
        disks.sort_unstable_by(|left, right| left.mount_point.cmp(&right.mount_point));

        let mut network_interfaces: Vec<_> = self.networks.list().keys().cloned().collect();
        network_interfaces.sort_unstable();

        HardwareSnapshot {
            computer_name: System::host_name(),
            system_model,
            operating_system: System::long_os_version().or_else(System::os_version),
            kernel_version: System::kernel_version(),
            architecture: std::env::consts::ARCH,
            uptime_seconds: System::uptime(),
            processor_name: first_cpu
                .map(|cpu| cpu.brand().trim().to_string())
                .filter(|name| !name.is_empty()),
            physical_core_count: System::physical_core_count(),
            logical_processor_count: self.system.cpus().len(),
            processor_frequency_mhz: first_cpu
                .map(|cpu| cpu.frequency())
                .filter(|frequency| *frequency > 0),
            processor_usage_percent: self.system.global_cpu_usage(),
            memory_total_bytes: self.system.total_memory(),
            memory_used_bytes: self.system.used_memory(),
            memory_available_bytes: self.system.available_memory(),
            graphics_adapters,
            motherboard,
            bios,
            disks,
            network_interfaces,
        }
    }

    pub fn refresh_windows_details(&mut self) {
        self.windows_details = query_windows_hardware();
    }
}

#[derive(Debug, Deserialize)]
struct WindowsHardwareDetails {
    #[serde(default)]
    graphics_adapters: Vec<WindowsGraphicsAdapter>,
    computer_system: Option<WindowsComputerSystem>,
    motherboard: Option<WindowsMotherboard>,
    bios: Option<WindowsBios>,
}

#[derive(Debug, Deserialize)]
struct WindowsGraphicsAdapter {
    #[serde(rename = "Name")]
    name: String,
    #[serde(rename = "DriverVersion")]
    driver_version: Option<String>,
}

#[derive(Debug, Deserialize)]
struct WindowsComputerSystem {
    #[serde(rename = "Manufacturer")]
    manufacturer: Option<String>,
    #[serde(rename = "Model")]
    model: Option<String>,
}

#[derive(Debug, Deserialize)]
struct WindowsMotherboard {
    #[serde(rename = "Manufacturer")]
    manufacturer: Option<String>,
    #[serde(rename = "Product")]
    product: Option<String>,
}

#[derive(Debug, Deserialize)]
struct WindowsBios {
    #[serde(rename = "Manufacturer")]
    manufacturer: Option<String>,
    #[serde(rename = "SMBIOSBIOSVersion")]
    version: Option<String>,
}

fn join_non_empty(parts: [Option<&str>; 2]) -> Option<String> {
    let value = parts
        .into_iter()
        .flatten()
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    (!value.is_empty()).then_some(value)
}

#[cfg(windows)]
fn query_windows_hardware() -> Result<WindowsHardwareDetails, String> {
    // CIM exposes GPU, motherboard, and BIOS details that sysinfo does not provide.
    const SCRIPT: &str = r#"
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
$graphics = @(Get-CimInstance -ClassName Win32_VideoController | Select-Object -Property Name, DriverVersion)
$computer = Get-CimInstance -ClassName Win32_ComputerSystem | Select-Object -First 1 -Property Manufacturer, Model
$board = Get-CimInstance -ClassName Win32_BaseBoard | Select-Object -First 1 -Property Manufacturer, Product
$bios = Get-CimInstance -ClassName Win32_BIOS | Select-Object -First 1 -Property Manufacturer, SMBIOSBIOSVersion
[ordered]@{ graphics_adapters = $graphics; computer_system = $computer; motherboard = $board; bios = $bios } | ConvertTo-Json -Depth 4 -Compress
"#;

    let output = Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", SCRIPT])
        .output()
        .map_err(|error| format!("Could not start PowerShell hardware query: {error}"))?;

    if !output.status.success() {
        let details = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(if details.is_empty() {
            format!("PowerShell hardware query exited with {}", output.status)
        } else {
            details
        });
    }

    serde_json::from_slice(&output.stdout)
        .map_err(|error| format!("Could not parse Windows hardware details: {error}"))
}

#[cfg(not(windows))]
fn query_windows_hardware() -> Result<WindowsHardwareDetails, String> {
    Err("GPU, motherboard, and BIOS details are only queried on Windows.".to_string())
}

#[cfg(test)]
mod tests {
    use super::WindowsHardwareDetails;

    #[test]
    fn parses_windows_hardware_query_output() {
        let json = r#"{
            "graphics_adapters": [
                {"Name": "Example GPU", "DriverVersion": "1.2.3"}
            ],
            "computer_system": {"Manufacturer": "Example", "Model": "Desktop"},
            "motherboard": {"Manufacturer": "Board maker", "Product": "Board model"},
            "bios": {"Manufacturer": "Firmware maker", "SMBIOSBIOSVersion": "1.0"}
        }"#;

        let details: WindowsHardwareDetails =
            serde_json::from_str(json).expect("Windows hardware JSON should match its model");

        assert_eq!(details.graphics_adapters.len(), 1);
        assert_eq!(details.graphics_adapters[0].name, "Example GPU");
        assert_eq!(
            details
                .computer_system
                .as_ref()
                .and_then(|system| system.model.as_deref()),
            Some("Desktop")
        );
    }
}
