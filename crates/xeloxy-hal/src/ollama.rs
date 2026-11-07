//! Evidence about the local Ollama runtime.
//!
//! The HAL does not guess whether a model ran on the graphics adapter. It
//! reads what the runtime itself reported:
//!
//! * the server log line `inference compute ... library=Vulkan ...`, which
//!   names the device the runtime discovered and the VRAM it could see,
//! * the `ollama ps` table, which names the processor that carried a loaded
//!   model.
//!
//! Both are read-only. Nothing here starts, stops or reconfigures Ollama.

use std::path::PathBuf;
use std::process::Command;

use serde::{Deserialize, Serialize};
use xeloxy_core::HideConsole;

use crate::backend::{ExercisedBackend, InferenceBackend};

/// One `inference compute` record from the Ollama server log.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InferenceCompute {
    /// The compute library the runtime selected, e.g. `Vulkan`.
    pub library: String,
    /// The device name inside that library, e.g. `Vulkan0`.
    pub device_name: Option<String>,
    /// The adapter description, e.g. `Intel(R) Arc(TM) A380 Graphics`.
    pub description: Option<String>,
    /// `discrete` or `integrated`.
    pub device_type: Option<String>,
    /// Total VRAM the runtime saw, in megabytes.
    pub total_vram_mb: Option<u32>,
    /// VRAM the runtime saw as free, in megabytes.
    pub available_vram_mb: Option<u32>,
}

/// One row of the `ollama ps` table.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LoadedModel {
    /// Model name as Ollama knows it.
    pub name: String,
    /// Size of the loaded model, in megabytes.
    pub size_mb: Option<u32>,
    /// The processor column, e.g. `100% GPU` or `100% CPU`.
    pub processor: Option<String>,
    /// Context length in tokens.
    pub context: Option<u32>,
    /// The runner that carried the model, e.g. `llamacpp`.
    pub runner: Option<String>,
}

impl LoadedModel {
    /// True when the model was carried by the graphics adapter.
    pub fn ran_on_gpu(&self) -> bool {
        self.processor
            .as_deref()
            .map(|processor| processor.to_ascii_uppercase().contains("GPU"))
            .unwrap_or(false)
    }
}

/// The directories the Ollama desktop app writes its logs to.
fn log_directories() -> Vec<PathBuf> {
    let mut directories = Vec::new();

    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        directories.push(PathBuf::from(local).join("Ollama"));
    }
    if let Ok(roaming) = std::env::var("APPDATA") {
        directories.push(PathBuf::from(roaming).join("Ollama"));
    }
    if let Ok(program_data) = std::env::var("ProgramData") {
        directories.push(PathBuf::from(program_data).join("Ollama"));
    }
    if let Ok(profile) = std::env::var("USERPROFILE") {
        directories.push(PathBuf::from(profile).join(".ollama"));
    }

    directories
}

/// The newest Ollama server log on the machine, if there is one.
pub fn newest_server_log() -> Option<PathBuf> {
    let mut newest: Option<(std::time::SystemTime, PathBuf)> = None;

    for directory in log_directories() {
        let Ok(entries) = std::fs::read_dir(&directory) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("");
            if !name.starts_with("server") || !name.ends_with(".log") {
                continue;
            }
            let Ok(modified) = entry.metadata().and_then(|meta| meta.modified()) else {
                continue;
            };
            let replace = match &newest {
                Some((current, _)) => modified > *current,
                None => true,
            };
            if replace {
                newest = Some((modified, path));
            }
        }
    }

    newest.map(|(_, path)| path)
}

