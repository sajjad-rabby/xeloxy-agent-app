//! GPU discovery.
//!
//! Windows exposes display adapters through WMI (`Win32_VideoController`), but
//! that class lies about memory: `AdapterRAM` is a 32 bit field and saturates
//! at 4 GiB, so a 6 GiB Intel Arc A380 is reported as a 4 GiB card. The
//! inventory below is therefore corrected through a table of known card
//! families, and `nvidia-smi` is preferred over WMI whenever it is available.

use std::path::PathBuf;
use std::process::Command;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use xeloxy_core::{GpuBackend, HideConsole};

/// One gibibyte.
const GIB: u64 = 1024 * 1024 * 1024;

/// The smallest VRAM value we are willing to report for an adapter.
const MIN_VRAM_BYTES: u64 = GIB;

/// PowerShell query used to inventory the display adapters of the machine.
const VIDEO_CONTROLLER_QUERY: &str =
    "Get-CimInstance Win32_VideoController | Select-Object Name,AdapterRAM,DriverVersion | ConvertTo-Json -Compress";

/// Vendor of a display adapter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum GpuVendor {
    Intel,
    Nvidia,
    Amd,
    Other,
}

impl GpuVendor {
    /// Lowercase identifier, handy for UI chips and logs.
    pub fn as_str(&self) -> &'static str {
        match self {
            GpuVendor::Intel => "intel",
            GpuVendor::Nvidia => "nvidia",
            GpuVendor::Amd => "amd",
            GpuVendor::Other => "other",
        }
    }
}

/// A single display adapter and the compute backend it can drive.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GpuInfo {
    /// Marketing name as reported by the driver.
    pub name: String,
    /// Vendor parsed from the name.
    pub vendor: GpuVendor,
    /// Dedicated video memory in bytes.
    pub vram_bytes: u64,
    /// Compute backend that should be used with this adapter.
    pub backend: GpuBackend,
    /// Driver version, when the driver exposes one.
    pub driver_version: Option<String>,
}

impl GpuInfo {
    /// Dedicated video memory expressed in mebibytes.
    pub fn vram_mb(&self) -> u64 {
        self.vram_bytes / (1024 * 1024)
    }
}

/// Known card families whose real VRAM `AdapterRAM` misreports.
///
/// Every entry is a sequence of name tokens that has to appear, in order and
/// without gaps, inside the tokenized adapter name. Token matching keeps the
/// table working for vendor names that carry trademark noise such as
/// `Intel(R) Arc(TM) A380 Graphics`.
///
/// The list is ordered, so the more specific families have to come first
/// (`RTX 3060 TI` before `RTX 3060`).
const KNOWN_VRAM_TABLE: &[(&[&str], u64)] = &[
    // Intel Arc (discrete).
    (&["ARC", "A380"], 6),
    (&["ARC", "A310"], 4),
    (&["ARC", "A510"], 8),
    (&["ARC", "A580"], 8),
    (&["ARC", "A750"], 8),
    (&["ARC", "A770"], 8),
    (&["ARC", "B570"], 10),
    (&["ARC", "B580"], 12),
    // NVIDIA GeForce RTX 50 / 40 / 30 / 20 series.
    (&["RTX", "5090"], 32),
    (&["RTX", "5080"], 16),
    (&["RTX", "5070", "TI"], 16),
    (&["RTX", "5070"], 12),
    (&["RTX", "4090"], 24),
    (&["RTX", "4080"], 16),
    (&["RTX", "4070", "TI"], 12),
    (&["RTX", "4070"], 12),
    (&["RTX", "4060"], 8),
    (&["RTX", "3090"], 24),
    (&["RTX", "3080", "TI"], 12),
    (&["RTX", "3080"], 10),
    (&["RTX", "3070"], 8),
    (&["RTX", "3060", "TI"], 8),
    (&["RTX", "3060"], 12),
    (&["RTX", "2080", "TI"], 11),
    (&["RTX", "2080"], 8),
    (&["RTX", "2060"], 6),
    (&["GTX", "1660", "TI"], 6),
    (&["GTX", "1660"], 6),
    (&["GTX", "1080", "TI"], 11),
    (&["GTX", "1080"], 8),
    (&["GTX", "1070"], 8),
    // AMD Radeon RX.
    (&["RX", "9070", "XT"], 16),
    (&["RX", "9070"], 16),
    (&["RX", "7900", "XTX"], 24),
    (&["RX", "7900", "XT"], 20),
    (&["RX", "7900", "GRE"], 16),
    (&["RX", "7800", "XT"], 16),
    (&["RX", "7700", "XT"], 12),
    (&["RX", "7600", "XT"], 16),
    (&["RX", "7600"], 8),
    (&["RX", "6800", "XT"], 16),
    (&["RX", "6700", "XT"], 12),
];

