use serde::Serialize;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use windows::core::PCWSTR;
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE};
use windows::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW, VS_FIXEDFILEINFO};
use windows::Win32::System::SystemInformation::{GetLocalTime, GlobalMemoryStatusEx, MEMORYSTATUSEX};
use winreg::enums::HKEY_LOCAL_MACHINE;
use winreg::RegKey;

const GB: f64 = 1024.0 * 1024.0 * 1024.0;
const DISPLAY_CLASS: &str = r"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}";

/// The graphics card the game runs on.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Card {
    pub name: String,
    pub vendor: String,
    pub vram_gb: u32,
    pub driver: String,
}

/// What this PC has, read once per launcher start.
#[derive(Clone, Debug)]
pub struct Specs {
    pub card: Option<Card>,
    pub cpu: String,
    pub ram_gb: u32,
    pub commit_gb: u32,
    pub os: String,
}

fn cpu_name() -> String {
    RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey(r"HARDWARE\DESCRIPTION\System\CentralProcessor\0")
        .and_then(|k| k.get_value::<String, _>("ProcessorNameString"))
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|_| "Unknown CPU".into())
}

fn os_name() -> String {
    let Ok(key) = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion") else {
        return "Windows".into();
    };
    let build: u32 = key.get_value::<String, _>("CurrentBuild").ok().and_then(|b| b.parse().ok()).unwrap_or(0);
    let version: String = key.get_value("DisplayVersion").unwrap_or_default();
    let name = if build >= 22000 { "Windows 11" } else { "Windows 10" };
    format!("{name} {version} (build {build})").replace("  ", " ")
}

fn memory_gb() -> (u32, u32) {
    let mut status = MEMORYSTATUSEX { dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    match unsafe { GlobalMemoryStatusEx(&mut status) } {
        Ok(()) => (gb(status.ullTotalPhys), gb(status.ullTotalPageFile)),
        Err(_) => (0, 0),
    }
}

fn gb(bytes: u64) -> u32 {
    (bytes as f64 / GB).round() as u32
}

fn driver_version(card_name: &str) -> String {
    let Ok(class) = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(DISPLAY_CLASS) else { return String::new() };
    class
        .enum_keys()
        .map_while(Result::ok)
        .filter(|k| k.len() == 4 && k.bytes().all(|b| b.is_ascii_digit()))
        .filter_map(|k| class.open_subkey(k).ok())
        .find(|k| k.get_value::<String, _>("DriverDesc").is_ok_and(|d| d == card_name))
        .and_then(|k| k.get_value::<String, _>("DriverVersion").ok())
        .unwrap_or_default()
}

/// The non-software adapter with the most dedicated video memory.
fn card() -> Option<Card> {
    let factory: IDXGIFactory1 = unsafe { CreateDXGIFactory1() }.ok()?;
    let mut best: Option<(u64, String, u32)> = None;
    for i in 0.. {
        let Ok(adapter) = (unsafe { factory.EnumAdapters1(i) }) else { break };
        let Ok(desc) = (unsafe { adapter.GetDesc1() }) else { continue };
        if desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0 {
            continue;
        }
        let len = desc.Description.iter().position(|&c| c == 0).unwrap_or(desc.Description.len());
        let name = String::from_utf16_lossy(&desc.Description[..len]).trim().to_string();
        let memory = desc.DedicatedVideoMemory as u64;
        if best.as_ref().is_none_or(|b| memory > b.0) {
            best = Some((memory, name, desc.VendorId));
        }
    }
    let (memory, name, vendor_id) = best?;
    let vendor = match vendor_id {
        0x10de => "NVIDIA",
        0x1002 => "AMD",
        0x8086 => "Intel",
        _ => "Other",
    };
    Some(Card { driver: driver_version(&name), vram_gb: gb(memory), vendor: vendor.into(), name })
}

/// Reads the card, CPU, memory and Windows version.
pub fn specs() -> Specs {
    let (ram_gb, commit_gb) = memory_gb();
    Specs { card: card(), cpu: cpu_name(), ram_gb, commit_gb, os: os_name() }
}

/// `major.minor.patch` of an exe's version resource (Tauri writes the app's version there).
pub fn exe_version(exe: &Path) -> Option<(u64, u64, u64)> {
    let wide: Vec<u16> = exe.as_os_str().encode_wide().chain(Some(0)).collect();
    let name = PCWSTR(wide.as_ptr());
    let size = unsafe { GetFileVersionInfoSizeW(name, None) };
    if size == 0 {
        return None;
    }
    let mut data = vec![0u8; size as usize];
    unsafe { GetFileVersionInfoW(name, None, size, data.as_mut_ptr().cast()) }.ok()?;
    let mut info: *mut core::ffi::c_void = std::ptr::null_mut();
    let mut len = 0u32;
    let root: Vec<u16> = "\\".encode_utf16().chain(Some(0)).collect();
    if !unsafe { VerQueryValueW(data.as_ptr().cast(), PCWSTR(root.as_ptr()), &mut info, &mut len) }.as_bool() || info.is_null() || (len as usize) < std::mem::size_of::<VS_FIXEDFILEINFO>() {
        return None;
    }
    let fixed = unsafe { &*(info as *const VS_FIXEDFILEINFO) };
    Some((u64::from(fixed.dwFileVersionMS >> 16), u64::from(fixed.dwFileVersionMS & 0xffff), u64::from(fixed.dwFileVersionLS >> 16)))
}

/// The local time as `yyyyMMdd-HHmmss`.
pub fn stamp() -> String {
    let t = unsafe { GetLocalTime() };
    format!("{:04}{:02}{:02}-{:02}{:02}{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_an_exes_version() {
        let cmd = Path::new(r"C:\Windows\System32\cmd.exe");
        assert!(exe_version(cmd).is_some_and(|v| v.0 >= 6));
        assert_eq!(exe_version(Path::new(r"C:\no\such.exe")), None);
        let root = crate::ini::tests::temp_root("version");
        std::fs::write(root.join("plain.exe"), b"MZ not really").unwrap();
        assert_eq!(exe_version(&root.join("plain.exe")), None);
    }
}
