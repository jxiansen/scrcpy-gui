//! Parser for `adb mdns services`.
//!
//! Wireless debugging advertises two distinct service types: pairing and
//! connect. The UI must never offer a pairing endpoint to `adb connect` (or the
//! other way around), so the kind is part of the parsed model rather than a
//! string comparison at the call site.

use serde::{Deserialize, Serialize};

/// The ADB mDNS service families.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MdnsServiceKind {
    /// `_adb-tls-pairing._tcp` — pass this endpoint and a code to `adb pair`.
    Pairing,
    /// `_adb-tls-connect._tcp` — pass this endpoint to `adb connect`.
    Connect,
    /// Legacy `_adb._tcp` (pre-Android-11 wireless adb).
    Legacy,
    /// A service adb listed that this app has no use for.
    Other,
}

impl MdnsServiceKind {
    fn from_service_type(service_type: &str) -> Self {
        let lower = service_type.to_ascii_lowercase();
        if lower.contains("_adb-tls-pairing") {
            Self::Pairing
        } else if lower.contains("_adb-tls-connect") {
            Self::Connect
        } else if lower.contains("_adb._tcp") {
            Self::Legacy
        } else {
            Self::Other
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pairing => "pairing",
            Self::Connect => "connect",
            Self::Legacy => "legacy",
            Self::Other => "other",
        }
    }
}

/// One row of `adb mdns services`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct MdnsService {
    /// mDNS instance name, e.g. `adb-R5CT...-xyz._adb-tls-connect._tcp`.
    pub name: String,
    /// Service type column (`_adb-tls-connect._tcp`).
    pub service_type: String,
    /// `host:port`, or a bracketed IPv6 `[addr]:port`.
    pub address: String,
    pub kind: MdnsServiceKind,
}

impl MdnsService {
    /// The address to hand to `adb connect`/`adb pair`.
    pub fn endpoint(&self) -> &str {
        &self.address
    }

    pub fn is_pairing(&self) -> bool {
        self.kind == MdnsServiceKind::Pairing
    }

    pub fn is_connect(&self) -> bool {
        matches!(
            self.kind,
            MdnsServiceKind::Connect | MdnsServiceKind::Legacy
        )
    }

    /// Splits `host:port` or `[v6]:port` without allocating.
    pub fn host_port(&self) -> Option<(&str, u16)> {
        let address = self.address.strip_prefix('[').map_or_else(
            || self.address.as_str(),
            |rest| rest.split_once(']').map(|(host, _)| host).unwrap_or(rest),
        );
        let (host, port) = self.address.rsplit_once(':')?;
        let host = if address != self.address {
            address
        } else {
            host
        };
        let port = port.parse::<u16>().ok()?;
        (!host.is_empty()).then_some((host, port))
    }
}

/// Parses the complete stdout of `adb mdns services`.
///
/// Tolerates the header, tab-separated rows, multi-space fallback rows,
/// CRLF, malformed rows and duplicate advertisements. Empty output is an empty
/// list, not an error.
pub fn parse_mdns_services(output: &str) -> Vec<MdnsService> {
    let mut services = Vec::new();
    for raw_line in output.lines() {
        let line = raw_line.trim_end_matches('\r').trim();
        if line.is_empty() || is_header(line) {
            continue;
        }
        let Some(service) = parse_mdns_line(line) else {
            continue;
        };
        if !services.contains(&service) {
            services.push(service);
        }
    }
    services
}

/// Parses one non-header line.
pub fn parse_mdns_line(line: &str) -> Option<MdnsService> {
    let line = line.trim_end_matches('\r').trim();
    if line.is_empty() || is_header(line) {
        return None;
    }

    // Preferred form: exactly tab-separated columns.
    let (name, service_type, address): (String, String, String) = if line.contains('\t') {
        let columns: Vec<&str> = line.split('\t').map(str::trim).collect();
        if columns.len() < 3 {
            return None;
        }
        (
            columns[0].to_string(),
            columns[1].to_string(),
            columns[2].to_string(),
        )
    } else {
        // Some adb builds/terminals collapse tabs to runs of spaces. Find the
        // service-type token so a name containing spaces stays intact. The
        // instance name itself also ends with the service type, so this must
        // pick the *second* occurrence's token, not search the raw line.
        let tokens: Vec<&str> = line.split_whitespace().collect();
        let service_index = tokens
            .iter()
            .position(|token| token.starts_with("_adb") && token.contains("._tcp"))?;
        if service_index == 0 || service_index + 2 != tokens.len() {
            return None;
        }
        (
            tokens[..service_index].join(" "),
            tokens[service_index].to_string(),
            tokens[service_index + 1].to_string(),
        )
    };

    let name = name.trim();
    let service_type = service_type.trim();
    let address = address.trim();
    if name.is_empty() || service_type.is_empty() || address.is_empty() {
        return None;
    }
    // Reject obvious garbage rows rather than showing them as actionable.
    if !service_type.starts_with("_adb") || !address.contains(':') {
        return None;
    }
    let name = crate::text::sanitize_display_name(name)?;
    Some(MdnsService {
        name,
        service_type: service_type.to_string(),
        address: address.to_string(),
        kind: MdnsServiceKind::from_service_type(service_type),
    })
}

