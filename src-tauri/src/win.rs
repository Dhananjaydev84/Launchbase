//! Everything that talks to Windows directly: launching, gentle closing,
//! process lookup, icons and the Store app catalogue.

use std::collections::HashSet;
use std::ffi::c_void;
use std::os::windows::process::CommandExt;
use std::path::Path;

use base64::Engine;
use windows::core::{w, BOOL, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    DeleteObject, GetDC, GetDIBits, GetObjectW, ReleaseDC, BITMAP, BITMAPINFO, BITMAPINFOHEADER,
    BI_RGB, DIB_RGB_COLORS, HBITMAP, HGDIOBJ,
};
use windows::Win32::Storage::FileSystem::{
    GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_LOCAL_SERVER,
    COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE,
};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
    TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Threading::{
    GetProcessId, OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Shell::{
    ApplicationActivationManager, IApplicationActivationManager, IShellItemImageFactory,
    SHCreateItemFromParsingName, ShellExecuteExW, AO_NONE, SEE_MASK_NOCLOSEPROCESS,
    SHELLEXECUTEINFOW, SIIGBF_BIGGERSIZEOK, SIIGBF_ICONONLY,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumChildWindows, EnumWindows, GetClassNameW, GetWindow, GetWindowThreadProcessId,
    IsWindowVisible, PostMessageW, GW_OWNER, SW_SHOWNORMAL, WM_CLOSE,
};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

// ---------------------------------------------------------------- COM threads

/// Runs `f` on a fresh thread with COM initialised (single-threaded apartment),
/// which the shell APIs used here require.
pub fn run_sta<R: Send + 'static>(f: impl FnOnce() -> R + Send + 'static) -> R {
    std::thread::spawn(move || {
        let inited = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) }.is_ok();
        let result = f();
        if inited {
            unsafe { CoUninitialize() };
        }
        result
    })
    .join()
    .expect("COM worker thread panicked")
}

/// Async wrapper around [`run_sta`] so commands don't block the async runtime.
pub async fn sta<R: Send + 'static>(f: impl FnOnce() -> R + Send + 'static) -> R {
    tauri::async_runtime::spawn_blocking(move || run_sta(f))
        .await
        .expect("COM worker task failed")
}

// ------------------------------------------------------------------ launching

/// Opens an .exe the way Explorer does on double-click (UAC prompt included),
/// with the working folder set to the exe's own folder. Returns the PID if known.
pub fn launch_exe(path: &str) -> Result<Option<u32>, String> {
    let file = HSTRING::from(path);
    let dir = Path::new(path)
        .parent()
        .map(|p| HSTRING::from(p.to_string_lossy().as_ref()))
        .unwrap_or_default();

    let mut info = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS,
        lpVerb: w!("open"),
        lpFile: PCWSTR(file.as_ptr()),
        lpDirectory: PCWSTR(dir.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    unsafe { ShellExecuteExW(&mut info) }.map_err(|e| e.message().to_string())?;

    if info.hProcess.is_invalid() {
        return Ok(None);
    }
    let pid = unsafe { GetProcessId(info.hProcess) };
    unsafe {
        let _ = CloseHandle(info.hProcess);
    }
    Ok((pid != 0).then_some(pid))
}

/// Starts a Microsoft Store app by its AppUserModelID. Must run on a COM thread.
pub fn launch_store(aumid: &str) -> Result<u32, String> {
    unsafe {
        let manager: IApplicationActivationManager =
            CoCreateInstance(&ApplicationActivationManager, None, CLSCTX_LOCAL_SERVER)
                .map_err(|e| e.message().to_string())?;
        manager
            .ActivateApplication(&HSTRING::from(aumid), PCWSTR::null(), AO_NONE)
            .map_err(|e| e.message().to_string())
    }
}

// ------------------------------------------------------------------ processes

pub struct ProcessInfo {
    pub pid: u32,
    pub parent: u32,
    /// Full image path; `None` for processes we're not allowed to inspect.
    pub path: Option<String>,
}

pub fn processes() -> Vec<ProcessInfo> {
    let mut out = Vec::new();
    unsafe {
        let Ok(snapshot) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return out;
        };
        let mut entry = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        if Process32FirstW(snapshot, &mut entry).is_ok() {
            loop {
                out.push(ProcessInfo {
                    pid: entry.th32ProcessID,
                    parent: entry.th32ParentProcessID,
                    path: process_path(entry.th32ProcessID),
                });
                if Process32NextW(snapshot, &mut entry).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snapshot);
    }
    out
}

fn process_path(pid: u32) -> Option<String> {
    if pid == 0 {
        return None;
    }
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(handle, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len);
        let _ = CloseHandle(handle);
        ok.ok()?;
        Some(String::from_utf16_lossy(&buf[..len as usize]))
    }
}

