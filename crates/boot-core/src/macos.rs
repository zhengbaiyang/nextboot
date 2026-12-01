//! macOS (Intel / Hackintosh OpenCore & Clover) UEFI NVRAM backend via `/usr/sbin/nvram`.

use crate::hackintosh::{
    build_bootloader_info, classify_with_hackintosh_probe, discover_local_hackintosh_bootloader,
};
use crate::macos_nvram::{
    discover_boot_ids_from_nvram_map, encode_nvram_percent_bytes, is_nvram_not_found_stderr,
    lookup_guid_var, parse_nvram_xml_plist,
};
use crate::parser::{
    encode_boot_order, encode_u16_le, format_boot_id, parse_boot_order, parse_load_option,
    parse_u16_le, APPLE_BOOT_GUID_UPPER, EFI_GLOBAL_VARIABLE_GUID_UPPER, OPENCORE_VENDOR_GUID_UPPER,
};
use crate::{BootBackend, BootEntry, BootError, BootState, FirmwareType, RebootOptions};
use std::collections::{HashMap, HashSet};
use std::process::Command;

const NVRAM_BIN: &str = "/usr/sbin/nvram";

#[derive(Debug, Default, Clone)]
pub struct MacosBootBackend;

impl MacosBootBackend {
    pub fn new() -> Self {
        Self
    }

    pub fn is_root() -> bool {
        unsafe { libc::geteuid() == 0 }
    }

    fn is_permission_denied_stderr(stderr: &str) -> bool {
        let lower = stderr.to_lowercase();
        lower.contains("not privileged")
            || lower.contains("permission")
            || lower.contains("operation not permitted")
            || lower.contains("not permitted")
    }

    fn read_all_nvram() -> Result<HashMap<String, Vec<u8>>, BootError> {
        let output = Command::new(NVRAM_BIN)
            .args(["-x", "-p"])
            .output()
            .map_err(|e| BootError::Io(format!("无法执行 {NVRAM_BIN} -x -p: {e}")))?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            if Self::is_permission_denied_stderr(&stderr) {
                return Err(BootError::PermissionDenied(format!(
                    "读取 macOS NVRAM 权限不足: {}",
                    stderr.trim()
                )));
            }
            return Err(BootError::SystemError(format!(
                "执行 {NVRAM_BIN} -x -p 失败: {}",
                stderr.trim()
            )));
        }

