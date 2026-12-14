use std::collections::{HashMap, HashSet};

use url::Url;

const BUILTIN_RULES: &str = include_str!("../assets/shield_rules.txt");

/// Network & cosmetic ad/tracker blocker ported from Search Shield.swift + custom filter support.
#[derive(Debug, Clone)]
pub struct ShieldEngine {
    pub enabled: bool,
    pub blocked_domains: HashSet<String>,
    pub generic_cosmetic: Vec<String>,
    pub site_cosmetic: HashMap<String, Vec<String>>,
    pub paused_hosts: HashSet<String>,
    pub blocked_counts: HashMap<u64, u64>,
}

impl Default for ShieldEngine {
    fn default() -> Self {
        Self::new(true, &[], "")
    }
}

impl ShieldEngine {
    /// Builds engine from built-in rules plus optional user custom EasyList/hosts filter text.
    pub fn new(enabled: bool, paused_hosts: &[String], custom_filters: &str) -> Self {
        let mut engine = Self {
            enabled,
            blocked_domains: HashSet::new(),
            generic_cosmetic: Vec::new(),
            site_cosmetic: HashMap::new(),
            paused_hosts: paused_hosts
                .iter()
                .filter_map(|h| normalize_host(h))
                .collect(),
            blocked_counts: HashMap::new(),
        };
        engine.parse_builtin(BUILTIN_RULES);
        engine.parse_custom(custom_filters);
        engine
    }

    pub fn reload_custom(&mut self, custom_filters: &str) {
        self.blocked_domains.clear();
        self.generic_cosmetic.clear();
        self.site_cosmetic.clear();
        self.parse_builtin(BUILTIN_RULES);
        self.parse_custom(custom_filters);
    }