// -------------------------------------------------------------------- closing

/// Windows that must never receive WM_CLOSE (taskbar, desktop), even if a
/// listed path happens to match explorer.exe.
const PROTECTED_CLASSES: &[&str] = &["Shell_TrayWnd", "Shell_SecondaryTrayWnd", "Progman", "WorkerW"];

struct EnumState<'a> {
    pids: &'a HashSet<u32>,
    found: Vec<HWND>,
}

/// Gently closes every visible top-level window owned by `pids`, exactly like
/// clicking its X button. Returns how many windows were asked to close.
pub fn close_windows(pids: &HashSet<u32>) -> usize {
    if pids.is_empty() {
        return 0;
    }
    let mut state = EnumState { pids, found: Vec::new() };
    unsafe {
        let _ = EnumWindows(Some(enum_top_level), LPARAM(&mut state as *mut _ as isize));
        for hwnd in &state.found {
            let _ = PostMessageW(Some(*hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }
    state.found.len()
}

unsafe extern "system" fn enum_top_level(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let state = &mut *(lparam.0 as *mut EnumState);
    if !IsWindowVisible(hwnd).as_bool() {
        return true.into();
    }
    // Owned windows (dialogs, tool windows) close along with their owner.
    if GetWindow(hwnd, GW_OWNER).is_ok_and(|owner| !owner.is_invalid()) {
        return true.into();
    }
    let class = class_name(hwnd);
    if PROTECTED_CLASSES.contains(&class.as_str()) {
        return true.into();
    }

    if state.pids.contains(&window_pid(hwnd)) {
        state.found.push(hwnd);
    } else if class == "ApplicationFrameWindow" {
        // Store (UWP) apps: the frame belongs to ApplicationFrameHost.exe and the
        // app's own window is a child of it, so look inside.
        let mut hit = (state.pids as *const HashSet<u32>, false);
        let _ = EnumChildWindows(Some(hwnd), Some(enum_child), LPARAM(&mut hit as *mut _ as isize));
        if hit.1 {
            state.found.push(hwnd);
        }
    }
    true.into()
}

unsafe extern "system" fn enum_child(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let hit = &mut *(lparam.0 as *mut (*const HashSet<u32>, bool));
    if (*hit.0).contains(&window_pid(hwnd)) {
        hit.1 = true;
        return false.into();
    }
    true.into()
}

unsafe fn window_pid(hwnd: HWND) -> u32 {
    let mut pid = 0u32;
    GetWindowThreadProcessId(hwnd, Some(&mut pid));
    pid
}

unsafe fn class_name(hwnd: HWND) -> String {
    let mut buf = [0u16; 256];
    let len = GetClassNameW(hwnd, &mut buf);
    String::from_utf16_lossy(&buf[..len.max(0) as usize])
}

// ---------------------------------------------------------------------- icons

/// Icon for a file path or a shell parsing name (e.g. `shell:AppsFolder\<AUMID>`)
/// as a PNG data URL. Must run on a COM thread.
pub fn icon_data_url(parsing_name: &str, size: i32) -> Option<String> {
    unsafe {
        let factory: IShellItemImageFactory =
            SHCreateItemFromParsingName(&HSTRING::from(parsing_name), None).ok()?;
        let bitmap = factory
            .GetImage(SIZE { cx: size, cy: size }, SIIGBF_ICONONLY | SIIGBF_BIGGERSIZEOK)
            .ok()?;
        let png = bitmap_to_png(bitmap);
        let _ = DeleteObject(HGDIOBJ(bitmap.0));
        let png = png?;
        Some(format!(
            "data:image/png;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(png)
        ))
    }
}

unsafe fn bitmap_to_png(bitmap: HBITMAP) -> Option<Vec<u8>> {
    let mut bm = BITMAP::default();
    let got = GetObjectW(
        HGDIOBJ(bitmap.0),
        std::mem::size_of::<BITMAP>() as i32,
        Some(&mut bm as *mut _ as *mut c_void),
    );
    if got == 0 || bm.bmWidth <= 0 || bm.bmHeight == 0 {
        return None;
    }
    let (width, height) = (bm.bmWidth, bm.bmHeight.abs());

    let mut info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height, // top-down rows
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut pixels = vec![0u8; (width * height * 4) as usize];
    let hdc = GetDC(None);
    let lines = GetDIBits(
        hdc,
        bitmap,
        0,
        height as u32,
        Some(pixels.as_mut_ptr() as *mut c_void),
        &mut info,
        DIB_RGB_COLORS,
    );
    ReleaseDC(None, hdc);
    if lines == 0 {
        return None;
    }

    // BGRA (premultiplied) -> RGBA (straight). Bitmaps without any alpha are opaque.
    let has_alpha = pixels.chunks_exact(4).any(|p| p[3] != 0);
    for p in pixels.chunks_exact_mut(4) {
        let (b, g, r, a) = (p[0], p[1], p[2], p[3]);
        if !has_alpha {
            p.copy_from_slice(&[r, g, b, 255]);
        } else if a == 0 {
            p.copy_from_slice(&[0, 0, 0, 0]);
        } else {
            let un = |c: u8| ((c as u32 * 255 + a as u32 / 2) / a as u32).min(255) as u8;
            p.copy_from_slice(&[un(r), un(g), un(b), a]);
        }
    }

    let mut out = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut out, width as u32, height as u32);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().ok()?;
        writer.write_image_data(&pixels).ok()?;
    }
    Some(out)
}

// ------------------------------------------------------------- names & store

/// The "File description" from an exe's version info, e.g. "Google Chrome".
pub fn exe_description(path: &str) -> Option<String> {
    unsafe {
        let file = HSTRING::from(path);
        let size = GetFileVersionInfoSizeW(&file, None);
        if size == 0 {
            return None;
        }
        let mut data = vec![0u8; size as usize];
        GetFileVersionInfoW(&file, None, size, data.as_mut_ptr() as *mut c_void).ok()?;

        let mut ptr: *mut c_void = std::ptr::null_mut();
        let mut len = 0u32;
        if !VerQueryValueW(data.as_ptr() as *const c_void, w!("\\VarFileInfo\\Translation"), &mut ptr, &mut len).as_bool()
            || len < 4
        {
            return None;
        }
        let lang = *(ptr as *const u16);
        let codepage = *(ptr as *const u16).add(1);
        let key = HSTRING::from(format!("\\StringFileInfo\\{lang:04x}{codepage:04x}\\FileDescription"));
        if !VerQueryValueW(data.as_ptr() as *const c_void, &key, &mut ptr, &mut len).as_bool() || len == 0 {
            return None;
        }
        let text = std::slice::from_raw_parts(ptr as *const u16, len as usize);
        let text = String::from_utf16_lossy(text).trim_end_matches('\0').trim().to_string();
        (!text.is_empty()).then_some(text)
    }
}

/// Installed Microsoft Store apps as (name, AppUserModelID), from the same
/// catalogue the Start menu uses.
pub fn store_apps() -> Result<Vec<(String, String)>, String> {
    let script = "[Console]::OutputEncoding=[Text.Encoding]::UTF8; \
                  Get-StartApps | Select-Object Name,AppID | ConvertTo-Json -Compress";
    let output = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("Could not list Store apps: {e}"))?;
    if !output.status.success() {
        return Err("Could not list Store apps.".into());
    }

    let json: serde_json::Value = serde_json::from_slice(&output.stdout)
        .map_err(|e| format!("Could not read the Store app list: {e}"))?;
    // ConvertTo-Json emits a bare object (not an array) when there is one result.
    let items = match json {
        serde_json::Value::Array(items) => items,
        other => vec![other],
    };

    let mut seen = HashSet::new();
    let mut apps: Vec<(String, String)> = items
        .iter()
        .filter_map(|item| {
            let name = item.get("Name")?.as_str()?.trim().to_string();
            let id = item.get("AppID")?.as_str()?.to_string();
            // Packaged apps look like "Family_publisher!AppId"; desktop shortcuts are paths.
            let packaged = id.contains('!') && !id.contains('\\') && !id.contains("://");
            (packaged && !name.is_empty() && seen.insert(id.to_lowercase())).then_some((name, id))
        })
        .collect();
    apps.sort_by_key(|(name, _)| name.to_lowercase());
    Ok(apps)
}

