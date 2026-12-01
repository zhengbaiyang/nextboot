//! Hackintosh (OpenCore / Clover) ESP probing, plist parsing, and NVRAM metadata helpers.

use crate::classifier::{classify_load_option, EntryClassification, OsKind};
use crate::parser::ParsedLoadOption;
use crate::BootloaderInfo;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

const MAX_BOOTX64_PROBE_BYTES: u64 = 1_048_576;

/// Supported Hackintosh UEFI bootloaders.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HackintoshBootloader {
    OpenCore,
    Clover,
}

/// Relevant fields extracted from OpenCore `config.plist`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenCoreConfigSummary {
    pub request_boot_var_routing: Option<bool>,
    pub launcher_option: Option<String>,
    pub write_flash: Option<bool>,
    pub show_picker: Option<bool>,
    pub timeout: Option<u32>,
}

/// Result of probing an EFI System Partition or mount root for Hackintosh bootloaders.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HackintoshProbeResult {
    pub bootloader: HackintoshBootloader,
    pub efi_root: PathBuf,
    pub efi_binary: PathBuf,
    pub oc_config: Option<OpenCoreConfigSummary>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum PlistValue {
    Bool(bool),
    String(String),
    Integer(i64),
}

fn skip_ws_and_comments(mut s: &str) -> &str {
    loop {
        s = s.trim_start();
        if let Some(rest) = s.strip_prefix("<!--") {
            if let Some(end) = rest.find("-->") {
                s = &rest[end + 3..];
                continue;
            }
            return "";
        }
        return s;
    }
}

fn unescape_xml(text: &str) -> String {
    text.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
}

fn parse_next_plist_value(after_key: &str) -> Option<PlistValue> {
    let s = skip_ws_and_comments(after_key);
    if s.starts_with("<true/>") || s.starts_with("<true />") {
        return Some(PlistValue::Bool(true));
    }
    if s.starts_with("<false/>") || s.starts_with("<false />") {
        return Some(PlistValue::Bool(false));
    }
    if s.starts_with("<string/>") || s.starts_with("<string />") {
        return Some(PlistValue::String(String::new()));
    }
    if let Some(rest) = s.strip_prefix("<string>") {
        if let Some(end) = rest.find("</string>") {
            return Some(PlistValue::String(unescape_xml(rest[..end].trim())));
        }
    }
    if let Some(rest) = s.strip_prefix("<integer>") {
        if let Some(end) = rest.find("</integer>") {
            if let Ok(val) = rest[..end].trim().parse::<i64>() {
                return Some(PlistValue::Integer(val));
            }
        }
    }
    None
}

fn find_plist_value(xml: &str, key: &str) -> Option<PlistValue> {
    let needle = format!("<key>{key}</key>");
    let mut search_from = 0usize;
    while let Some(pos) = xml[search_from..].find(&needle) {
        let after = &xml[search_from + pos + needle.len()..];
        if let Some(val) = parse_next_plist_value(after) {
            return Some(val);
        }
        search_from += pos + needle.len();
    }
    None
}

/// Lightweight pure-Rust parser for OpenCore `config.plist` boot routing and picker settings.
pub fn parse_opencore_config_plist(xml: &str) -> OpenCoreConfigSummary {
    let request_boot_var_routing = match find_plist_value(xml, "RequestBootVarRouting") {
        Some(PlistValue::Bool(v)) => Some(v),
        _ => None,
    };
    let launcher_option = match find_plist_value(xml, "LauncherOption") {
        Some(PlistValue::String(s)) if !s.is_empty() => Some(s),
        _ => None,
    };
    let write_flash = match find_plist_value(xml, "WriteFlash") {
        Some(PlistValue::Bool(v)) => Some(v),
        _ => None,
    };
    let show_picker = match find_plist_value(xml, "ShowPicker") {
        Some(PlistValue::Bool(v)) => Some(v),
        _ => None,
    };
    let timeout = match find_plist_value(xml, "Timeout") {
        Some(PlistValue::Integer(v)) if v >= 0 => u32::try_from(v).ok(),
        _ => None,
    };

    OpenCoreConfigSummary {
        request_boot_var_routing,
        launcher_option,
        write_flash,
        show_picker,
        timeout,
    }
}