fn is_header(line: &str) -> bool {
    line.to_ascii_lowercase()
        .starts_with("list of discovered mdns services")
        || line.to_ascii_lowercase().starts_with("list of devices")
}

#[cfg(test)]
mod tests {
    use super::*;

    const MDNS_OUTPUT: &str = "List of discovered mdns services\r\n\
adb-R5CT30ABC-XyZ._adb-tls-pairing._tcp\t_adb-tls-pairing._tcp\t192.168.1.42:37123\r\n\
adb-R5CT30ABC-AbC._adb-tls-connect._tcp\t_adb-tls-connect._tcp\t192.168.1.42:39555\r\n\
adb-legacy._adb._tcp\t_adb._tcp\t192.168.1.42:5555\r\n\
adb-v6._adb-tls-connect._tcp\t_adb-tls-connect._tcp\t[fe80::1]:39555\r\n\
malformed row with too few columns\r\n\
another\t_bad\n";

    #[test]
    fn parses_pairing_connect_and_legacy() {
        let services = parse_mdns_services(MDNS_OUTPUT);
        assert_eq!(services.len(), 4);
        assert_eq!(services[0].kind, MdnsServiceKind::Pairing);
        assert!(services[0].is_pairing());
        assert_eq!(services[0].endpoint(), "192.168.1.42:37123");

        assert_eq!(services[1].kind, MdnsServiceKind::Connect);
        assert!(services[1].is_connect());
        assert_eq!(services[2].kind, MdnsServiceKind::Legacy);
        assert!(services[2].is_connect());
        assert_eq!(services[3].kind, MdnsServiceKind::Connect);
    }

    #[test]
    fn ipv6_address_keeps_brackets_and_splits_host_port() {
        let service = &parse_mdns_services(MDNS_OUTPUT)[3];
        assert_eq!(service.endpoint(), "[fe80::1]:39555");
        assert_eq!(service.host_port(), Some(("fe80::1", 39555)));
    }

    #[test]
    fn deduplicates_identical_rows() {
        let output = format!(
            "List of discovered mdns services\n{}\n{}\n",
            "adb-X\t_adb-tls-connect._tcp\t10.0.0.2:5555",
            "adb-X\t_adb-tls-connect._tcp\t10.0.0.2:5555"
        );
        assert_eq!(parse_mdns_services(&output).len(), 1);
    }

    #[test]
    fn empty_and_header_only_output_is_empty() {
        assert!(parse_mdns_services("").is_empty());
        assert!(parse_mdns_services("List of discovered mdns services\n").is_empty());
    }

    #[test]
    fn tolerates_collapsed_space_separators() {
        let output = "List of discovered mdns services\n\
            adb-R5CT30ABC-XyZ._adb-tls-connect._tcp    _adb-tls-connect._tcp    10.0.0.7:41234\n";
        let services = parse_mdns_services(output);
        assert_eq!(services.len(), 1);
        assert_eq!(services[0].name, "adb-R5CT30ABC-XyZ._adb-tls-connect._tcp");
        assert_eq!(services[0].address, "10.0.0.7:41234");
    }

    #[test]
    fn rejects_rows_missing_an_address_or_service_type() {
        assert_eq!(parse_mdns_line("adb-X\t_adb-tls-connect._tcp"), None);
        assert_eq!(parse_mdns_line("only-one-column"), None);
        assert_eq!(parse_mdns_line(""), None);
    }

    #[test]
    fn strips_bidi_controls_from_instance_names() {
        let service =
            parse_mdns_line("adb-\u{202e}evil\t_adb-tls-connect._tcp\t10.0.0.2:5555").unwrap();
        assert_eq!(service.name, "adb-evil");
    }

    #[test]
    fn service_kind_recognises_all_families() {
        assert_eq!(
            MdnsServiceKind::from_service_type("_ADB-TLS-PAIRING._TCP"),
            MdnsServiceKind::Pairing
        );
        assert_eq!(
            MdnsServiceKind::from_service_type("_adb-tls-connect._tcp"),
            MdnsServiceKind::Connect
        );
        assert_eq!(
            MdnsServiceKind::from_service_type("_adb._tcp"),
            MdnsServiceKind::Legacy
        );
        assert_eq!(
            MdnsServiceKind::from_service_type("_http._tcp"),
            MdnsServiceKind::Other
        );
    }
}