        let xml = String::from_utf8_lossy(&output.stdout);
        parse_nvram_xml_plist(&xml)
    }

    fn read_targeted_nvram(guid_upper: &str, name: &str) -> Result<Option<Vec<u8>>, BootError> {
        let qualified = format!("{guid_upper}:{name}");
        let output = Command::new(NVRAM_BIN)
            .args(["-x", &qualified])
            .output()
            .map_err(|e| BootError::Io(format!("无法执行 {NVRAM_BIN} -x {qualified}: {e}")))?;

        if output.status.success() {
            let xml = String::from_utf8_lossy(&output.stdout);
            let map = parse_nvram_xml_plist(&xml)?;
            if let Some(val) = lookup_guid_var(&map, guid_upper, name) {
                return Ok(Some(val.to_vec()));
            }
            return Ok(map.into_values().next());
        }

        let stderr = String::from_utf8_lossy(&output.stderr);
        if is_nvram_not_found_stderr(&stderr) {
            return Ok(None);
        }
        if Self::is_permission_denied_stderr(&stderr) {
            return Err(BootError::PermissionDenied(format!(
                "读取 macOS NVRAM 变量 {qualified} 权限不足: {}",
                stderr.trim()
            )));
        }

        Ok(None)
    }

    fn read_var_with_fallback(
        map: &HashMap<String, Vec<u8>>,
        guid_upper: &str,
        name: &str,
    ) -> Result<Option<Vec<u8>>, BootError> {
        if let Some(bytes) = lookup_guid_var(map, guid_upper, name) {
            return Ok(Some(bytes.to_vec()));
        }
        Self::read_targeted_nvram(guid_upper, name)
    }

    fn write_nvram_var(guid_upper: &str, name: &str, payload: &[u8]) -> Result<(), BootError> {
        if !Self::is_root() {
            return Err(BootError::PermissionDenied(
                "修改 macOS UEFI NVRAM 变量需要管理员 (root) 权限。".to_string(),
            ));
        }

        let encoded = encode_nvram_percent_bytes(payload);
        let arg = format!("{guid_upper}:{name}={encoded}");
        let output = Command::new(NVRAM_BIN)
            .arg(&arg)
            .output()
            .map_err(|e| BootError::Io(format!("无法执行 {NVRAM_BIN}: {e}")))?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            if Self::is_permission_denied_stderr(&stderr) {
                return Err(BootError::PermissionDenied(format!(
                    "写入 macOS NVRAM 变量 {guid_upper}:{name} 权限不足（请检查管理员权限或 SIP 配置）: {}",
                    stderr.trim()
                )));
            }
            return Err(BootError::SystemError(format!(
                "写入 macOS NVRAM 变量 {guid_upper}:{name} 失败: {}",
                stderr.trim()
            )));
        }

        Ok(())
    }

    fn delete_nvram_key(key: &str) -> Result<(), BootError> {
        if !Self::is_root() {
            return Err(BootError::PermissionDenied(
                "删除 macOS UEFI NVRAM 变量需要管理员 (root) 权限。".to_string(),
            ));
        }

        let output = Command::new(NVRAM_BIN)
            .args(["-d", key])
            .output()
            .map_err(|e| BootError::Io(format!("无法执行 {NVRAM_BIN} -d {key}: {e}")))?;

        if output.status.success() {
            return Ok(());
        }

        let stderr = String::from_utf8_lossy(&output.stderr);
        if is_nvram_not_found_stderr(&stderr) {
            return Ok(());
        }
        if Self::is_permission_denied_stderr(&stderr) {
            return Err(BootError::PermissionDenied(format!(
                "清除 macOS NVRAM 变量 {key} 权限不足: {}",
                stderr.trim()
            )));
        }

        Err(BootError::SystemError(format!(
            "清除 macOS NVRAM 变量 {key} 失败: {}",
            stderr.trim()
        )))
    }

    fn delete_nvram_var(guid_upper: &str, name: &str) -> Result<(), BootError> {
        Self::delete_nvram_key(&format!("{guid_upper}:{name}"))
    }

    fn clear_apple_boot_next_best_effort() {
        let _ = Self::delete_nvram_var(APPLE_BOOT_GUID_UPPER, "efi-boot-next-data");
        let _ = Self::delete_nvram_key("efi-boot-next-data");
    }

    fn sync_apple_boot_device_best_effort(raw_device_path: &[u8]) {
        if raw_device_path.is_empty() {
            return;
        }
        let has_prefixed =
            matches!(Self::read_targeted_nvram(APPLE_BOOT_GUID_UPPER, "efi-boot-device-data"), Ok(Some(_)));
        let has_unprefixed = Command::new(NVRAM_BIN)
            .args(["-x", "efi-boot-device-data"])
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false);

        if has_prefixed {
            let _ = Self::write_nvram_var(
                APPLE_BOOT_GUID_UPPER,
                "efi-boot-device-data",
                raw_device_path,
            );
        } else if has_unprefixed {
            let encoded = encode_nvram_percent_bytes(raw_device_path);
            let _ = Command::new(NVRAM_BIN)
                .arg(format!("efi-boot-device-data={encoded}"))
                .output();
        }
    }
}

impl BootBackend for MacosBootBackend {
    fn detect_firmware(&self) -> FirmwareType {
        if cfg!(target_arch = "x86_64") {
            return FirmwareType::Uefi;
        }

        if let Ok(map) = Self::read_all_nvram() {
            if lookup_guid_var(&map, EFI_GLOBAL_VARIABLE_GUID_UPPER, "BootOrder").is_some()
                || lookup_guid_var(&map, EFI_GLOBAL_VARIABLE_GUID_UPPER, "BootCurrent").is_some()
                || !discover_boot_ids_from_nvram_map(&map).is_empty()
            {
                return FirmwareType::Uefi;
            }
        }

        FirmwareType::Unknown
    }