fn read_oc_config_if_present(root: &Path) -> Option<OpenCoreConfigSummary> {
    let plist_path = root.join("EFI").join("OC").join("config.plist");
    let content = fs::read_to_string(plist_path).ok()?;
    Some(parse_opencore_config_plist(&content))
}

fn contains_subslice(haystack: &[u8], needle: &[u8]) -> bool {
    if needle.is_empty() || needle.len() > haystack.len() {
        return false;
    }
    haystack.windows(needle.len()).any(|w| w == needle)
}

fn encode_utf16le_ascii(s: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(s.len() * 2);
    for u in s.encode_utf16() {
        out.extend_from_slice(&u.to_le_bytes());
    }
    out
}

fn binary_contains_ascii_or_utf16le(bytes: &[u8], marker: &str) -> bool {
    contains_subslice(bytes, marker.as_bytes())
        || contains_subslice(bytes, &encode_utf16le_ascii(marker))
}

fn read_small_file(path: &Path, max_bytes: u64) -> Option<Vec<u8>> {
    let file = fs::File::open(path).ok()?;
    let meta = file.metadata().ok()?;
    if !meta.is_file() || meta.len() > max_bytes {
        return None;
    }
    let mut buf = Vec::with_capacity(meta.len() as usize);
    file.take(max_bytes).read_to_end(&mut buf).ok()?;
    Some(buf)
}

/// Probe an EFI System Partition root (e.g. `D:\`, `\\?\Volume{guid}\`, `/boot/efi`) for OpenCore or Clover.
/// Always joins path segments individually so Windows verbatim `\\?\Volume{guid}\` paths work reliably.
pub fn probe_efi_root(root: &Path) -> Option<HackintoshProbeResult> {
    // 1. Standard OpenCore binary
    let oc_efi = root.join("EFI").join("OC").join("OpenCore.efi");
    if oc_efi.is_file() {
        return Some(HackintoshProbeResult {
            bootloader: HackintoshBootloader::OpenCore,
            efi_root: root.to_path_buf(),
            efi_binary: oc_efi,
            oc_config: read_oc_config_if_present(root),
        });
    }

    // 2. OpenCore `.contentFlavour` marker in EFI/BOOT
    let boot_dir = root.join("EFI").join("BOOT");
    let flavour_path = boot_dir.join(".contentFlavour");
    if flavour_path.is_file() {
        if let Ok(bytes) = fs::read(&flavour_path) {
            let text = String::from_utf8_lossy(&bytes).to_lowercase();
            if text.contains("opencore") {
                let boot_x64 = ["BOOTx64.efi", "BOOTX64.EFI"]
                    .into_iter()
                    .map(|name| boot_dir.join(name))
                    .find(|p| p.is_file())
                    .unwrap_or_else(|| boot_dir.join("BOOTx64.efi"));
                return Some(HackintoshProbeResult {
                    bootloader: HackintoshBootloader::OpenCore,
                    efi_root: root.to_path_buf(),
                    efi_binary: boot_x64,
                    oc_config: read_oc_config_if_present(root),
                });
            }
        }
    }

    // 3. Clover EFI binary
    let clover_efi = root.join("EFI").join("CLOVER").join("CLOVERX64.efi");
    if clover_efi.is_file() {
        return Some(HackintoshProbeResult {
            bootloader: HackintoshBootloader::Clover,
            efi_root: root.to_path_buf(),
            efi_binary: clover_efi,
            oc_config: None,
        });
    }

    // 4. Inspect EFI/BOOT/BOOTx64.efi / BOOTX64.EFI (<= 1 MiB) signatures
    for name in ["BOOTx64.efi", "BOOTX64.EFI"] {
        let candidate = boot_dir.join(name);
        if let Some(bytes) = read_small_file(&candidate, MAX_BOOTX64_PROBE_BYTES) {
            if binary_contains_ascii_or_utf16le(&bytes, "OpenCore.efi")
                || binary_contains_ascii_or_utf16le(&bytes, "Starting OpenCore")
            {
                return Some(HackintoshProbeResult {
                    bootloader: HackintoshBootloader::OpenCore,
                    efi_root: root.to_path_buf(),
                    efi_binary: candidate,
                    oc_config: read_oc_config_if_present(root),
                });
            }
            if binary_contains_ascii_or_utf16le(&bytes, "CLOVERX64") {
                return Some(HackintoshProbeResult {
                    bootloader: HackintoshBootloader::Clover,
                    efi_root: root.to_path_buf(),
                    efi_binary: candidate,
                    oc_config: None,
                });
            }
        }
    }

    None
}

