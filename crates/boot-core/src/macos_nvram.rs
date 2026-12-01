//! Cross-platform pure-Rust helpers for macOS `/usr/sbin/nvram` XML plist parsing,
//! `%xx` binary encoding, GUID-aware variable lookup, and error detection.

use crate::parser::{parse_boot_id, APPLE_BOOT_GUID_UPPER, EFI_GLOBAL_VARIABLE_GUID_UPPER};
use crate::BootError;
use std::collections::{BTreeSet, HashMap};

/// Encode raw bytes as macOS `nvram` `%xx` percent-escaped byte sequence.
pub fn encode_nvram_percent_bytes(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 3);
    for &b in bytes {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "%{b:02x}");
    }
    out
}

/// Detect whether stderr from `/usr/sbin/nvram` indicates the variable simply does not exist.
pub fn is_nvram_not_found_stderr(stderr: &str) -> bool {
    let lower = stderr.to_lowercase();
    lower.contains("data was not found")
        || lower.contains("not found")
        || lower.contains("does not exist")
        || lower.contains("e00002f0")
}

/// Look up a variable in an NVRAM map by `(GUID, name)`, matching GUID case-insensitively
/// and falling back to an unprefixed lookup for Apple's `7C436110-...` GUID.
pub fn lookup_guid_var<'a>(
    map: &'a HashMap<String, Vec<u8>>,
    guid_upper: &str,
    name: &str,
) -> Option<&'a [u8]> {
    let target_guid = guid_upper.trim().trim_matches(|c| c == '{' || c == '}');

    for (key, value) in map {
        if let Some((k_guid, k_name)) = key.split_once(':') {
            let clean_k_guid = k_guid.trim().trim_matches(|c| c == '{' || c == '}');
            if clean_k_guid.eq_ignore_ascii_case(target_guid) && k_name == name {
                return Some(value.as_slice());
            }
        }
    }

    if target_guid.eq_ignore_ascii_case(APPLE_BOOT_GUID_UPPER) {
        if let Some(value) = map.get(name) {
            return Some(value.as_slice());
        }
    }

    None
}

/// Discover all `BootXXXX` IDs present under `EFI_GLOBAL_VARIABLE_GUID` in an NVRAM map.
pub fn discover_boot_ids_from_nvram_map(map: &HashMap<String, Vec<u8>>) -> Vec<u16> {
    let mut ids = BTreeSet::new();
    for key in map.keys() {
        if let Some((guid, var_name)) = key.split_once(':') {
            let clean_guid = guid.trim().trim_matches(|c| c == '{' || c == '}');
            if clean_guid.eq_ignore_ascii_case(EFI_GLOBAL_VARIABLE_GUID_UPPER)
                && var_name.len() == 8
                && var_name.starts_with("Boot")
            {
                if let Ok(id) = parse_boot_id(&var_name[4..]) {
                    ids.insert(id);
                }
            }
        }
    }
    ids.into_iter().collect()
}