    fn read_state(&self) -> Result<BootState, BootError> {
        let firmware = self.detect_firmware();
        if firmware != FirmwareType::Uefi {
            return Ok(BootState {
                firmware,
                host_os: crate::current_host_os().to_string(),
                is_mock: false,
                is_elevated: Self::is_root(),
                boot_current: None,
                boot_next: None,
                default_boot: None,
                boot_order: vec![],
                entries: vec![],
                bootloader: None,
            });
        }

        let map = Self::read_all_nvram().unwrap_or_default();

        let boot_current =
            match Self::read_var_with_fallback(&map, EFI_GLOBAL_VARIABLE_GUID_UPPER, "BootCurrent")?
            {
                Some(bytes) => Some(parse_u16_le(&bytes)?),
                None => None,
            };

        let boot_next =
            match Self::read_var_with_fallback(&map, EFI_GLOBAL_VARIABLE_GUID_UPPER, "BootNext")? {
                Some(bytes) => Some(parse_u16_le(&bytes)?),
                None => None,
            };

        let boot_order =
            match Self::read_var_with_fallback(&map, EFI_GLOBAL_VARIABLE_GUID_UPPER, "BootOrder")?
            {
                Some(bytes) => parse_boot_order(&bytes)?,
                None => Vec::new(),
            };

        let default_boot = boot_order.first().copied();

        let oc_version_raw =
            Self::read_var_with_fallback(&map, OPENCORE_VENDOR_GUID_UPPER, "opencore-version")
                .ok()
                .flatten();
        let oc_boot_path_raw =
            Self::read_var_with_fallback(&map, OPENCORE_VENDOR_GUID_UPPER, "boot-path")
                .ok()
                .flatten();
        let bootloader = build_bootloader_info(
            oc_version_raw.as_deref(),
            oc_boot_path_raw.as_deref(),
            discover_local_hackintosh_bootloader(),
        );

        let mut seen = HashSet::new();
        let mut candidate_ids = Vec::new();
        for &id in &boot_order {
            if seen.insert(id) {
                candidate_ids.push(id);
            }
        }
        for extra in [boot_current, boot_next].into_iter().flatten() {
            if seen.insert(extra) {
                candidate_ids.push(extra);
            }
        }
        for discovered in discover_boot_ids_from_nvram_map(&map) {
            if seen.insert(discovered) {
                candidate_ids.push(discovered);
            }
        }
        for id in 0x0080u16..=0x0083u16 {
            if seen.insert(id) {
                candidate_ids.push(id);
            }
        }

        let mut entries = Vec::new();
        for id in candidate_ids {
            let var_name = format!("Boot{}", format_boot_id(id));
            if let Ok(Some(raw)) =
                Self::read_var_with_fallback(&map, EFI_GLOBAL_VARIABLE_GUID_UPPER, &var_name)
            {
                if let Ok(parsed) = parse_load_option(&raw) {
                    let cls = classify_with_hackintosh_probe(&parsed);
                    let order_index = boot_order.iter().position(|&x| x == id);
                    entries.push(BootEntry {
                        id,
                        id_hex: format_boot_id(id),
                        description: parsed.description,
                        display_name: cls.display_name,
                        efi_path: parsed.device_path.file_path,
                        os_kind: cls.os_kind,
                        os_label: cls.os_label,
                        active: parsed.active,
                        is_primary_os: cls.is_primary_os,
                        is_current: boot_current == Some(id),
                        is_default: default_boot == Some(id),
                        is_next: boot_next == Some(id),
                        order_index,
                        risk_warning: cls.risk_warning,
                    });
                }
            }
        }

        entries.sort_by_key(|e| (e.order_index.unwrap_or(usize::MAX), e.id));

        Ok(BootState {
            firmware,
            host_os: crate::current_host_os().to_string(),
            is_mock: false,
            is_elevated: Self::is_root(),
            boot_current: boot_current.map(format_boot_id),
            boot_next: boot_next.map(format_boot_id),
            default_boot: default_boot.map(format_boot_id),
            boot_order: boot_order.iter().copied().map(format_boot_id).collect(),
            entries,
            bootloader,
        })
    }

