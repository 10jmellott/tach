use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use url::{Host, Url};

/// Enforces PRD §9.3 strict local-first privacy: only loopback and private RFC1918/ULA LAN
/// endpoints are permitted for inference servers and local monitoring bridges.
pub fn validate_local_endpoint(raw_url: &str) -> Result<Url, String> {
    let trimmed = raw_url.trim();
    if trimmed.is_empty() {
        return Err("Endpoint URL cannot be empty.".to_string());
    }

    let parsed = Url::parse(trimmed).map_err(|e| format!("Invalid URL '{trimmed}': {e}"))?;

    match parsed.scheme() {
        "http" | "https" | "ws" | "wss" => {}
        other => {
            return Err(format!(
                "Unsupported URL scheme '{other}'. Only http, https, ws, and wss are allowed."
            ));
        }
    }

    let host = parsed
        .host()
        .ok_or_else(|| format!("URL '{trimmed}' must include a host."))?;

    if is_allowed_host(&host) {
        Ok(parsed)
    } else {
        Err(format!(
            "Blocked non-local host '{host}'. PRD §9.3 restricts network access to loopback (127.0.0.1 / ::1 / localhost) or private LAN addresses."
        ))
    }
}

fn is_allowed_host(host: &Host<&str>) -> bool {
    match host {
        Host::Domain(domain) => {
            let lower = domain.to_ascii_lowercase();
            lower == "localhost" || lower.ends_with(".local")
        }
        Host::Ipv4(ip) => is_local_ipv4(*ip),
        Host::Ipv6(ip) => is_local_ipv6(*ip),
    }
}

fn is_local_ipv4(ip: Ipv4Addr) -> bool {
    ip.is_loopback() || ip.is_private() || ip.is_link_local()
}

fn is_local_ipv6(ip: Ipv6Addr) -> bool {
    if ip.is_loopback() {
        return true;
    }
    if let Some(v4) = ip.to_ipv4_mapped() {
        return is_local_ipv4(v4);
    }
    let seg0 = ip.segments()[0];
    // Unique local address (fc00::/7) or link-local unicast (fe80::/10)
    (seg0 & 0xfe00) == 0xfc00 || (seg0 & 0xffc0) == 0xfe80
}

#[allow(dead_code)]
pub fn is_local_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_local_ipv4(v4),
        IpAddr::V6(v6) => is_local_ipv6(v6),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allows_loopback_and_localhost() {
        assert!(validate_local_endpoint("http://127.0.0.1:11434").is_ok());
        assert!(validate_local_endpoint("http://localhost:8188/system_stats").is_ok());
        assert!(validate_local_endpoint("ws://127.0.0.1:8188/ws?clientId=abc").is_ok());
        assert!(validate_local_endpoint("http://[::1]:1234/v1/models").is_ok());
    }

    #[test]
    fn allows_private_lan_and_mdns() {
        assert!(validate_local_endpoint("http://192.168.1.42:8188").is_ok());
        assert!(validate_local_endpoint("http://10.0.0.15:11434").is_ok());
        assert!(validate_local_endpoint("http://172.16.4.8:1234").is_ok());
        assert!(validate_local_endpoint("http://render-box.local:8188").is_ok());
    }

    #[test]
    fn rejects_public_hosts_and_invalid_schemes() {
        assert!(validate_local_endpoint("https://api.openai.com/v1/chat/completions").is_err());
        assert!(validate_local_endpoint("http://8.8.8.8:80").is_err());
        assert!(validate_local_endpoint("http://example.com").is_err());
        assert!(validate_local_endpoint("file:///etc/passwd").is_err());
        assert!(validate_local_endpoint("ftp://127.0.0.1/data").is_err());
    }
}