/// Where a VRAM figure came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum VramSource {
    /// A known card family or an advertised capacity.
    Known,
    /// The (unreliable) `AdapterRAM` field.
    AdapterRam,
}

/// A display adapter as reported by the operating system.
#[derive(Debug, Clone)]
struct Adapter {
    name: String,
    vendor: GpuVendor,
    vram_bytes: u64,
    backend: GpuBackend,
    driver_version: Option<String>,
}

/// One row of the `nvidia-smi` CSV output.
#[derive(Debug, Clone)]
struct NvidiaSmiEntry {
    name: String,
    memory_mib: Option<u64>,
    driver_version: Option<String>,
}

/// Detect every display adapter of the machine.
///
/// The list is empty when the platform exposes no usable adapter or when every
/// probe failed; callers are expected to fall back to CPU inference.
pub fn detect_gpus() -> Vec<GpuInfo> {
    detect_gpus_detailed().0
}

/// Detect the display adapters and collect human readable notes about the
/// corrections that had to be applied.
pub(crate) fn detect_gpus_detailed() -> (Vec<GpuInfo>, Vec<String>) {
    let mut notes = Vec::new();
    let mut adapters = Vec::new();

    #[cfg(target_os = "windows")]
    adapters.extend(windows_video_controllers(&mut notes));

    let smi = probe_nvidia_smi();
    merge_nvidia_smi(&mut adapters, &smi);

    let gpus = adapters
        .into_iter()
        .map(|adapter| GpuInfo {
            name: adapter.name,
            vendor: adapter.vendor,
            vram_bytes: adapter.vram_bytes,
            backend: adapter.backend,
            driver_version: adapter.driver_version,
        })
        .collect();

    (gpus, notes)
}

/// True when the Vulkan loader is present in the Windows system directory.
pub fn vulkan_available() -> bool {
    system32_dir()
        .map(|dir| dir.join("vulkan-1.dll").is_file())
        .unwrap_or(false)
}

/// True when the adapter is a discrete accelerator usable for local models.
pub(crate) fn is_discrete_accelerator(name: &str, vendor: GpuVendor) -> bool {
    let tokens = tokenize(name);
    match vendor {
        GpuVendor::Nvidia => true,
        GpuVendor::Intel => tokens.iter().any(|token| token == "ARC"),
        GpuVendor::Amd => tokens.iter().any(|token| token == "RX"),
        GpuVendor::Other => false,
    }
}

/// True when the adapter is an Intel Arc A380.
pub(crate) fn is_arc_a380(name: &str) -> bool {
    let tokens = tokenize(name);
    tokens.iter().any(|token| token == "ARC") && tokens.iter().any(|token| token == "A380")
}

/// Parse the vendor out of an adapter name.
pub fn vendor_from_name(name: &str) -> GpuVendor {
    let upper = name.to_ascii_uppercase();
    if upper.contains("NVIDIA")
        || upper.contains("GEFORCE")
        || upper.contains("QUADRO")
        || upper.contains("TESLA")
        || upper.contains("RTX")
        || upper.contains("GTX")
    {
        GpuVendor::Nvidia
    } else if upper.contains("INTEL") || upper.contains("ARC") {
        GpuVendor::Intel
    } else if upper.contains("AMD") || upper.contains("RADEON") || upper.contains("RX ") {
        GpuVendor::Amd
    } else {
        GpuVendor::Other
    }
}

/// Pick the compute backend that matches the adapter.
pub fn backend_for(name: &str, vendor: GpuVendor) -> GpuBackend {
    match vendor {
        GpuVendor::Nvidia => GpuBackend::Cuda,
        GpuVendor::Intel => {
            if name.to_ascii_uppercase().contains("ARC") {
                GpuBackend::Vulkan
            } else {
                GpuBackend::DirectX12
            }
        }
        GpuVendor::Amd => GpuBackend::Vulkan,
        GpuVendor::Other => GpuBackend::DirectX12,
    }
}