    fn set_boot_next(&self, id: u16) -> Result<(), BootError> {
        let firmware = self.detect_firmware();
        if firmware != FirmwareType::Uefi {
            return Err(BootError::UnsupportedFirmware(firmware));
        }

        let var_name = format!("Boot{}", format_boot_id(id));
        if Self::read_targeted_nvram(EFI_GLOBAL_VARIABLE_GUID_UPPER, &var_name)?.is_none() {
            return Err(BootError::EntryNotFound(format_boot_id(id)));
        }

        let encoded = encode_u16_le(id);
        Self::write_nvram_var(EFI_GLOBAL_VARIABLE_GUID_UPPER, "BootNext", &encoded)?;
        Self::clear_apple_boot_next_best_effort();
        Ok(())
    }

    fn clear_boot_next(&self) -> Result<(), BootError> {
        let firmware = self.detect_firmware();
        if firmware != FirmwareType::Uefi {
            return Err(BootError::UnsupportedFirmware(firmware));
        }

        Self::delete_nvram_var(EFI_GLOBAL_VARIABLE_GUID_UPPER, "BootNext")?;
        Self::clear_apple_boot_next_best_effort();
        Ok(())
    }

    fn set_default_boot(&self, id: u16) -> Result<(), BootError> {
        let firmware = self.detect_firmware();
        if firmware != FirmwareType::Uefi {
            return Err(BootError::UnsupportedFirmware(firmware));
        }

        let var_name = format!("Boot{}", format_boot_id(id));
        let Some(raw_boot) = Self::read_targeted_nvram(EFI_GLOBAL_VARIABLE_GUID_UPPER, &var_name)?
        else {
            return Err(BootError::EntryNotFound(format_boot_id(id)));
        };

        let mut order =
            match Self::read_targeted_nvram(EFI_GLOBAL_VARIABLE_GUID_UPPER, "BootOrder")? {
                Some(bytes) => parse_boot_order(&bytes)?,
                None => Vec::new(),
            };

        order.retain(|&existing| existing != id);
        order.insert(0, id);

        let encoded = encode_boot_order(&order);
        Self::write_nvram_var(EFI_GLOBAL_VARIABLE_GUID_UPPER, "BootOrder", &encoded)?;

        if let Ok(parsed) = parse_load_option(&raw_boot) {
            Self::sync_apple_boot_device_best_effort(&parsed.device_path.raw_device_path);
        }

        Ok(())
    }

    fn reboot(&self, options: RebootOptions) -> Result<(), BootError> {
        if !Self::is_root() {
            return Err(BootError::PermissionDenied(
                "重启 macOS 需要管理员 (root) 权限。".to_string(),
            ));
        }

        let primary = if options.force {
            Command::new("/sbin/reboot").arg("-q").status()
        } else {
            Command::new("/sbin/shutdown").args(["-r", "now"]).status()
        };

        match primary {
            Ok(s) if s.success() => Ok(()),
            _ => {
                let fallback = if options.force {
                    Command::new("/sbin/shutdown").args(["-r", "now"]).status()
                } else {
                    Command::new("/sbin/reboot").status()
                };
                match fallback {
                    Ok(s) if s.success() => Ok(()),
                    Ok(s) => Err(BootError::SystemError(format!(
                        "触发 macOS 重启失败，退出码: {:?}",
                        s.code()
                    ))),
                    Err(e) => Err(BootError::SystemError(format!(
                        "无法调用 macOS 重启命令: {e}"
                    ))),
                }
            }
        }
    }
}