fn normalize_guid_lower(guid: &str) -> String {
    guid.trim()
        .trim_matches(|c| c == '{' || c == '}')
        .to_ascii_lowercase()
}

/// Probe a GPT partition by its GUID for an installed OpenCore or Clover bootloader.
pub fn probe_partition_by_guid(gpt_guid: &str) -> Option<HackintoshProbeResult> {
    let guid_lower = normalize_guid_lower(gpt_guid);
    if guid_lower.is_empty() {
        return None;
    }

    #[cfg(target_os = "windows")]
    {
        let volume_root = format!(r"\\?\Volume{{{guid_lower}}}\");
        probe_efi_root(Path::new(&volume_root))
    }

    #[cfg(target_os = "linux")]
    {
        let by_partuuid = PathBuf::from("/dev/disk/by-partuuid").join(&guid_lower);
        let canonical = fs::canonicalize(&by_partuuid).ok();
        let mounts = fs::read_to_string("/proc/mounts").ok()?;
        for line in mounts.lines() {
            let mut parts = line.split_whitespace();
            let Some(dev) = parts.next() else { continue };
            let Some(raw_mount) = parts.next() else {
                continue;
            };
            let dev_matches = dev == by_partuuid.to_string_lossy()
                || canonical
                    .as_ref()
                    .and_then(|c| fs::canonicalize(dev).ok().map(|d| &d == c))
                    .unwrap_or(false);
            if dev_matches {
                let mount_unescaped = raw_mount.replace("\\040", " ");
                if let Some(res) = probe_efi_root(Path::new(&mount_unescaped)) {
                    return Some(res);
                }
            }
        }
        None
    }

    #[cfg(target_os = "macos")]
    {
        let _ = guid_lower;
        if let Ok(entries) = fs::read_dir("/Volumes") {
            for entry in entries.flatten() {
                if let Some(res) = probe_efi_root(&entry.path()) {
                    return Some(res);
                }
            }
        }
        None
    }

    #[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
    {
        let _ = guid_lower;
        None
    }
}

/// Discover a locally mounted Hackintosh EFI partition on the current host.
pub fn discover_local_hackintosh_bootloader() -> Option<HackintoshProbeResult> {
    #[cfg(target_os = "windows")]
    {
        use std::ffi::OsStr;
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Storage::FileSystem::GetDriveTypeW;

        const DRIVE_FIXED: u32 = 3;

        for letter in b'C'..=b'Z' {
            let root_str = format!("{}:\\", letter as char);
            let wide: Vec<u16> = OsStr::new(&root_str)
                .encode_wide()
                .chain(std::iter::once(0))
                .collect();
            let drive_type = unsafe { GetDriveTypeW(wide.as_ptr()) };
            if drive_type == DRIVE_FIXED {
                if let Some(res) = probe_efi_root(Path::new(&root_str)) {
                    return Some(res);
                }
            }
        }
        None
    }

    #[cfg(target_os = "linux")]
    {
        for candidate in ["/boot/efi", "/efi", "/boot"] {
            if let Some(res) = probe_efi_root(Path::new(candidate)) {
                return Some(res);
            }
        }
        None
    }

    #[cfg(target_os = "macos")]
    {
        for candidate in ["/Volumes/EFI", "/Volumes/MACEFI"] {
            if let Some(res) = probe_efi_root(Path::new(candidate)) {
                return Some(res);
            }
        }
        if let Ok(entries) = fs::read_dir("/Volumes") {
            for entry in entries.flatten() {
                if let Some(res) = probe_efi_root(&entry.path()) {
                    return Some(res);
                }
            }
        }
        None
    }

    #[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
    {
        None
    }
}

fn decode_nvram_text(raw: &[u8]) -> Option<String> {
    if raw.is_empty() {
        return None;
    }

    let is_utf16le = raw.len() >= 2
        && raw.len().is_multiple_of(2)
        && raw[0] != 0
        && raw[1] == 0
        && raw
            .chunks_exact(2)
            .filter(|c| c[1] == 0 && c[0] != 0)
            .count()
            * 2
            >= (raw.len() / 2);

    let decoded = if is_utf16le {
        let mut units = Vec::with_capacity(raw.len() / 2);
        for chunk in raw.chunks_exact(2) {
            let u = u16::from_le_bytes([chunk[0], chunk[1]]);
            if u == 0 {
                break;
            }
            units.push(u);
        }
        String::from_utf16_lossy(&units)
    } else {
        let end = raw.iter().position(|&b| b == 0).unwrap_or(raw.len());
        String::from_utf8_lossy(&raw[..end]).into_owned()
    };

    let trimmed = decoded.trim_matches('\0').trim().to_string();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed)
    }
}