/// Resolve the true VRAM of an adapter.
///
/// Returns the byte count and where the value came from.
fn resolve_vram(name: &str, adapter_ram: Option<u64>) -> (u64, VramSource) {
    let tokens = tokenize(name);

    if let Some(gib) = advertised_capacity_gib(&tokens) {
        return (gib * GIB, VramSource::Known);
    }

    for (pattern, gib) in KNOWN_VRAM_TABLE {
        if contains_tokens(&tokens, pattern) {
            return (gib * GIB, VramSource::Known);
        }
    }

    let raw = adapter_ram.unwrap_or(0);
    (raw.max(MIN_VRAM_BYTES), VramSource::AdapterRam)
}

/// Split an adapter name into uppercase alphanumeric tokens.
fn tokenize(name: &str) -> Vec<String> {
    name.split(|character: char| !character.is_ascii_alphanumeric())
        .filter(|token| !token.is_empty())
        .map(|token| token.to_ascii_uppercase())
        .collect()
}

/// True when every token of `needle` appears inside `haystack`, in order.
///
/// Gaps are allowed so that trademark noise between the tokens does not break
/// the match: `Intel(R) Arc(TM) A380 Graphics` tokenizes to
/// `INTEL R ARC TM A380 GRAPHICS` and still matches `ARC A380`.
fn contains_tokens(haystack: &[String], needle: &[&str]) -> bool {
    if needle.is_empty() {
        return false;
    }
    let mut position = 0usize;
    for token in haystack {
        if token == needle[position] {
            position += 1;
            if position == needle.len() {
                return true;
            }
        }
    }
    false
}

/// Read a memory capacity that is printed in the adapter name (`16GB`, `16 GB`).
fn advertised_capacity_gib(tokens: &[String]) -> Option<u64> {
    for (index, token) in tokens.iter().enumerate() {
        if let Some(number) = token.strip_suffix("GB") {
            if let Ok(gib) = number.parse::<u64>() {
                if (2..=64).contains(&gib) {
                    return Some(gib);
                }
            }
        }
        if token == "GB" {
            if let Some(previous) = index
                .checked_sub(1)
                .and_then(|position| tokens.get(position))
            {
                if let Ok(gib) = previous.parse::<u64>() {
                    if (2..=64).contains(&gib) {
                        return Some(gib);
                    }
                }
            }
        }
    }
    None
}

/// Windows inventory of the display adapters.
#[cfg(target_os = "windows")]
fn windows_video_controllers(notes: &mut Vec<String>) -> Vec<Adapter> {
    let Some(payload) = run_powershell(VIDEO_CONTROLLER_QUERY) else {
        tracing::debug!("xeloxy-hal: Win32_VideoController query failed");
        notes.push("WMI display adapter inventory failed; falling back to nvidia-smi.".to_string());
        return Vec::new();
    };

    let Ok(value) = serde_json::from_str::<Value>(&payload) else {
        tracing::warn!("xeloxy-hal: could not parse Win32_VideoController payload");
        notes.push("WMI display adapter inventory returned malformed JSON.".to_string());
        return Vec::new();
    };

    let mut adapters = Vec::new();
    for entry in video_controller_entries(&value) {
        let Some(name) = entry.name else { continue };
        if name.trim().is_empty() {
            continue;
        }
        let name = name.trim().to_string();
        let vendor = vendor_from_name(&name);
        let (vram_bytes, source) = resolve_vram(&name, entry.adapter_ram);
        let backend = backend_for(&name, vendor);

        if source == VramSource::Known {
            if let Some(reported) = entry.adapter_ram {
                let reported_mb = reported / (1024 * 1024);
                let true_mb = vram_bytes / (1024 * 1024);
                if reported_mb != true_mb {
                    notes.push(format!(
                        "VRAM corrected for {name}: AdapterRAM reported {reported_mb} MiB, using {true_mb} MiB."
                    ));
                }
            }
        }

        adapters.push(Adapter {
            name,
            vendor,
            vram_bytes,
            backend,
            driver_version: entry.driver_version,
        });
    }

    adapters
}

/// Non Windows platforms have no WMI inventory; only `nvidia-smi` can report.
#[cfg(not(target_os = "windows"))]
fn windows_video_controllers(_notes: &mut Vec<String>) -> Vec<Adapter> {
    Vec::new()
}

/// One `Win32_VideoController` row.
#[derive(Debug, Clone)]
struct VideoControllerEntry {
    name: Option<String>,
    adapter_ram: Option<u64>,
    driver_version: Option<String>,
}