// ------------------------------------------------------------ path matching

/// Folders shared by many apps. When a listed exe sits directly in one of
/// these, only its exact path is matched, never its neighbours.
fn shared_folders() -> Vec<String> {
    let mut out = Vec::new();
    for var in ["ProgramFiles", "ProgramFiles(x86)", "ProgramData", "LOCALAPPDATA", "APPDATA", "USERPROFILE"] {
        if let Some(v) = std::env::var_os(var) {
            out.push(normalize(&v.to_string_lossy()));
        }
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        let local = normalize(&local.to_string_lossy());
        out.push(format!("{local}\\programs"));
        out.push(format!("{local}\\microsoft\\windowsapps"));
    }
    if let Some(home) = std::env::var_os("USERPROFILE") {
        let home = normalize(&home.to_string_lossy());
        for sub in ["desktop", "downloads", "documents"] {
            out.push(format!("{home}\\{sub}"));
        }
    }
    out
}

fn windows_dir() -> String {
    std::env::var_os("SystemRoot")
        .map(|v| normalize(&v.to_string_lossy()))
        .unwrap_or_else(|| "c:\\windows".into())
}

pub fn normalize(path: &str) -> String {
    path.trim_end_matches('\\').replace('/', "\\").to_lowercase()
}

/// Decides whether a running process belongs to a listed .exe: the exact same
/// file, or (launcher fallback) anything running from the exe's own folder.
pub struct ExeMatcher {
    exact: String,
    folder: Option<String>,
}