/// Decode OpenCore's `opencore-version` NVRAM variable (ASCII/UTF-8 or UTF-16LE).
pub fn decode_opencore_version(raw: &[u8]) -> Option<String> {
    decode_nvram_text(raw)
}

/// Decode OpenCore's `boot-path` NVRAM variable (UTF-16LE or ASCII/UTF-8).
pub fn decode_opencore_boot_path(raw: &[u8]) -> Option<String> {
    decode_nvram_text(raw)
}

/// Build `BootloaderInfo` from OpenCore runtime NVRAM variables and/or local ESP probe results.
pub fn build_bootloader_info(
    oc_version_raw: Option<&[u8]>,
    oc_boot_path_raw: Option<&[u8]>,
    local_probe: Option<HackintoshProbeResult>,
) -> Option<BootloaderInfo> {
    let version = oc_version_raw.and_then(decode_opencore_version);
    let boot_path = oc_boot_path_raw.and_then(decode_opencore_boot_path);
    let active_runtime = version.is_some() || boot_path.is_some();

    if active_runtime {
        let boot_var_routing = local_probe
            .as_ref()
            .and_then(|p| p.oc_config.as_ref())
            .and_then(|c| c.request_boot_var_routing);
        let efi_location = local_probe
            .as_ref()
            .map(|p| p.efi_binary.display().to_string())
            .or(boot_path);

        return Some(BootloaderInfo {
            kind: "opencore".to_string(),
            version,
            active_runtime: true,
            boot_var_routing,
            efi_location,
        });
    }

    local_probe.map(|probe| BootloaderInfo {
        kind: match probe.bootloader {
            HackintoshBootloader::OpenCore => "opencore".to_string(),
            HackintoshBootloader::Clover => "clover".to_string(),
        },
        version: None,
        active_runtime: false,
        boot_var_routing: probe
            .oc_config
            .as_ref()
            .and_then(|c| c.request_boot_var_routing),
        efi_location: Some(probe.efi_binary.display().to_string()),
    })
}

fn is_generic_boot_description(desc: &str) -> bool {
    let trimmed = desc.trim();
    let lower = trimmed.to_lowercase();
    trimmed.is_empty()
        || lower == "uefi os"
        || lower == "macefi"
        || lower == "mac efi"
        || lower == "hard drive"
        || lower.starts_with("uefi:")
        || lower.starts_with("boot")
}