/// Extract the controller rows from a `ConvertTo-Json` payload.
///
/// The payload is a single object when only one adapter exists and an array
/// when several do.
fn video_controller_entries(value: &Value) -> Vec<VideoControllerEntry> {
    let items: Vec<&Value> = match value {
        Value::Array(items) => items.iter().collect(),
        Value::Object(_) => vec![value],
        _ => Vec::new(),
    };

    items
        .into_iter()
        .filter_map(|item| {
            let object = item.as_object()?;
            Some(VideoControllerEntry {
                name: object
                    .get("Name")
                    .and_then(Value::as_str)
                    .map(str::to_owned),
                adapter_ram: object.get("AdapterRAM").and_then(json_u64),
                driver_version: object
                    .get("DriverVersion")
                    .and_then(Value::as_str)
                    .map(str::to_owned),
            })
        })
        .collect()
}

/// Read a number that a JSON producer may have encoded as a number or a string.
fn json_u64(value: &Value) -> Option<u64> {
    match value {
        Value::Number(number) => number.as_u64(),
        Value::String(text) => text.trim().parse::<u64>().ok(),
        _ => None,
    }
}

/// Run a PowerShell snippet and return its standard output.
#[cfg(target_os = "windows")]
fn run_powershell(script: &str) -> Option<String> {
    for program in powershell_candidates() {
        let output = Command::new(&program)
            .args(["-NoProfile", "-Command", script])
            // The inventory runs from a desktop application that polls it
            // every few seconds. Without this flag every poll would flash
            // a console window on the screen.
            .hide_console()
            .output()
            .ok();
        if let Some(output) = output {
            if !output.status.success() {
                continue;
            }
            let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
            if !text.is_empty() {
                return Some(text);
            }
        }
    }
    None
}

/// Locations of the Windows PowerShell executable.
#[cfg(target_os = "windows")]
fn powershell_candidates() -> Vec<String> {
    let mut candidates = vec!["powershell.exe".to_string()];
    if let Some(dir) = system32_dir() {
        candidates.push(
            dir.join("WindowsPowerShell")
                .join("v1.0")
                .join("powershell.exe")
                .to_string_lossy()
                .into_owned(),
        );
    }
    candidates
}

/// The Windows system directory.
fn system32_dir() -> Option<PathBuf> {
    if let Ok(root) = std::env::var("SystemRoot") {
        if !root.trim().is_empty() {
            let candidate = PathBuf::from(root).join("System32");
            if candidate.is_dir() {
                return Some(candidate);
            }
        }
    }
    let candidate = PathBuf::from(r"C:\Windows\System32");
    if candidate.is_dir() {
        Some(candidate)
    } else {
        None
    }
}

/// Query `nvidia-smi` for the installed NVIDIA adapters.
fn probe_nvidia_smi() -> Vec<NvidiaSmiEntry> {
    let Some(output) = run_nvidia_smi() else {
        return Vec::new();
    };

    output
        .lines()
        .filter_map(|line| {
            let line = line.trim();
            if line.is_empty() {
                return None;
            }
            let mut fields = line.split(',');
            let name = fields.next()?.trim().to_string();
            if name.is_empty() {
                return None;
            }
            let memory = fields.next().and_then(parse_memory_mib);
            let driver = fields
                .next()
                .map(|d| d.trim().to_string())
                .filter(|d| !d.is_empty());
            Some(NvidiaSmiEntry {
                name,
                memory_mib: memory,
                driver_version: driver,
            })
        })
        .collect()
}

/// Run `nvidia-smi` and return its standard output.
fn run_nvidia_smi() -> Option<String> {
    let output = Command::new("nvidia-smi")
        .args([
            "--query-gpu=name,memory.total,driver_version",
            "--format=csv,noheader",
        ])
        // A console application must not open a window when the desktop
        // shell asks it for the hardware inventory.
        .hide_console()
        .output()
        .ok()?;

    if !output.status.success() {
        return None;
    }

    let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if text.is_empty() {
        None
    } else {
        Some(text)
    }
}

/// Parse the `memory.total` column, which looks like `24564 MiB`.
fn parse_memory_mib(field: &str) -> Option<u64> {
    let digits: String = field
        .trim()
        .chars()
        .take_while(|c| c.is_ascii_digit())
        .collect();
    if digits.is_empty() {
        return None;
    }
    digits.parse::<u64>().ok()
}

