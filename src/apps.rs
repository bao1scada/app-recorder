use std::collections::{HashMap, HashSet};
use std::path::Path;
use windows::core::{Interface, PWSTR};
use windows::Win32::Foundation::{BOOL, CloseHandle, HWND, LPARAM};
use windows::Win32::Media::Audio::{
    AudioSessionStateActive, eConsole, eRender, IAudioSessionControl2, IAudioSessionManager2,
    IMMDeviceEnumerator, MMDeviceEnumerator,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED,
};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId, IsWindowVisible,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppEntry {
    pub pid: u32,
    pub exe_name: String,
    pub window_title: String,
    pub is_playing_audio: bool,
}

impl AppEntry {
    pub fn display_name(&self) -> String {
        let exe_stem = self
            .exe_name
            .strip_suffix(".exe")
            .or_else(|| self.exe_name.strip_suffix(".EXE"))
            .unwrap_or(&self.exe_name);
        if self.window_title.is_empty() {
            exe_stem.to_string()
        } else {
            format!("{} — {}", exe_stem, truncate_chars(&self.window_title, 42))
        }
    }

    pub fn file_label(&self) -> String {
        if !self.exe_name.is_empty() {
            self.exe_name.clone()
        } else if !self.window_title.is_empty() {
            self.window_title.clone()
        } else {
            format!("PID_{}", self.pid)
        }
    }
}

fn truncate_chars(s: &str, max_chars: usize) -> String {
    let mut chars = s.chars();
    let collected: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{}…", collected.trim_end())
    } else {
        collected
    }
}

fn get_process_exe_name(pid: u32) -> Option<String> {
    if pid == 0 {
        return None;
    }
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = vec![0u16; 1024];
        let mut size = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut size,
        );
        let _ = CloseHandle(handle);
        if ok.is_ok() && size > 0 {
            let full_path = String::from_utf16_lossy(&buf[..size as usize]);
            Path::new(&full_path)
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
        } else {
            None
        }
    }
}

/// Collect PIDs and lowercase exe names that currently have an active render audio session.
fn active_audio_processes() -> (HashSet<u32>, HashSet<String>) {
    let mut active_pids = HashSet::new();
    let mut active_exes = HashSet::new();

    unsafe {
        let hr = CoInitializeEx(None, COINIT_MULTITHREADED);
        let should_uninit = hr.is_ok();

        let result: windows::core::Result<()> = (|| {
            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let device = enumerator.GetDefaultAudioEndpoint(eRender, eConsole)?;
            let manager: IAudioSessionManager2 = device.Activate(CLSCTX_ALL, None)?;
            let sessions = manager.GetSessionEnumerator()?;
            let count = sessions.GetCount()?;

            for i in 0..count {
                if let Ok(ctrl) = sessions.GetSession(i) {
                    if let Ok(state) = ctrl.GetState() {
                        if state == AudioSessionStateActive {
                            if let Ok(ctrl2) = ctrl.cast::<IAudioSessionControl2>() {
                                if let Ok(pid) = ctrl2.GetProcessId() {
                                    if pid != 0 {
                                        active_pids.insert(pid);
                                        if let Some(exe) = get_process_exe_name(pid) {
                                            active_exes.insert(exe.to_lowercase());
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            Ok(())
        })();

        let _ = result;
        if should_uninit {
            CoUninitialize();
        }
    }

    (active_pids, active_exes)
}

struct WindowEnumState {
    self_pid: u32,
    windows: Vec<(u32, String)>,
}

unsafe extern "system" fn enum_windows_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
    if !IsWindowVisible(hwnd).as_bool() {
        return BOOL(1);
    }

    let len = GetWindowTextLengthW(hwnd);
    if len <= 0 {
        return BOOL(1);
    }

    let mut pid: u32 = 0;
    GetWindowThreadProcessId(hwnd, Some(&mut pid));
    if pid == 0 {
        return BOOL(1);
    }

    let state = &mut *(lparam.0 as *mut WindowEnumState);
    if pid == state.self_pid {
        return BOOL(1);
    }

    let mut buf = vec![0u16; (len + 1) as usize];
    let copied = GetWindowTextW(hwnd, &mut buf);
    if copied <= 0 {
        return BOOL(1);
    }

    let title = String::from_utf16_lossy(&buf[..copied as usize]).trim().to_string();
    if title.is_empty() {
        return BOOL(1);
    }

    // Skip common invisible shell host titles
    if matches!(
        title.as_str(),
        "Program Manager" | "Windows Input Experience" | "Default IME" | "MSCTFIME UI"
    ) {
        return BOOL(1);
    }

    state.windows.push((pid, title));
    BOOL(1)
}

/// Enumerate open windowed applications and active background audio apps.
pub fn list_apps() -> Vec<AppEntry> {
    let self_pid = std::process::id();
    let (active_pids, active_exes) = active_audio_processes();

    let mut state = WindowEnumState {
        self_pid,
        windows: Vec::new(),
    };

    unsafe {
        let _ = EnumWindows(
            Some(enum_windows_proc),
            LPARAM(&mut state as *mut WindowEnumState as isize),
        );
    }

    let mut by_exe: HashMap<String, AppEntry> = HashMap::new();

    for (pid, title) in state.windows {
        let Some(exe_name) = get_process_exe_name(pid) else {
            continue;
        };
        let key = exe_name.to_lowercase();

        // Skip common OS background hosts with dummy visible windows
        if matches!(
            key.as_str(),
            "textinputhost.exe" | "applicationframehost.exe" | "shellexperiencehost.exe"
        ) {
            continue;
        }

        let is_playing = active_pids.contains(&pid) || active_exes.contains(&key);

        by_exe.entry(key).or_insert(AppEntry {
            pid,
            exe_name,
            window_title: title,
            is_playing_audio: is_playing,
        });
    }

    // Include active audio-session processes that don't have a visible top-level window
    for pid in active_pids {
        if pid == self_pid {
            continue;
        }
        let Some(exe_name) = get_process_exe_name(pid) else {
            continue;
        };
        let key = exe_name.to_lowercase();
        if key == "audiodg.exe" {
            continue;
        }
        by_exe.entry(key).or_insert(AppEntry {
            pid,
            exe_name,
            window_title: "Chạy nền".to_string(),
            is_playing_audio: true,
        });
    }

    let mut apps: Vec<AppEntry> = by_exe.into_values().collect();
    apps.sort_by(|a, b| {
        b.is_playing_audio
            .cmp(&a.is_playing_audio)
            .then_with(|| {
                a.exe_name
                    .to_lowercase()
                    .cmp(&b.exe_name.to_lowercase())
            })
    });

    apps
}
