use super::PrivacyMode;

pub fn allows_cloud_bridge(mode: PrivacyMode) -> bool {
    matches!(mode, PrivacyMode::Connected)
}

pub fn allows_external_generation(mode: PrivacyMode) -> bool {
    matches!(mode, PrivacyMode::Ephemeral | PrivacyMode::Connected)
}

/// Whether an outbound embedding call may leave the machine (#393, INTENT
/// rule 11). Kept separate from [`allows_external_generation`] although the
/// answers agree today, so a later ruling can move one without the other.
pub fn allows_external_embedding(mode: PrivacyMode) -> bool {
    matches!(mode, PrivacyMode::Ephemeral | PrivacyMode::Connected)
}

/// Whether `url` targets this machine, for the host-aware Strict gates
/// (#393 DD1 amended, R6.1). Loopback = the parsed URL host is `localhost`,
/// within `127.0.0.0/8`, or `::1`. String rules only, never a DNS lookup;
/// anything undecidable is NOT loopback (fail-closed).
pub(crate) fn is_loopback_url(url: &str) -> bool {
    let Ok(parsed) = reqwest::Url::parse(url) else {
        return false;
    };
    if !matches!(parsed.scheme(), "http" | "https") {
        return false;
    }
    let Some(host) = parsed.host_str() else {
        return false;
    };
    if host.eq_ignore_ascii_case("localhost") {
        return true;
    }
    let bare = host
        .strip_prefix('[')
        .and_then(|h| h.strip_suffix(']'))
        .unwrap_or(host);
    bare.parse::<std::net::IpAddr>()
        .is_ok_and(|ip| ip.is_loopback())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loopback_urls_are_recognised_by_string_rules_only() {
        for url in [
            "http://localhost:11434",
            "http://LocalHost:11434/",
            "http://127.0.0.1:11434",
            "http://127.9.8.7",
            "http://[::1]:11434",
            "https://localhost",
        ] {
            assert!(is_loopback_url(url), "{url} must be loopback");
        }
        // Remote, LAN, lookalike, and undecidable inputs all gate.
        for url in [
            "http://gpu-box:11434",
            "http://192.168.1.5:11434",
            "http://0.0.0.0:11434",
            "http://localhost.example.com",
            "http://127.0.0.1.example.com",
            "http://localhost@gpu-box:11434",
            "localhost:11434",
            "ftp://localhost",
            "",
        ] {
            assert!(!is_loopback_url(url), "{url} must NOT be loopback");
        }
    }

    #[test]
    fn strict_allows_neither_bridge_nor_external() {
        assert!(!allows_cloud_bridge(PrivacyMode::Strict));
        assert!(!allows_external_generation(PrivacyMode::Strict));
        assert!(!allows_external_embedding(PrivacyMode::Strict));
    }

    #[test]
    fn ephemeral_allows_external_not_bridge() {
        assert!(!allows_cloud_bridge(PrivacyMode::Ephemeral));
        assert!(allows_external_generation(PrivacyMode::Ephemeral));
        assert!(allows_external_embedding(PrivacyMode::Ephemeral));
    }

    #[test]
    fn connected_allows_both() {
        assert!(allows_cloud_bridge(PrivacyMode::Connected));
        assert!(allows_external_generation(PrivacyMode::Connected));
        assert!(allows_external_embedding(PrivacyMode::Connected));
    }
}