fn decode_base64(input: &str) -> Result<Vec<u8>, BootError> {
    fn val(b: u8) -> Option<u8> {
        match b {
            b'A'..=b'Z' => Some(b - b'A'),
            b'a'..=b'z' => Some(b - b'a' + 26),
            b'0'..=b'9' => Some(b - b'0' + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    }

    let cleaned: Vec<u8> = input
        .bytes()
        .filter(|b| !b.is_ascii_whitespace())
        .collect();

    if cleaned.is_empty() {
        return Ok(Vec::new());
    }
    if !cleaned.len().is_multiple_of(4) {
        return Err(BootError::ParseError(format!(
            "nvram plist <data> base64 length {} is not a multiple of 4",
            cleaned.len()
        )));
    }

    let mut out = Vec::with_capacity((cleaned.len() / 4) * 3);
    for (idx, chunk) in cleaned.chunks_exact(4).enumerate() {
        let is_last = idx + 1 == cleaned.len() / 4;
        let a = val(chunk[0]).ok_or_else(|| {
            BootError::ParseError("invalid base64 character in nvram <data>".to_string())
        })?;
        let b = val(chunk[1]).ok_or_else(|| {
            BootError::ParseError("invalid base64 character in nvram <data>".to_string())
        })?;

        match (chunk[2], chunk[3]) {
            (b'=', b'=') if is_last => {
                out.push((a << 2) | (b >> 4));
            }
            (c2, b'=') if is_last => {
                let c = val(c2).ok_or_else(|| {
                    BootError::ParseError("invalid base64 character in nvram <data>".to_string())
                })?;
                out.push((a << 2) | (b >> 4));
                out.push((b << 4) | (c >> 2));
            }
            (c2, c3) => {
                let c = val(c2).ok_or_else(|| {
                    BootError::ParseError("invalid base64 character in nvram <data>".to_string())
                })?;
                let d = val(c3).ok_or_else(|| {
                    BootError::ParseError("invalid base64 character in nvram <data>".to_string())
                })?;
                out.push((a << 2) | (b >> 4));
                out.push((b << 4) | (c >> 2));
                out.push((c << 6) | d);
            }
        }
    }

    Ok(out)
}

fn unescape_xml(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
}

fn skip_xml_trivia(mut s: &str) -> &str {
    loop {
        s = s.trim_start();
        if let Some(rest) = s.strip_prefix("<!--") {
            if let Some(end) = rest.find("-->") {
                s = &rest[end + 3..];
                continue;
            }
            return "";
        }
        if let Some(rest) = s.strip_prefix("<?") {
            if let Some(end) = rest.find("?>") {
                s = &rest[end + 2..];
                continue;
            }
            return "";
        }
        if let Some(rest) = s.strip_prefix("<!") {
            if let Some(end) = rest.find('>') {
                s = &rest[end + 1..];
                continue;
            }
            return "";
        }
        return s;
    }
}

fn parse_plist_value(input: &str) -> Result<(Vec<u8>, &str), BootError> {
    let s = skip_xml_trivia(input);
    if let Some(rest) = s.strip_prefix("<data/>").or_else(|| s.strip_prefix("<data />")) {
        return Ok((Vec::new(), rest));
    }
    if let Some(rest) = s.strip_prefix("<data>") {
        let end = rest
            .find("</data>")
            .ok_or_else(|| BootError::ParseError("unclosed <data> in nvram plist".to_string()))?;
        let bytes = decode_base64(&rest[..end])?;
        return Ok((bytes, &rest[end + "</data>".len()..]));
    }
    if let Some(rest) = s
        .strip_prefix("<string/>")
        .or_else(|| s.strip_prefix("<string />"))
    {
        return Ok((Vec::new(), rest));
    }
    if let Some(rest) = s.strip_prefix("<string>") {
        let end = rest
            .find("</string>")
            .ok_or_else(|| BootError::ParseError("unclosed <string> in nvram plist".to_string()))?;
        let text = unescape_xml(&rest[..end]);
        return Ok((text.into_bytes(), &rest[end + "</string>".len()..]));
    }
    if let Some(rest) = s.strip_prefix("<integer>") {
        let end = rest.find("</integer>").ok_or_else(|| {
            BootError::ParseError("unclosed <integer> in nvram plist".to_string())
        })?;
        return Ok((
            rest[..end].trim().as_bytes().to_vec(),
            &rest[end + "</integer>".len()..],
        ));
    }
    if let Some(rest) = s.strip_prefix("<true/>").or_else(|| s.strip_prefix("<true />")) {
        return Ok((vec![1], rest));
    }
    if let Some(rest) = s
        .strip_prefix("<false/>")
        .or_else(|| s.strip_prefix("<false />"))
    {
        return Ok((vec![0], rest));
    }

    Err(BootError::ParseError(
        "unexpected value tag in nvram XML plist".to_string(),
    ))
}

/// Parse the XML plist output produced by `nvram -x -p` or `nvram -x <var>`.
pub fn parse_nvram_xml_plist(xml: &str) -> Result<HashMap<String, Vec<u8>>, BootError> {
    let mut s = skip_xml_trivia(xml);
    if let Some(plist_pos) = s.find("<plist") {
        let after_tag = &s[plist_pos..];
        let gt = after_tag
            .find('>')
            .ok_or_else(|| BootError::ParseError("malformed <plist> tag".to_string()))?;
        s = skip_xml_trivia(&after_tag[gt + 1..]);
    }

    if s.starts_with("<dict/>") || s.starts_with("<dict />") {
        return Ok(HashMap::new());
    }

    let Some(dict_start) = s.find("<dict>") else {
        return Err(BootError::ParseError(
            "nvram XML plist missing root <dict>".to_string(),
        ));
    };
    let mut cur = &s[dict_start + "<dict>".len()..];
    let mut out = HashMap::new();

    loop {
        cur = skip_xml_trivia(cur);
        if cur.is_empty() {
            return Err(BootError::ParseError(
                "unclosed <dict> in nvram XML plist".to_string(),
            ));
        }
        if cur.starts_with("</dict>") {
            break;
        }
        let Some(after_key_open) = cur.strip_prefix("<key>") else {
            return Err(BootError::ParseError(
                "expected <key> inside nvram plist <dict>".to_string(),
            ));
        };
        let key_end = after_key_open
            .find("</key>")
            .ok_or_else(|| BootError::ParseError("unclosed <key> in nvram plist".to_string()))?;
        let key = unescape_xml(after_key_open[..key_end].trim());
        let after_key = &after_key_open[key_end + "</key>".len()..];
        let (val, rest) = parse_plist_value(after_key)?;
        out.insert(key, val);
        cur = rest;
    }

    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::{OPENCORE_VENDOR_GUID_UPPER, encode_u16_le};

    #[test]
    fn parses_nvram_xml_plist_with_data_and_strings() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>8BE4DF61-93CA-11D2-AA0D-00E098032B8C:BootCurrent</key>
	<data>
	gAA=
	</data>
	<key>8be4df61-93ca-11d2-aa0d-00e098032b8c:BootOrder</key>
	<data>gAABAAIA</data>
	<key>4D1FDA02-38C7-4A6A-9CC6-4BCCA8B30102:opencore-version</key>
	<data>REJHLTEwOS0yMDI2LTEwLTIxAA==</data>
	<key>efi-boot-next-data</key>
	<data>BwA=</data>
	<key>boot-args</key>
	<string>-v keepsyms=1</string>
</dict>
</plist>"#;

        let map = parse_nvram_xml_plist(xml).expect("valid nvram plist");
        assert_eq!(
            lookup_guid_var(&map, EFI_GLOBAL_VARIABLE_GUID_UPPER, "BootCurrent"),
            Some(&[0x80, 0x00][..])
        );
        assert_eq!(
            lookup_guid_var(&map, EFI_GLOBAL_VARIABLE_GUID_UPPER, "BootOrder"),
            Some(&[0x80, 0x00, 0x01, 0x00, 0x02, 0x00][..])
        );
        assert_eq!(
            lookup_guid_var(&map, OPENCORE_VENDOR_GUID_UPPER, "opencore-version"),
            Some(&b"DBG-109-2026-10-21\0"[..])
        );
        // Unprefixed Apple Boot GUID variable lookup
        assert_eq!(
            lookup_guid_var(&map, APPLE_BOOT_GUID_UPPER, "efi-boot-next-data"),
            Some(&[0x07, 0x00][..])
        );
        assert_eq!(
            lookup_guid_var(&map, APPLE_BOOT_GUID_UPPER, "boot-args"),
            Some(&b"-v keepsyms=1"[..])
        );
    }

    #[test]
    fn parses_empty_dict_and_rejects_malformed_plist() {
        let empty = "<plist version=\"1.0\"><dict/></plist>";
        assert!(parse_nvram_xml_plist(empty).unwrap().is_empty());
        assert!(parse_nvram_xml_plist("not xml").is_err());
        assert!(parse_nvram_xml_plist("<plist><dict><key>a</key><data>!!!</data></dict></plist>").is_err());
    }

    #[test]
    fn encodes_percent_bytes_and_discovers_boot_ids() {
        assert_eq!(encode_nvram_percent_bytes(&encode_u16_le(0x0080)), "%80%00");
        assert_eq!(encode_nvram_percent_bytes(&[0x01, 0xAB, 0x00]), "%01%ab%00");

        let mut map = HashMap::new();
        map.insert(
            "8BE4DF61-93CA-11D2-AA0D-00E098032B8C:Boot0080".to_string(),
            vec![1],
        );
        map.insert(
            "8be4df61-93ca-11d2-aa0d-00e098032b8c:Boot0001".to_string(),
            vec![2],
        );
        map.insert(
            "8BE4DF61-93CA-11D2-AA0D-00E098032B8C:BootOrder".to_string(),
            vec![3],
        );
        map.insert(
            "4D1FDA02-38C7-4A6A-9CC6-4BCCA8B30102:Boot0099".to_string(),
            vec![4],
        );

        assert_eq!(discover_boot_ids_from_nvram_map(&map), vec![0x0001, 0x0080]);
    }

    #[test]
    fn detects_nvram_not_found_stderr() {
        assert!(is_nvram_not_found_stderr(
            "nvram: Error getting variable - 'BootNext': (iokit/common) data was not found"
        ));
        assert!(is_nvram_not_found_stderr("Error: (iokit/common) e00002f0"));
        assert!(!is_nvram_not_found_stderr(
            "nvram: Error setting variable - 'BootNext': (iokit/common) not privileged"
        ));
    }
}