/// Merge the `nvidia-smi` inventory into the adapters found by the OS.
///
/// `nvidia-smi` is authoritative for NVIDIA cards, so its VRAM and driver
/// version win. Adapters that the OS inventory missed are appended.
fn merge_nvidia_smi(adapters: &mut Vec<Adapter>, entries: &[NvidiaSmiEntry]) {
    if entries.is_empty() {
        return;
    }

    let mut claimed = vec![false; entries.len()];
    let nvidia_indices: Vec<usize> = adapters
        .iter()
        .enumerate()
        .filter(|(_, adapter)| adapter.vendor == GpuVendor::Nvidia)
        .map(|(index, _)| index)
        .collect();

    for (ordinal, index) in nvidia_indices.iter().copied().enumerate() {
        let gpu_name = normalize_name(&adapters[index].name);
        let mut chosen: Option<usize> = None;

        for (position, entry) in entries.iter().enumerate() {
            if claimed[position] {
                continue;
            }
            if normalize_name(&entry.name) == gpu_name {
                chosen = Some(position);
                break;
            }
        }

        if chosen.is_none() {
            for (position, entry) in entries.iter().enumerate() {
                if claimed[position] {
                    continue;
                }
                let candidate = normalize_name(&entry.name);
                if !gpu_name.is_empty()
                    && (candidate.contains(&gpu_name) || gpu_name.contains(&candidate))
                {
                    chosen = Some(position);
                    break;
                }
            }
        }

        if chosen.is_none() && ordinal < entries.len() && !claimed[ordinal] {
            chosen = Some(ordinal);
        }

        let Some(position) = chosen else { continue };
        claimed[position] = true;
        let entry = &entries[position];

        if let Some(mib) = entry.memory_mib {
            adapters[index].vram_bytes = mib.saturating_mul(1024 * 1024);
        }
        if let Some(driver) = &entry.driver_version {
            adapters[index].driver_version = Some(driver.clone());
        }
    }

    for (position, entry) in entries.iter().enumerate() {
        if claimed[position] {
            continue;
        }
        adapters.push(Adapter {
            name: entry.name.clone(),
            vendor: GpuVendor::Nvidia,
            vram_bytes: entry
                .memory_mib
                .map(|mib| mib.saturating_mul(1024 * 1024))
                .unwrap_or(MIN_VRAM_BYTES),
            backend: GpuBackend::Cuda,
            driver_version: entry.driver_version.clone(),
        });
    }
}