/// Classify a load option and, for generic/unknown local HD entries, probe its GPT partition
/// for OpenCore or Clover so `LauncherOption = Disabled` (`\EFI\BOOT\BOOTx64.efi`) entries are recognized.
pub fn classify_with_hackintosh_probe(parsed: &ParsedLoadOption) -> EntryClassification {
    let cls = classify_load_option(parsed);
    if cls.os_kind != OsKind::Unknown {
        return cls;
    }

    let is_local_hd = parsed.device_path.has_hard_drive
        && !parsed.device_path.has_usb
        && !parsed.device_path.has_cdrom
        && !parsed.device_path.has_network
        && !parsed.is_category_app
        && !parsed.device_path.has_firmware_volume;

    if !is_local_hd {
        return cls;
    }

    let Some(ref guid) = parsed.device_path.partition_guid else {
        return cls;
    };

    let Some(probe) = probe_partition_by_guid(guid) else {
        return cls;
    };

    let os_label = match probe.bootloader {
        HackintoshBootloader::OpenCore => "macOS (OpenCore)".to_string(),
        HackintoshBootloader::Clover => "macOS (Clover)".to_string(),
    };

    let desc = parsed.description.trim();
    let display_name = if is_generic_boot_description(desc) {
        os_label.clone()
    } else {
        desc.to_string()
    };

    let is_primary_os = !parsed.hidden && parsed.active;
    let risk_warning = if !parsed.active {
        Some("该启动项在 UEFI 中处于未激活状态 (Inactive)。".to_string())
    } else {
        None
    };

    EntryClassification {
        os_kind: OsKind::MacOs,
        os_label,
        display_name,
        is_primary_os,
        risk_warning,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "nextboot-hackintosh-test-{}-{name}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create tempdir");
        dir
    }

    #[test]
    fn parses_opencore_config_plist_snippet() {
        let plist = r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>Misc</key>
    <dict>
        <key>Boot</key>
        <dict>
            <key>LauncherOption</key>
            <string>Disabled</string>
            <key>ShowPicker</key>
            <true/>
            <key>Timeout</key>
            <integer>5</integer>
        </dict>
    </dict>
    <key>NVRAM</key>
    <dict>
        <key>WriteFlash</key>
        <true/>
    </dict>
    <key>UEFI</key>
    <dict>
        <key>Quirks</key>
        <dict>
            <!-- Route Startup Disk vars -->
            <key>RequestBootVarRouting</key>
            <true/>
        </dict>
    </dict>
</dict>
</plist>"#;

        let summary = parse_opencore_config_plist(plist);
        assert_eq!(summary.request_boot_var_routing, Some(true));
        assert_eq!(summary.launcher_option.as_deref(), Some("Disabled"));
        assert_eq!(summary.write_flash, Some(true));
        assert_eq!(summary.show_picker, Some(true));
        assert_eq!(summary.timeout, Some(5));
    }

    #[test]
    fn probes_opencore_and_clover_tempdir_fixtures() {
        // 1. Standard EFI/OC/OpenCore.efi + config.plist
        let oc_root = temp_dir("oc-standard");
        fs::create_dir_all(oc_root.join("EFI").join("OC")).unwrap();
        fs::write(oc_root.join("EFI").join("OC").join("OpenCore.efi"), b"MZ").unwrap();
        fs::write(
            oc_root.join("EFI").join("OC").join("config.plist"),
            "<plist><dict><key>RequestBootVarRouting</key><true/><key>Timeout</key><integer>5</integer></dict></plist>",
        )
        .unwrap();

        let res = probe_efi_root(&oc_root).expect("should detect OpenCore");
        assert_eq!(res.bootloader, HackintoshBootloader::OpenCore);
        assert_eq!(
            res.oc_config.as_ref().and_then(|c| c.request_boot_var_routing),
            Some(true)
        );
        assert_eq!(res.oc_config.as_ref().and_then(|c| c.timeout), Some(5));
        let _ = fs::remove_dir_all(&oc_root);

        // 2. .contentFlavour = "OpenCore"
        let flavour_root = temp_dir("oc-flavour");
        fs::create_dir_all(flavour_root.join("EFI").join("BOOT")).unwrap();
        fs::write(
            flavour_root.join("EFI").join("BOOT").join(".contentFlavour"),
            b"OpenCore",
        )
        .unwrap();
        fs::write(
            flavour_root.join("EFI").join("BOOT").join("BOOTx64.efi"),
            b"dummy",
        )
        .unwrap();
        let res = probe_efi_root(&flavour_root).expect("should detect .contentFlavour OpenCore");
        assert_eq!(res.bootloader, HackintoshBootloader::OpenCore);
        let _ = fs::remove_dir_all(&flavour_root);

        // 3. Clover
        let clover_root = temp_dir("clover");
        fs::create_dir_all(clover_root.join("EFI").join("CLOVER")).unwrap();
        fs::write(
            clover_root.join("EFI").join("CLOVER").join("CLOVERX64.efi"),
            b"MZ",
        )
        .unwrap();
        let res = probe_efi_root(&clover_root).expect("should detect Clover");
        assert_eq!(res.bootloader, HackintoshBootloader::Clover);
        let _ = fs::remove_dir_all(&clover_root);

        // 4. BOOTx64.efi UTF-16LE signature
        let sig_root = temp_dir("oc-sig");
        fs::create_dir_all(sig_root.join("EFI").join("BOOT")).unwrap();
        let mut payload = vec![0x4Du8, 0x5A, 0x00, 0x00];
        payload.extend_from_slice(&encode_utf16le_ascii("Starting OpenCore"));
        fs::write(sig_root.join("EFI").join("BOOT").join("BOOTx64.efi"), payload).unwrap();
        let res = probe_efi_root(&sig_root).expect("should detect BOOTx64 signature");
        assert_eq!(res.bootloader, HackintoshBootloader::OpenCore);
        let _ = fs::remove_dir_all(&sig_root);
    }

    #[test]
    fn decodes_opencore_version_and_boot_path() {
        assert_eq!(
            decode_opencore_version(b"DBG-109-2026-10-21\0").as_deref(),
            Some("DBG-109-2026-10-21")
        );
        assert_eq!(
            decode_opencore_version(b"REL-109-2026-10-21").as_deref(),
            Some("REL-109-2026-10-21")
        );
        assert_eq!(decode_opencore_version(b"\0\0"), None);

        let path_utf16 = encode_utf16le_ascii("PciRoot(0x0)/HD(4,GPT,9FFBF480)/\\EFI\\OC\\OpenCore.efi\0");
        assert_eq!(
            decode_opencore_boot_path(&path_utf16).as_deref(),
            Some("PciRoot(0x0)/HD(4,GPT,9FFBF480)/\\EFI\\OC\\OpenCore.efi")
        );
        assert_eq!(
            decode_opencore_boot_path(b"\\EFI\\OC\\OpenCore.efi\0").as_deref(),
            Some("\\EFI\\OC\\OpenCore.efi")
        );
    }

    #[test]
    fn builds_bootloader_info_from_runtime_and_probe() {
        let probe = HackintoshProbeResult {
            bootloader: HackintoshBootloader::OpenCore,
            efi_root: PathBuf::from("D:\\"),
            efi_binary: PathBuf::from("D:\\EFI\\OC\\OpenCore.efi"),
            oc_config: Some(OpenCoreConfigSummary {
                request_boot_var_routing: Some(true),
                ..Default::default()
            }),
        };

        let runtime = build_bootloader_info(
            Some(b"DBG-109-2026-10-21\0"),
            Some(&encode_utf16le_ascii("\\EFI\\OC\\OpenCore.efi\0")),
            Some(probe.clone()),
        )
        .expect("runtime bootloader");
        assert_eq!(runtime.kind, "opencore");
        assert_eq!(runtime.version.as_deref(), Some("DBG-109-2026-10-21"));
        assert!(runtime.active_runtime);
        assert_eq!(runtime.boot_var_routing, Some(true));
        assert_eq!(
            runtime.efi_location.as_deref(),
            Some("D:\\EFI\\OC\\OpenCore.efi")
        );

        let disk_only = build_bootloader_info(None, None, Some(probe)).expect("disk bootloader");
        assert_eq!(disk_only.kind, "opencore");
        assert_eq!(disk_only.version, None);
        assert!(!disk_only.active_runtime);
        assert_eq!(disk_only.boot_var_routing, Some(true));
    }

    #[test]
    #[ignore = "Requires live MACEFI volume on D:\\"]
    fn live_probe_d_drive_macefi() {
        let res = probe_efi_root(Path::new("D:\\")).expect("live D:\\ OpenCore");
        assert_eq!(res.bootloader, HackintoshBootloader::OpenCore);
        let cfg = res.oc_config.as_ref().expect("live config.plist");
        assert_eq!(cfg.request_boot_var_routing, Some(true));
        assert_eq!(cfg.launcher_option.as_deref(), Some("Disabled"));
        assert_eq!(cfg.write_flash, Some(true));

        let by_guid = probe_partition_by_guid("9FFBF480-6F01-47AD-9ED7-F1A60FC9F0A3")
            .expect("live probe by MACEFI GPT GUID");
        assert_eq!(by_guid.bootloader, HackintoshBootloader::OpenCore);
        let guid_cfg = by_guid.oc_config.as_ref().expect("GUID config.plist");
        assert_eq!(guid_cfg.request_boot_var_routing, Some(true));
        assert_eq!(guid_cfg.launcher_option.as_deref(), Some("Disabled"));
        assert_eq!(guid_cfg.write_flash, Some(true));
    }
}