    fn parse_builtin(&mut self, text: &str) {
        for raw in text.lines() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some(domain) = line.strip_prefix("domain:") {
                if let Some(clean) = normalize_host(domain) {
                    self.blocked_domains.insert(clean);
                }
            } else if let Some(selector) = line.strip_prefix("cosmetic:") {
                let sel = selector.trim();
                if !sel.is_empty() {
                    self.generic_cosmetic.push(sel.to_owned());
                }
            } else if let Some(spec) = line.strip_prefix("site-cosmetic:")
                && let Some((host, selector)) = spec.split_once('|')
                && let Some(clean_host) = normalize_host(host)
            {
                let sel = selector.trim();
                if !sel.is_empty() {
                    self.site_cosmetic
                        .entry(clean_host)
                        .or_default()
                        .push(sel.to_owned());
                }
            }
        }
    }

    /// Parses user EasyList (`||domain.com^`, `##selector`, `site.com##selector`) and hosts-file lines.
    pub fn parse_custom(&mut self, text: &str) {
        for raw in text.lines() {
            let line = raw.trim();
            if line.is_empty()
                || line.starts_with('!')
                || (line.starts_with('#') && !line.starts_with("##"))
                || line.starts_with('[')
            {
                continue;
            }
            // Exception rules `@@` are skipped safely for now; use pause per site instead.
            if line.starts_with("@@") {
                continue;
            }
            if let Some(selector) = line.strip_prefix("##") {
                let sel = selector.trim();
                if !sel.is_empty() {
                    self.generic_cosmetic.push(sel.to_owned());
                }
                continue;
            }
            if let Some((domains_part, selector)) = line.split_once("##") {
                let sel = selector.trim();
                if !sel.is_empty() && !domains_part.is_empty() {
                    for domain in domains_part.split(',') {
                        if let Some(clean) = normalize_host(domain.trim_start_matches('~')) {
                            self.site_cosmetic
                                .entry(clean)
                                .or_default()
                                .push(sel.to_owned());
                        }
                    }
                }
                continue;
            }
            // EasyList domain rule: `||tracker.example.com^` (with optional `$third-party`)
            if let Some(rest) = line.strip_prefix("||") {
                let domain_part = rest.split(['^', '/', '$']).next().unwrap_or_default();
                if let Some(clean) = normalize_host(domain_part)
                    && clean.contains('.')
                {
                    self.blocked_domains.insert(clean);
                }
                continue;
            }
            // Hosts file format: `0.0.0.0 ads.example.com` or `127.0.0.1 tracker.example.com`
            if let Some((ip, host_part)) = split_hosts_line(line)
                && (ip == "0.0.0.0" || ip == "127.0.0.1")
                && let Some(clean) = normalize_host(host_part)
                && clean != "localhost"
                && clean.contains('.')
            {
                self.blocked_domains.insert(clean);
            }
        }
    }

    pub fn is_paused_on(&self, host: Option<&str>) -> bool {
        let Some(host) = host.and_then(normalize_host) else {
            return false;
        };
        self.paused_hosts
            .iter()
            .any(|paused| host_matches_domain(&host, paused))
    }

    pub fn set_paused(&mut self, host: &str, paused: bool) -> bool {
        let Some(clean) = normalize_host(host) else {
            return false;
        };
        if paused {
            self.paused_hosts.insert(clean)
        } else {
            self.paused_hosts
                .retain(|h| !host_matches_domain(&clean, h));
            true
        }
    }

    pub fn record_blocked(&mut self, tab_id: u64) -> u64 {
        let count = self.blocked_counts.entry(tab_id).or_insert(0);
        *count = count.saturating_add(1);
        *count
    }

    pub fn reset_tab_count(&mut self, tab_id: u64) {
        self.blocked_counts.insert(tab_id, 0);
    }

    pub fn blocked_count(&self, tab_id: u64) -> u64 {
        self.blocked_counts.get(&tab_id).copied().unwrap_or(0)
    }

    /// Evaluates whether a subresource request should be blocked before leaving WebView2.
    pub fn should_block_request(&self, request_url: &str, page_url: Option<&str>) -> bool {
        if !self.enabled {
            return false;
        }
        let Ok(req) = Url::parse(request_url) else {
            return false;
        };
        if !matches!(req.scheme(), "http" | "https") {
            return false;
        }
        let Some(req_host) = req.host_str().and_then(normalize_host) else {
            return false;
        };

        let page_host = page_url
            .and_then(|u| Url::parse(u).ok())
            .and_then(|u| u.host_str().and_then(normalize_host));

        if let Some(ref ph) = page_host
            && self.is_paused_on(Some(ph))
        {
            return false;
        }

        // Special-case SoundCloud audio-ads endpoint from SoundCloudAds.swift.
        if req_host == "api-v2.soundcloud.com" && req.path().starts_with("/audio-ads") {
            return true;
        }

        let on_youtube = page_host.as_deref().is_some_and(is_youtube_host);
        if on_youtube {
            // Allow YouTube's blocker-test script so enforcement walls aren't triggered (YouTubeAds.swift).
            if req_host == "static.doubleclick.net"
                && req.path().starts_with("/instream/ad_status.js")
            {
                return false;
            }
            if is_youtube_host(&req_host) {
                let path = req.path();
                if path.starts_with("/api/stats/ads")
                    || path.starts_with("/pagead/")
                    || path.starts_with("/ptracking")
                    || path.starts_with("/get_midroll_info")
                    || path.starts_with("/youtubei/v1/player/ad_break")
                    || path.starts_with("/pcs/activeview")
                    || (path.starts_with("/api/stats/qoe")
                        && req.query().is_some_and(|q| q.contains("adformat=")))
                {
                    return true;
                }
            }
            if req_host == "imasdk.googleapis.com"
                || ((req_host == "google.com" || req_host.ends_with(".google.com"))
                    && req.path().starts_with("/pagead/"))
            {
                return true;
            }
        }

        // First-party requests stay untouched unless explicitly matched above.
        if let Some(ref ph) = page_host
            && is_same_site(&req_host, ph)
        {
            return false;
        }

        domain_in_set(&req_host, &self.blocked_domains)
    }

    /// Builds cosmetic hiding stylesheet for a host, or empty string when disabled/paused.
    pub fn cosmetic_css_for_host(&self, host: Option<&str>) -> String {
        if !self.enabled || self.is_paused_on(host) {
            return String::new();
        }
        let mut selectors: Vec<&str> = self.generic_cosmetic.iter().map(String::as_str).collect();
        if let Some(clean_host) = host.and_then(normalize_host) {
            for (site, site_selectors) in &self.site_cosmetic {
                if host_matches_domain(&clean_host, site) {
                    selectors.extend(site_selectors.iter().map(String::as_str));
                }
            }
        }
        if selectors.is_empty() {
            return String::new();
        }
        // Individual `:is(...)` rules isolate invalid selectors from breaking others.
        let mut css = String::new();
        for sel in selectors {
            css.push_str(&format!(
                ":is({sel}):not(#proton-shield):not(#proton-shield) {{ display: none !important; }}\n"
            ));
        }
        css
    }
}