impl ExeMatcher {
    pub fn new(target: &str) -> Self {
        let exact = normalize(target);
        let folder = Path::new(&exact).parent().map(|p| p.to_string_lossy().into_owned());
        let windir = windows_dir();
        let folder = folder.filter(|f| {
            let depth = f.split('\\').filter(|s| !s.is_empty()).count();
            depth >= 3 // e.g. c:\games\steam
                && f != &windir
                && !f.starts_with(&format!("{windir}\\"))
                && !shared_folders().iter().any(|s| s == f)
        });
        ExeMatcher { exact, folder }
    }

    pub fn matches(&self, process_path: &str) -> bool {
        let p = normalize(process_path);
        p == self.exact || self.folder.as_ref().is_some_and(|f| p.starts_with(&format!("{f}\\")))
    }
}

/// True if `process_path` is inside the install folder of the package that
/// `aumid` ("Name_publisher!App") belongs to.
pub fn store_app_matches(aumid: &str, process_path: &str) -> bool {
    let family = aumid.split('!').next().unwrap_or_default().to_lowercase();
    let Some((name, publisher)) = family.rsplit_once('_') else {
        return false;
    };
    let path = normalize(process_path);
    let Some(idx) = path.find("\\windowsapps\\") else {
        return false;
    };
    let package_dir = path[idx + "\\windowsapps\\".len()..].split('\\').next().unwrap_or_default();
    package_dir.starts_with(&format!("{name}_")) && package_dir.ends_with(&format!("_{publisher}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn exe_matcher_guards_shared_folders() {
        // System32 neighbours must never match (would hit cmd, taskmgr, …).
        let m = ExeMatcher::new(r"C:\Windows\System32\charmap.exe");
        assert!(m.matches(r"c:\windows\system32\CHARMAP.EXE"));
        assert!(!m.matches(r"C:\Windows\System32\cmd.exe"));
        // A dedicated app folder matches its launcher-spawned neighbours.
        let m = ExeMatcher::new(r"C:\Games\Steam\steam.exe");
        assert!(m.matches(r"C:\Games\Steam\bin\steamwebhelper.exe"));
        assert!(!m.matches(r"C:\Games\Other\other.exe"));
        // Directly inside Program Files: exact path only.
        let pf = std::env::var("ProgramFiles").unwrap();
        let m = ExeMatcher::new(&format!(r"{pf}\tool.exe"));
        assert!(!m.matches(&format!(r"{pf}\Other\x.exe")));
    }

    #[test]
    fn store_matching() {
        let aumid = "Microsoft.WindowsCalculator_8wekyb3d8bbwe!App";
        assert!(store_app_matches(
            aumid,
            r"C:\Program Files\WindowsApps\Microsoft.WindowsCalculator_11.2502.2.0_x64__8wekyb3d8bbwe\CalculatorApp.exe"
        ));
        assert!(!store_app_matches(
            aumid,
            r"C:\Program Files\WindowsApps\Microsoft.WindowsNotepad_11.2502.2.0_x64__8wekyb3d8bbwe\Notepad.exe"
        ));
    }

    #[test]
    fn names_icons_and_store_list() {
        let charmap = r"C:\Windows\System32\charmap.exe";
        let (desc, icon, apps) = run_sta(move || {
            (exe_description(charmap), icon_data_url(charmap, 64), store_apps())
        });
        println!("charmap description: {desc:?}");
        assert!(desc.is_some());
        assert!(icon.is_some_and(|i| i.starts_with("data:image/png;base64,")));
        let apps = apps.unwrap();
        println!("{} store apps, e.g. {:?}", apps.len(), apps.iter().take(3).collect::<Vec<_>>());
        assert!(apps.iter().any(|(_, id)| id.starts_with("Microsoft.WindowsCalculator_")));
        let calc_icon = run_sta(|| icon_data_url(r"shell:AppsFolder\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App", 64));
        assert!(calc_icon.is_some());
    }

    /// Opens real windows on the desktop, so run explicitly: cargo test -- --ignored
    #[test]
    #[ignore]
    fn launch_and_gently_close() {
        let alive = |pid: u32| processes().iter().any(|p| p.pid == pid);

        // Classic exe.
        let pid = run_sta(|| launch_exe(r"C:\Windows\System32\charmap.exe")).unwrap().unwrap();
        std::thread::sleep(Duration::from_secs(2));
        let closed = close_windows(&HashSet::from([pid]));
        println!("charmap pid {pid}: asked {closed} window(s) to close");
        assert!(closed >= 1);
        std::thread::sleep(Duration::from_secs(2));
        assert!(!alive(pid), "charmap should have exited");

        // Store (UWP) app: window lives inside ApplicationFrameHost.
        let pid = run_sta(|| launch_store("Microsoft.WindowsCalculator_8wekyb3d8bbwe!App")).unwrap();
        std::thread::sleep(Duration::from_secs(4));
        let closed = close_windows(&HashSet::from([pid]));
        println!("calculator pid {pid}: asked {closed} window(s) to close");
        assert!(closed >= 1);
    }
}