/// Read the newest Ollama server log, tolerating bytes that are not UTF-8.
///
/// Ollama writes model-loader output into this file, and some of that
/// output is not valid UTF-8. A strict read loses the whole log — and
/// with it the only evidence that a runtime ever did work — over a few
/// stray bytes. Replacement characters keep the parseable lines intact.
pub fn read_server_log() -> Option<String> {
    let path = newest_server_log()?;
    let bytes = std::fs::read(path).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// Parse every `inference compute` record out of an Ollama server log.
pub fn parse_inference_compute(log: &str) -> Vec<InferenceCompute> {
    log.lines()
        .filter(|line| line.contains("inference compute"))
        .filter_map(parse_inference_compute_line)
        .collect()
}

/// Parse one `inference compute` log line.
fn parse_inference_compute_line(line: &str) -> Option<InferenceCompute> {
    let fields = parse_log_fields(line);
    let library = fields
        .iter()
        .find(|(key, _)| key == "library")
        .map(|(_, value)| value.clone())?;
    if library.trim().is_empty() {
        return None;
    }

    let device_name = fields
        .iter()
        .find(|(key, _)| key == "name")
        .map(|(_, value)| value.clone());
    let description = fields
        .iter()
        .find(|(key, _)| key == "description")
        .map(|(_, value)| value.clone());
    let device_type = fields
        .iter()
        .find(|(key, _)| key == "type")
        .map(|(_, value)| value.clone());
    let total_vram_mb = fields
        .iter()
        .find(|(key, _)| key == "total")
        .and_then(|(_, value)| parse_vram_mb(value));
    let available_vram_mb = fields
        .iter()
        .find(|(key, _)| key == "available")
        .and_then(|(_, value)| parse_vram_mb(value));

    Some(InferenceCompute {
        library,
        device_name,
        description,
        device_type,
        total_vram_mb,
        available_vram_mb,
    })
}

/// Split a log line into `key=value` pairs.
///
/// Values may be quoted, and a quoted value may contain spaces and
/// parentheses, which is why the scanner cannot simply split on whitespace.
fn parse_log_fields(line: &str) -> Vec<(String, String)> {
    let mut fields = Vec::new();
    let bytes: Vec<char> = line.chars().collect();
    let mut index = 0usize;

    while index < bytes.len() {
        // Find the start of a key.
        while index < bytes.len() && (bytes[index].is_whitespace() || bytes[index] == '"') {
            index += 1;
        }
        let key_start = index;
        while index < bytes.len() && bytes[index] != '=' && !bytes[index].is_whitespace() {
            index += 1;
        }
        if index >= bytes.len() || bytes[index] != '=' {
            // Not a key/value pair; skip to the next space.
            while index < bytes.len() && !bytes[index].is_whitespace() {
                index += 1;
            }
            continue;
        }
        let key: String = bytes[key_start..index].iter().collect();
        index += 1; // consume '='

        let value = if index < bytes.len() && bytes[index] == '"' {
            index += 1;
            let value_start = index;
            while index < bytes.len() && bytes[index] != '"' {
                index += 1;
            }
            let value: String = bytes[value_start..index].iter().collect();
            index += 1; // consume the closing quote
            value
        } else {
            let value_start = index;
            while index < bytes.len() && !bytes[index].is_whitespace() {
                index += 1;
            }
            bytes[value_start..index].iter().collect()
        };

        if !key.is_empty() {
            fields.push((key, value));
        }
    }

    fields
}

/// Read a VRAM figure such as `5.9 GiB` into megabytes.
pub fn parse_vram_mb(text: &str) -> Option<u32> {
    let trimmed = text.trim();
    let (number, unit) = trimmed.split_once(' ')?;
    let value: f64 = number.parse().ok()?;
    let megabytes = match unit.trim().to_ascii_lowercase().as_str() {
        "gib" | "gb" => value * 1024.0,
        "mib" | "mb" => value,
        "kib" | "kb" => value / 1024.0,
        _ => return None,
    };
    if !megabytes.is_finite() || megabytes < 0.0 {
        return None;
    }
    Some(megabytes.round() as u32)
}

/// Parse the `ollama ps` table.
pub fn parse_ps_output(output: &str) -> Vec<LoadedModel> {
    let mut rows = Vec::new();

    for line in output.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let upper = trimmed.to_ascii_uppercase();
        if upper.starts_with("NAME") && upper.contains("PROCESSOR") {
            continue;
        }

        // The table is separated by runs of spaces, so split on two or more.
        let fields: Vec<&str> = split_on_runs(trimmed);
        if fields.len() < 2 {
            continue;
        }

        let name = fields[0].to_string();
        let processor = fields
            .iter()
            .find(|field| {
                field.to_ascii_uppercase().contains("GPU")
                    || field.to_ascii_uppercase().contains("CPU")
            })
            .map(|field| field.to_string());
        let size_mb = fields
            .iter()
            .find(|field| {
                field.to_ascii_uppercase().contains("GB")
                    || field.to_ascii_uppercase().contains("MB")
            })
            .and_then(|field| parse_size_mb(field));
        let context = fields
            .iter()
            .find(|field| field.chars().all(|c| c.is_ascii_digit()))
            .and_then(|field| field.parse::<u32>().ok());
        let runner = fields
            .iter()
            .find(|field| field.to_ascii_lowercase().contains("llamacpp"))
            .map(|field| field.to_string());

        rows.push(LoadedModel {
            name,
            size_mb,
            processor,
            context,
            runner,
        });
    }

    rows
}