/// Normalize an adapter name so that WMI and `nvidia-smi` spellings match.
fn normalize_name(name: &str) -> String {
    name.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_uppercase())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vendor_is_parsed_from_the_adapter_name() {
        assert_eq!(
            vendor_from_name("Intel(R) Arc(TM) A380 Graphics"),
            GpuVendor::Intel
        );
        assert_eq!(
            vendor_from_name("NVIDIA GeForce RTX 4090"),
            GpuVendor::Nvidia
        );
        assert_eq!(vendor_from_name("AMD Radeon RX 7900 XTX"), GpuVendor::Amd);
        assert_eq!(
            vendor_from_name("Microsoft Basic Display Adapter"),
            GpuVendor::Other
        );
    }

    #[test]
    fn adapter_ram_is_corrected_for_known_cards() {
        let (bytes, source) = resolve_vram("Intel(R) Arc(TM) A380 Graphics", Some(4 * GIB));
        assert_eq!(bytes, 6 * GIB);
        assert_eq!(source, VramSource::Known);

        let (bytes, source) = resolve_vram("NVIDIA GeForce RTX 4090", Some(4 * GIB));
        assert_eq!(bytes, 24 * GIB);
        assert_eq!(source, VramSource::Known);

        let (bytes, source) = resolve_vram("NVIDIA GeForce RTX 3060", Some(4 * GIB));
        assert_eq!(bytes, 12 * GIB);
        assert_eq!(source, VramSource::Known);

        let (bytes, source) = resolve_vram("NVIDIA GeForce RTX 3060 Ti", Some(4 * GIB));
        assert_eq!(bytes, 8 * GIB);
        assert_eq!(source, VramSource::Known);
    }

    #[test]
    fn unknown_cards_fall_back_to_adapter_ram_clamped_to_one_gibibyte() {
        let (bytes, source) = resolve_vram("Mystery Adapter 9000", Some(512 * 1024 * 1024));
        assert_eq!(bytes, GIB);
        assert_eq!(source, VramSource::AdapterRam);

        let (bytes, source) = resolve_vram("Mystery Adapter 9000", None);
        assert_eq!(bytes, GIB);
        assert_eq!(source, VramSource::AdapterRam);
    }

    #[test]
    fn advertised_capacity_in_the_name_wins() {
        let (bytes, source) = resolve_vram("Intel(R) Arc(TM) A770 16GB", Some(4 * GIB));
        assert_eq!(bytes, 16 * GIB);
        assert_eq!(source, VramSource::Known);
    }

    #[test]
    fn backends_follow_the_vendor() {
        assert_eq!(
            backend_for("NVIDIA GeForce RTX 4090", GpuVendor::Nvidia),
            GpuBackend::Cuda
        );
        assert_eq!(
            backend_for("Intel(R) Arc(TM) A380 Graphics", GpuVendor::Intel),
            GpuBackend::Vulkan
        );
        assert_eq!(
            backend_for("AMD Radeon RX 7900 XTX", GpuVendor::Amd),
            GpuBackend::Vulkan
        );
        assert_eq!(
            backend_for("Intel(R) UHD Graphics 770", GpuVendor::Intel),
            GpuBackend::DirectX12
        );
    }

    #[test]
    fn discrete_accelerators_are_recognised() {
        assert!(is_discrete_accelerator(
            "Intel(R) Arc(TM) A380 Graphics",
            GpuVendor::Intel
        ));
        assert!(is_discrete_accelerator(
            "NVIDIA GeForce RTX 4090",
            GpuVendor::Nvidia
        ));
        assert!(is_discrete_accelerator(
            "AMD Radeon RX 7900 XTX",
            GpuVendor::Amd
        ));
        assert!(!is_discrete_accelerator(
            "Intel(R) UHD Graphics 770",
            GpuVendor::Intel
        ));
        assert!(!is_discrete_accelerator(
            "AMD Radeon(TM) Graphics",
            GpuVendor::Amd
        ));
    }

    #[test]
    fn arc_a380_is_recognised() {
        assert!(is_arc_a380("Intel(R) Arc(TM) A380 Graphics"));
        assert!(!is_arc_a380("Intel(R) Arc(TM) A770 Graphics"));
    }

    #[test]
    fn json_payload_is_read_as_object_or_array() {
        let single = serde_json::json!({
            "Name": "Intel(R) Arc(TM) A380 Graphics",
            "AdapterRAM": 4293918720u64,
            "DriverVersion": "31.0.101.5186"
        });
        let entries = video_controller_entries(&single);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].adapter_ram, Some(4293918720));
        assert_eq!(entries[0].driver_version.as_deref(), Some("31.0.101.5186"));

        let many = serde_json::json!([
            { "Name": "First", "AdapterRAM": 1073741824u64 },
            { "Name": "Second", "AdapterRAM": 2147483648u64 }
        ]);
        assert_eq!(video_controller_entries(&many).len(), 2);
    }

    #[test]
    fn nvidia_smi_memory_is_parsed() {
        assert_eq!(parse_memory_mib("24564 MiB"), Some(24564));
        assert_eq!(parse_memory_mib(" 8192 MiB "), Some(8192));
        assert_eq!(parse_memory_mib("N/A"), None);
    }

    #[test]
    fn nvidia_smi_wins_over_the_wmi_inventory() {
        let mut adapters = vec![Adapter {
            name: "NVIDIA GeForce RTX 4090".to_string(),
            vendor: GpuVendor::Nvidia,
            vram_bytes: 4 * GIB,
            backend: GpuBackend::Cuda,
            driver_version: None,
        }];
        let entries = vec![NvidiaSmiEntry {
            name: "NVIDIA GeForce RTX 4090".to_string(),
            memory_mib: Some(24564),
            driver_version: Some("551.23".to_string()),
        }];

        merge_nvidia_smi(&mut adapters, &entries);

        assert_eq!(adapters.len(), 1);
        assert_eq!(adapters[0].vram_bytes, 24564 * 1024 * 1024);
        assert_eq!(adapters[0].driver_version.as_deref(), Some("551.23"));
    }

    #[test]
    fn nvidia_smi_only_adapters_are_appended() {
        let mut adapters: Vec<Adapter> = Vec::new();
        let entries = vec![NvidiaSmiEntry {
            name: "NVIDIA GeForce RTX 4070".to_string(),
            memory_mib: Some(12282),
            driver_version: Some("550.54".to_string()),
        }];

        merge_nvidia_smi(&mut adapters, &entries);

        assert_eq!(adapters.len(), 1);
        assert_eq!(adapters[0].vendor, GpuVendor::Nvidia);
        assert_eq!(adapters[0].vram_bytes, 12282 * 1024 * 1024);
    }
}
