use chrono::Local;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum OutputFormat {
    #[default]
    Mp3,
    Wav,
}

impl OutputFormat {
    pub fn extension(&self) -> &'static str {
        match self {
            OutputFormat::Mp3 => "mp3",
            OutputFormat::Wav => "wav",
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            OutputFormat::Mp3 => "MP3 (192 kbps)",
            OutputFormat::Wav => "WAV (Không nén)",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    pub output_dir: PathBuf,
    pub format: OutputFormat,
    pub include_mic: bool,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            output_dir: default_output_dir(),
            format: OutputFormat::Mp3,
            include_mic: false,
        }
    }
}

pub fn default_output_dir() -> PathBuf {
    if let Ok(profile) = std::env::var("USERPROFILE") {
        PathBuf::from(profile).join("Music").join("AppRecorder")
    } else {
        PathBuf::from("AppRecorder")
    }
}

pub fn config_path() -> PathBuf {
    if let Ok(appdata) = std::env::var("APPDATA") {
        PathBuf::from(appdata).join("AppRecorder").join("config.json")
    } else {
        PathBuf::from("config.json")
    }
}

impl AppConfig {
    pub fn load() -> Self {
        let path = config_path();
        if let Ok(content) = fs::read_to_string(&path) {
            if let Ok(cfg) = serde_json::from_str::<AppConfig>(&content) {
                return cfg;
            }
        }
        Self::default()
    }

    pub fn save(&self) {
        let path = config_path();
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = fs::write(&path, json);
        }
    }
}

/// Remove or replace characters forbidden in Windows file names and trim whitespace/dots.
pub fn sanitize_filename(name: &str) -> String {
    let mut cleaned: String = name
        .chars()
        .map(|c| match c {
            '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();

    // Collapse repeated spaces and underscores gently
    cleaned = cleaned.trim().trim_matches('.').trim().to_string();

    // Limit length so paths stay manageable
    if cleaned.chars().count() > 60 {
        cleaned = cleaned.chars().take(60).collect::<String>().trim().to_string();
    }

    if cleaned.is_empty() {
        "Recording".to_string()
    } else {
        cleaned
    }
}

/// Strip `.exe` suffix for cleaner output file names.
pub fn clean_source_label(label: &str) -> String {
    let trimmed = label.trim();
    let bytes = trimmed.as_bytes();
    if bytes.len() > 4 && bytes[bytes.len() - 4..].eq_ignore_ascii_case(b".exe") {
        sanitize_filename(&trimmed[..trimmed.len() - 4])
    } else {
        sanitize_filename(trimmed)
    }
}

pub fn generate_output_path(dir: &Path, source_label: &str, format: OutputFormat) -> PathBuf {
    let stamp = Local::now().format("%Y-%m-%d_%H-%M-%S");
    let base = clean_source_label(source_label);
    let filename = format!("{}_{}.{}", base, stamp, format.extension());
    dir.join(filename)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_strips_forbidden_chars() {
        assert_eq!(sanitize_filename("a/b\\c:d*e?f\"g<h>i|j"), "a_b_c_d_e_f_g_h_i_j");
        assert_eq!(sanitize_filename("  ...  "), "Recording");
        assert_eq!(sanitize_filename("   Spotify   "), "Spotify");
    }

    #[test]
    fn clean_source_label_removes_exe() {
        assert_eq!(clean_source_label("chrome.exe"), "chrome");
        assert_eq!(clean_source_label("Discord.EXE"), "Discord");
        assert_eq!(clean_source_label("Toàn bộ hệ thống"), "Toàn bộ hệ thống");
    }

    #[test]
    fn generate_output_path_format() {
        let dir = Path::new(r"C:\Music\AppRecorder");
        let p = generate_output_path(dir, "spotify.exe", OutputFormat::Mp3);
        let name = p.file_name().unwrap().to_string_lossy();
        assert!(name.starts_with("spotify_"));
        assert!(name.ends_with(".mp3"));
        assert_eq!(p.parent().unwrap(), dir);

        let p_wav = generate_output_path(dir, "Game: Test?", OutputFormat::Wav);
        let name_wav = p_wav.file_name().unwrap().to_string_lossy();
        assert!(name_wav.starts_with("Game_ Test__"));
        assert!(name_wav.ends_with(".wav"));
    }
}