/// Split a table row on runs of two or more spaces.
fn split_on_runs(line: &str) -> Vec<&str> {
    let mut fields = Vec::new();
    let mut start = 0usize;
    let bytes = line.as_bytes();
    let mut index = 0usize;

    while index < bytes.len() {
        if bytes[index] == b' ' {
            let run_start = index;
            while index < bytes.len() && bytes[index] == b' ' {
                index += 1;
            }
            if index - run_start >= 2 && run_start > start {
                fields.push(&line[start..run_start]);
                start = index;
            }
        } else {
            index += 1;
        }
    }
    if start < line.len() {
        fields.push(&line[start..]);
    }

    fields
}

/// Read a size such as `2.1 GB` into megabytes.
fn parse_size_mb(text: &str) -> Option<u32> {
    let trimmed = text.trim();
    let (number, unit) = trimmed.split_once(' ')?;
    let value: f64 = number.parse().ok()?;
    let megabytes = match unit.trim().to_ascii_lowercase().as_str() {
        "gb" => value * 1024.0,
        "mb" => value,
        _ => return None,
    };
    if !megabytes.is_finite() || megabytes < 0.0 {
        return None;
    }
    Some(megabytes.round() as u32)
}

/// Locate the Ollama executable.
pub fn ollama_executable() -> Option<PathBuf> {
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        let candidate = PathBuf::from(local)
            .join("Programs")
            .join("Ollama")
            .join("ollama.exe");
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    if let Ok(program_files) = std::env::var("ProgramFiles") {
        let candidate = PathBuf::from(program_files)
            .join("Ollama")
            .join("ollama.exe");
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

/// Run `ollama ps` and return the table it printed.
pub fn read_loaded_models() -> Option<Vec<LoadedModel>> {
    let executable = ollama_executable()?;
    let output = Command::new(executable)
        .arg("ps")
        // The desktop shell asks for this while it is drawing, so the
        // console must stay out of sight.
        .hide_console()
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout).to_string();
    Some(parse_ps_output(&text))
}

/// Find the backend that was actually exercised.
///
/// The server log is the primary evidence because it names the device and
/// the VRAM the runtime saw. The `ollama ps` table is the confirmation that
/// a model really ran on it.
pub fn detect_exercised_backend() -> Option<ExercisedBackend> {
    let log = read_server_log()?;
    let records = parse_inference_compute(&log);
    let record = records.last()?;

    let backend = match record.library.to_ascii_lowercase().as_str() {
        "vulkan" => InferenceBackend::LlamaCppVulkan,
        "cuda" => InferenceBackend::LlamaCppCuda,
        "rocm" => InferenceBackend::LlamaCppRocm,
        "cpu" => InferenceBackend::LlamaCpu,
        _ => InferenceBackend::Unknown,
    };

    let mut evidence = format!(
        "Ollama server log: inference compute library={}",
        record.library
    );
    if let Some(description) = &record.description {
        evidence.push_str(&format!(" description=\"{description}\""));
    }
    if let Some(total) = record.total_vram_mb {
        evidence.push_str(&format!(" total={total} MiB"));
    }

    // A loaded model on the GPU is the proof that the path works.
    if let Some(models) = read_loaded_models() {
        if let Some(gpu_model) = models.iter().find(|model| model.ran_on_gpu()) {
            evidence.push_str(&format!(
                "; `ollama ps` shows {} on {}",
                gpu_model.name,
                gpu_model.processor.as_deref().unwrap_or("GPU")
            ));
        }
    }

    Some(ExercisedBackend {
        backend,
        evidence,
        reported_total_vram_mb: record.total_vram_mb,
        reported_available_vram_mb: record.available_vram_mb,
        device_name: record.device_name.clone(),
    })
}

/// The Vulkan device index that belongs to the exercised adapter.
///
/// The runtime names its devices `Vulkan0`, `Vulkan1` and so on, so the
/// index can be read off the device name. `None` means the index is not
/// known, and the caller must not guess one.
pub fn vulkan_device_index(exercised: &ExercisedBackend) -> Option<u32> {
    let name = exercised.device_name.as_deref()?;
    let digits: String = name
        .chars()
        .rev()
        .take_while(|c| c.is_ascii_digit())
        .collect();
    if digits.is_empty() {
        return None;
    }
    digits.chars().rev().collect::<String>().parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    const REAL_LINE: &str = "time=2026-11-04T21:13:50.020+06:00 level=INFO source=types.go:32 msg=\"inference compute\" id=0 filter_id=0 library=Vulkan compute=0.0 name=Vulkan0 description=\"Intel(R) Arc(TM) A380 Graphics\" libdirs=ollama,vulkan driver=0.0 pci_id=\"\" type=discrete total=\"5.9 GiB\" available=\"5.2 GiB\"";

    #[test]
    fn the_inference_compute_line_is_parsed() {
        let records = parse_inference_compute(REAL_LINE);
        assert_eq!(records.len(), 1);

        let record = &records[0];
        assert_eq!(record.library, "Vulkan");
        assert_eq!(record.device_name.as_deref(), Some("Vulkan0"));
        assert_eq!(
            record.description.as_deref(),
            Some("Intel(R) Arc(TM) A380 Graphics")
        );
        assert_eq!(record.device_type.as_deref(), Some("discrete"));
        assert_eq!(record.total_vram_mb, Some(6042));
        assert_eq!(record.available_vram_mb, Some(5325));
    }

    #[test]
    fn a_log_without_the_line_yields_nothing() {
        assert!(parse_inference_compute("time=... msg=\"server config\"").is_empty());
    }

    #[test]
    fn a_log_with_bytes_that_are_not_utf8_still_yields_its_records() {
        // Ollama appends raw loader output that is not always valid UTF-8.
        // The read must survive it, or the exercised backend is lost.
        let mut bytes = REAL_LINE.as_bytes().to_vec();
        bytes.push(0xFF);
        bytes.extend_from_slice(b"\ntrailer \xC3 garbage");

        let text = String::from_utf8_lossy(&bytes);
        let records = parse_inference_compute(&text);
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].library, "Vulkan");
        assert_eq!(records[0].total_vram_mb, Some(6042));
    }

    #[test]
    fn vram_figures_are_read_in_megabytes() {
        assert_eq!(parse_vram_mb("5.9 GiB"), Some(6042));
        assert_eq!(parse_vram_mb("512 MiB"), Some(512));
        assert_eq!(parse_vram_mb("nonsense"), None);
    }

    #[test]
    fn the_ps_table_is_parsed() {
        let table = "NAME                ID              SIZE      PROCESSOR    CONTEXT    RUNNER      UNTIL\nqwen2.5-coder:3b    f72c60cabf62    2.1 GB    100% GPU     4096       llamacpp    29 minutes from now\n";
        let rows = parse_ps_output(table);

        assert_eq!(rows.len(), 1);
        let row = &rows[0];
        assert_eq!(row.name, "qwen2.5-coder:3b");
        assert_eq!(row.processor.as_deref(), Some("100% GPU"));
        assert_eq!(row.size_mb, Some(2150));
        assert_eq!(row.context, Some(4096));
        assert_eq!(row.runner.as_deref(), Some("llamacpp"));
        assert!(row.ran_on_gpu());
    }

    #[test]
    fn a_cpu_row_is_not_reported_as_gpu() {
        let table = "NAME            ID              SIZE      PROCESSOR    CONTEXT    RUNNER      UNTIL\nsome-model      abc123          1.2 GB    100% CPU     2048       llamacpp    4 minutes from now\n";
        let rows = parse_ps_output(table);

        assert_eq!(rows.len(), 1);
        assert!(!rows[0].ran_on_gpu());
    }

    #[test]
    fn the_vulkan_index_is_read_from_the_device_name() {
        let exercised = ExercisedBackend {
            backend: InferenceBackend::LlamaCppVulkan,
            evidence: "test".to_string(),
            reported_total_vram_mb: None,
            reported_available_vram_mb: None,
            device_name: Some("Vulkan1".to_string()),
        };

        assert_eq!(vulkan_device_index(&exercised), Some(1));
    }

    #[test]
    fn an_unknown_device_name_yields_no_index() {
        let exercised = ExercisedBackend {
            backend: InferenceBackend::LlamaCppVulkan,
            evidence: "test".to_string(),
            reported_total_vram_mb: None,
            reported_available_vram_mb: None,
            device_name: None,
        };

        assert_eq!(vulkan_device_index(&exercised), None);
    }

    #[test]
    fn the_log_directories_are_built_from_the_environment() {
        let directories = log_directories();
        assert!(!directories.is_empty());
        for directory in &directories {
            assert!(directory.is_absolute());
        }
    }
}
