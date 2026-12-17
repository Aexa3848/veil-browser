use std::collections::HashSet;
use std::sync::LazyLock;

static BLOCKED_DOMAINS: LazyLock<HashSet<&'static str>> = LazyLock::new(|| {
    HashSet::from([
        // Advertising & Ad Exchanges
        "doubleclick.net",
        "googlesyndication.com",
        "googleadservices.com",
        "adservice.google.com",
        "adnxs.com",
        "adsrvr.org",
        "adform.net",
        "criteo.com",
        "criteo.net",
        "outbrain.com",
        "taboola.com",
        "rubiconproject.com",
        "pubmatic.com",
        "openx.net",
        "casalemedia.com",
        "moatads.com",
        "teads.tv",
        "smartadserver.com",
        "advertising.com",
        "adroll.com",
        "popads.net",
        "propellerads.com",
        // Analytics, Pixels & Fingerprinting Telemetry
        "google-analytics.com",
        "googletagmanager.com",
        "googletagservices.com",
        "analytics.google.com",
        "mc.yandex.ru",
        "an.yandex.ru",
        "bs.yandex.ru",
        "yabs.yandex.ru",
        "connect.facebook.net",
        "pixel.facebook.com",
        "analytics.tiktok.com",
        "ads.tiktok.com",
        "bat.bing.com",
        "clarity.ms",
        "hotjar.com",
        "hotjar.io",
        "mixpanel.com",
        "amplitude.com",
        "segment.io",
        "segment.com",
        "fullstory.com",
        "logrocket.io",
        "mouseflow.com",
        "crazyegg.com",
        "quantserve.com",
        "scorecardresearch.com",
        "newrelic.com",
        "nr-data.net",
        "bugsnag.com",
        "appsflyer.com",
        "adjust.com",
        "branch.io",
        "fingerprintjs.com",
        "fpjs.io",
        "top-fwz1.mail.ru",
        "my.rtmark.net",
    ])
});

/// Normalizes a hostname (strips port and trailing dot, lowercases) and checks
/// whether the domain or any of its parent suffixes belongs to the tracker blocklist.
pub fn is_blocked_host(raw_host: &str) -> bool {
    let host_without_port = if raw_host.starts_with('[') {
        // IPv6 literal like [::1]:8080 — never in domain blocklist
        return false;
    } else {
        raw_host.split(':').next().unwrap_or(raw_host)
    };

    let clean = host_without_port.trim().trim_end_matches('.').to_ascii_lowercase();
    if clean.is_empty() {
        return false;
    }

    // Check exact match and every parent domain suffix (e.g. "stats.g.doubleclick.net" -> "doubleclick.net")
    let mut candidate = clean.as_str();
    loop {
        if BLOCKED_DOMAINS.contains(candidate) {
            return true;
        }
        match candidate.find('.') {
            Some(dot_idx) => {
                candidate = &candidate[dot_idx + 1..];
                if !candidate.contains('.') {
                    break;
                }
            }
            None => break,
        }
    }

    // Heuristic prefix check for common ad/telemetry subdomains
    if let Some(first_label) = clean.split('.').next()
        && matches!(
            first_label,
            "adserver" | "adservice" | "adsystem" | "telemetry" | "metrics-collector"
        )
    {
        return true;
    }

    false
}

pub fn blocklist_size() -> usize {
    BLOCKED_DOMAINS.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_exact_and_subdomains() {
        assert!(is_blocked_host("doubleclick.net"));
        assert!(is_blocked_host("stats.g.doubleclick.net:443"));
        assert!(is_blocked_host("MC.YANDEX.RU"));
        assert!(is_blocked_host("www.google-analytics.com."));
        assert!(is_blocked_host("telemetry.example-tracker.org"));
    }

    #[test]
    fn allows_regular_websites() {
        assert!(!is_blocked_host("duckduckgo.com"));
        assert!(!is_blocked_host("rust-lang.org:443"));
        assert!(!is_blocked_host("github.com"));
        assert!(!is_blocked_host("wikipedia.org"));
        assert!(!is_blocked_host("doubleclick.net.fakephish.example.org"));
        assert!(!is_blocked_host("[::1]:8080"));
    }
}