pub fn normalize_host(input: &str) -> Option<String> {
    let trimmed = input.trim().trim_matches('.').to_ascii_lowercase();
    if trimmed.is_empty() {
        return None;
    }
    let clean = trimmed.strip_prefix("www.").unwrap_or(&trimmed).to_owned();
    if clean.is_empty() { None } else { Some(clean) }
}

pub fn host_matches_domain(host: &str, domain: &str) -> bool {
    if host == domain {
        return true;
    }
    domain.contains('.') && host.ends_with(&format!(".{domain}"))
}

fn domain_in_set(host: &str, set: &HashSet<String>) -> bool {
    if set.contains(host) {
        return true;
    }
    let mut remainder = host;
    while let Some((_, tail)) = remainder.split_once('.') {
        if set.contains(tail) {
            return true;
        }
        remainder = tail;
    }
    false
}

fn is_same_site(a: &str, b: &str) -> bool {
    if a == b || a.ends_with(&format!(".{b}")) || b.ends_with(&format!(".{a}")) {
        return true;
    }
    registrable_tail(a) == registrable_tail(b)
}

fn registrable_tail(host: &str) -> &str {
    let mut dots = host.match_indices('.').map(|(idx, _)| idx).rev();
    let _last = dots.next();
    match dots.next() {
        Some(second_last) => &host[second_last + 1..],
        None => host,
    }
}

fn split_hosts_line(line: &str) -> Option<(&str, &str)> {
    let clean = line.split('#').next()?.trim();
    let mut parts = clean.split_whitespace();
    let ip = parts.next()?;
    let host = parts.next()?;
    Some((ip, host))
}

pub fn escape_js_template_literal(input: &str) -> String {
    input
        .replace('\\', "\\\\")
        .replace('`', "\\`")
        .replace('$', "\\$")
}

fn is_youtube_host(host: &str) -> bool {
    matches!(
        host,
        "youtube.com" | "m.youtube.com" | "music.youtube.com" | "youtube-nocookie.com"
    ) || host.ends_with(".youtube.com")
        || host.ends_with(".youtube-nocookie.com")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_third_party_trackers_but_allows_first_party_and_paused_sites() {
        let mut shield = ShieldEngine::default();
        assert!(shield.should_block_request(
            "https://pagead2.googlesyndication.com/pagead/js/adsbygoogle.js",
            Some("https://news.ycombinator.com/")
        ));
        assert!(!shield.should_block_request(
            "https://news.ycombinator.com/app.js",
            Some("https://news.ycombinator.com/")
        ));
        assert!(shield.should_block_request(
            "https://api-v2.soundcloud.com/audio-ads?x=1",
            Some("https://soundcloud.com/discover")
        ));

        shield.set_paused("news.ycombinator.com", true);
        assert!(!shield.should_block_request(
            "https://pagead2.googlesyndication.com/pagead/js/adsbygoogle.js",
            Some("https://news.ycombinator.com/")
        ));
    }

    #[test]
    fn parses_custom_easylist_and_hosts_rules() {
        let custom = "
            ! comment
            ||tracker.custom-ad.test^$third-party
            0.0.0.0 telemetry.bad.test
            ##.annoying-banner
            example.com##.promo-box
        ";
        let shield = ShieldEngine::new(true, &[], custom);
        assert!(shield.should_block_request(
            "https://sub.tracker.custom-ad.test/pixel.gif",
            Some("https://example.com/")
        ));
        assert!(shield.should_block_request(
            "https://telemetry.bad.test/collect",
            Some("https://example.com/")
        ));
        let css = shield.cosmetic_css_for_host(Some("www.example.com"));
        assert!(css.contains(".annoying-banner"));
        assert!(css.contains(".promo-box"));
    }

    #[test]
    fn handles_youtube_first_party_ads_and_keeps_video_requests() {
        let shield = ShieldEngine::default();
        assert!(shield.should_block_request(
            "https://www.youtube.com/youtubei/v1/player/ad_break?key=abc",
            Some("https://www.youtube.com/watch?v=dQw4w9WgXcQ")
        ));
        assert!(shield.should_block_request(
            "https://www.youtube.com/api/stats/qoe?adformat=15",
            Some("https://www.youtube.com/watch?v=dQw4w9WgXcQ")
        ));
        assert!(!shield.should_block_request(
            "https://www.youtube.com/youtubei/v1/player?prettyPrint=false",
            Some("https://www.youtube.com/watch?v=dQw4w9WgXcQ")
        ));
        assert!(!shield.should_block_request(
            "https://static.doubleclick.net/instream/ad_status.js",
            Some("https://www.youtube.com/watch?v=dQw4w9WgXcQ")
        ));
    }
}
