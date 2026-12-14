use std::net::Ipv4Addr;
use std::path::Path;

use serde::{Deserialize, Serialize};
use url::Url;

/// Built-in and custom search engine choices (ported from Search Engine.swift).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum SearchEngine {
    #[default]
    Google,
    DuckDuckGo,
    Bing,
    Ecosia,
    Startpage,
    Kagi,
    Brave,
    Qwant,
    Custom,
}

impl SearchEngine {
    pub fn template(&self, custom_template: &str) -> String {
        match self {
            Self::Google => "https://www.google.com/search?q=%s".to_owned(),
            Self::DuckDuckGo => "https://duckduckgo.com/?q=%s".to_owned(),
            Self::Bing => "https://www.bing.com/search?q=%s".to_owned(),
            Self::Ecosia => "https://www.ecosia.org/search?q=%s".to_owned(),
            Self::Startpage => "https://www.startpage.com/sp/search?query=%s".to_owned(),
            Self::Kagi => "https://kagi.com/search?q=%s".to_owned(),
            Self::Brave => "https://search.brave.com/search?q=%s".to_owned(),
            Self::Qwant => "https://www.qwant.com/?q=%s".to_owned(),
            Self::Custom => normalize_custom_template(custom_template)
                .unwrap_or_else(|| "https://www.google.com/search?q=%s".to_owned()),
        }
    }

    pub fn search_url(&self, query: &str, custom_template: &str) -> Option<String> {
        let trimmed = query.trim();
        if trimmed.is_empty() {
            return None;
        }
        let template = self.template(custom_template);
        let encoded: String = url::form_urlencoded::byte_serialize(trimmed.as_bytes()).collect();
        Some(template.replace("%s", &encoded))
    }
}

fn normalize_custom_template(raw: &str) -> Option<String> {
    let mut text = raw.trim().replace("{searchTerms}", "%s");
    if text.is_empty() || !text.contains("%s") {
        return None;
    }
    if !text.contains("://") {
        text = format!("https://{text}");
    }
    let test_a = Url::parse(&text.replace("%s", "a")).ok()?;
    let test_b = Url::parse(&text.replace("%s", "b")).ok()?;
    let scheme = test_a.scheme();
    if (scheme == "http" || scheme == "https") && test_a.host_str()? == test_b.host_str()? {
        Some(text)
    } else {
        None
    }
}

/// Resolution result for omnibox / address input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AddressResolution {
    Navigate(String),
    Internal(String),
    ExternalApp(String),
    Search(String),
    Empty,
}

const INTERNAL_SCHEMES: &[&str] = &["http", "https", "file", "about", "data", "proton"];
const BLOCKED_SCHEMES: &[&str] = &["javascript", "vbscript", "blob"];
const LAN_TLDS: &[&str] = &[
    "local",
    "lan",
    "home",
    "home.arpa",
    "localdomain",
    "internal",
];

/// Resolves typed omnibox input into a safe URL, internal page, external app URI, or search URL.
pub fn resolve_input(
    typed: &str,
    engine: &SearchEngine,
    custom_template: &str,
) -> AddressResolution {
    let text = typed.trim();
    if text.is_empty() {
        return AddressResolution::Empty;
    }

    if let Some(url) = resolve_local_file_path(text) {
        return AddressResolution::Navigate(url);
    }

    if !text.contains(' ') {
        if let Some((scheme, _)) = text.split_once("://") {
            let lower = scheme.to_ascii_lowercase();
            if BLOCKED_SCHEMES.contains(&lower.as_str()) {
                return AddressResolution::Search(
                    engine.search_url(text, custom_template).unwrap_or_default(),
                );
            }
            if lower == "proton" {
                return AddressResolution::Internal(text.to_owned());
            }
            if INTERNAL_SCHEMES.contains(&lower.as_str())
                && let Ok(parsed) = Url::parse(text)
            {
                return AddressResolution::Navigate(
                    rewrite_reachable(&parsed).unwrap_or(parsed).to_string(),
                );
            }
            if is_valid_custom_scheme(&lower) && Url::parse(text).is_ok() {
                return AddressResolution::ExternalApp(text.to_owned());
            }
        }

        let lower_text = text.to_ascii_lowercase();
        if (lower_text.starts_with("about:") || lower_text.starts_with("data:"))
            && Url::parse(text).is_ok()
        {
            return AddressResolution::Navigate(text.to_owned());
        }
        if lower_text.starts_with("proton://") || lower_text.starts_with("proton:") {
            return AddressResolution::Internal(text.to_owned());
        }

        if let Some(url) = parse_host_url(text) {
            return AddressResolution::Navigate(rewrite_reachable(&url).unwrap_or(url).to_string());
        }
    }

    match engine.search_url(text, custom_template) {
        Some(url) => AddressResolution::Search(url),
        None => AddressResolution::Empty,
    }
}

/// Converts `0.0.0.0` dev-server URLs to `localhost` as in Address.swift.
pub fn rewrite_reachable(url: &Url) -> Option<Url> {
    if url.host_str() == Some("0.0.0.0") && matches!(url.scheme(), "http" | "https") {
        let mut cloned = url.clone();
        cloned.set_host(Some("localhost")).ok()?;
        return Some(cloned);
    }
    None
}

fn resolve_local_file_path(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let is_windows_drive = bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && (bytes[2] == b'\\' || bytes[2] == b'/');
    let is_unc = text.starts_with("\\\\");
    if !is_windows_drive && !is_unc {
        return None;
    }
    let path = Path::new(text);
    if path.is_file() {
        Url::from_file_path(path).ok().map(|u| u.to_string())
    } else {
        None
    }
}

fn parse_host_url(text: &str) -> Option<Url> {
    let head = text.split(['/', '?', '#']).next().unwrap_or_default();
    if head.is_empty() || head.contains('@') {
        return None;
    }
    if head.starts_with("[::1]") {
        return Url::parse(&format!("http://{text}")).ok();
    }
    let host = strip_port(head).to_ascii_lowercase();
    if !looks_like_host(&host) {
        return None;
    }
    let scheme = if is_local_host(&host) {
        "http"
    } else {
        "https"
    };
    Url::parse(&format!("{scheme}://{text}")).ok()
}

fn strip_port(head: &str) -> &str {
    if let Some((host, port)) = head.rsplit_once(':')
        && !port.is_empty()
        && port.bytes().all(|b| b.is_ascii_digit())
    {
        return host;
    }
    head
}

fn is_local_host(host: &str) -> bool {
    if host == "localhost"
        || host.ends_with(".localhost")
        || host == "127.0.0.1"
        || host == "0.0.0.0"
        || is_lan_name(host)
    {
        return true;
    }
    if let Ok(ip) = host.parse::<Ipv4Addr>() {
        return ip.is_private() || ip.is_loopback();
    }
    false
}

fn is_lan_name(host: &str) -> bool {
    LAN_TLDS
        .iter()
        .any(|tld| host == *tld || host.ends_with(&format!(".{tld}")))
}

fn looks_like_host(host: &str) -> bool {
    if host == "localhost" {
        return true;
    }
    if host.parse::<Ipv4Addr>().is_ok() {
        return true;
    }
    let labels: Vec<&str> = host.split('.').collect();
    if labels.len() < 2 {
        return false;
    }
    let valid_labels = labels.iter().all(|label| {
        !label.is_empty()
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label.chars().all(|c| c.is_alphanumeric() || c == '-')
    });
    if !valid_labels {
        return false;
    }
    let tld = labels[labels.len() - 1];
    tld.len() >= 2 && tld.chars().all(|c| c.is_alphabetic())
}

fn is_valid_custom_scheme(scheme: &str) -> bool {
    let mut chars = scheme.chars();
    matches!(chars.next(), Some(c) if c.is_ascii_alphabetic())
        && chars.all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c))
}

/// Returns true if URL is safe HTTPS or local internal page (maps to Design.md `safe`/`unsafe`).
pub fn is_secure_url(raw_url: &str) -> bool {
    let Ok(parsed) = Url::parse(raw_url) else {
        return false;
    };
    match parsed.scheme() {
        "https" | "proton" | "about" | "file" => true,
        "http" => parsed.host_str().is_some_and(|h| {
            let lower = h.to_ascii_lowercase();
            lower == "localhost" || lower == "127.0.0.1" || lower == "::1"
        }),
        _ => false,
    }
}

/// Short display title for a URL before document title loads (from `Address.pretty`).
pub fn pretty_url(raw_url: &str) -> String {
    let Ok(parsed) = Url::parse(raw_url) else {
        return raw_url.to_owned();
    };
    if let Some(host) = parsed.host_str() {
        let bare = host.strip_prefix("www.").unwrap_or(host);
        let path = parsed.path();
        if path.is_empty() || path == "/" {
            bare.to_owned()
        } else {
            format!("{bare}{path}")
        }
    } else {
        raw_url.to_owned()
    }
}

/// Editable short address string that re-parses back to the same page (from `Address.editable`).
#[cfg(test)]
pub fn editable_url(raw_url: &str) -> String {
    let Ok(parsed) = Url::parse(raw_url) else {
        return raw_url.to_owned();
    };
    let scheme = parsed.scheme();
    if scheme != "http" && scheme != "https" {
        return raw_url.to_owned();
    }
    let prefix = format!("{scheme}://");
    let Some(short) = raw_url.strip_prefix(&prefix) else {
        return raw_url.to_owned();
    };
    let candidate =
        if parsed.path() == "/" && parsed.query().is_none() && parsed.fragment().is_none() {
            short.strip_suffix('/').unwrap_or(short)
        } else {
            short
        };
    if let Some(rebuilt) = parse_host_url(candidate) {
        let rebuilt_str = rebuilt.as_str();
        if rebuilt_str == raw_url
            || rebuilt_str.trim_end_matches('/') == raw_url.trim_end_matches('/')
        {
            return candidate.to_owned();
        }
    }
    raw_url.to_owned()
}

const TRACKING_PARAMS: &[&str] = &[
    "fbclid", "gclid", "dclid", "gbraid", "wbraid", "msclkid", "yclid", "twclid", "ttclid",
    "mc_eid", "igshid", "igsh", "_hsenc", "_hsmi", "mkt_tok",
];

const SIGNATURE_PARAMS: &[&str] = &["x-amz-signature", "x-goog-signature", "signature", "sig"];

/// Strips tracking parameters while preserving functional parameters and signed URLs (`CleanLink.swift`).
pub fn clean_link(raw_url: &str) -> String {
    let Ok(mut parsed) = Url::parse(raw_url.trim()) else {
        return raw_url.to_owned();
    };
    if !matches!(parsed.scheme(), "http" | "https") {
        return raw_url.to_owned();
    }
    let Some(query) = parsed.query() else {
        return raw_url.to_owned();
    };
    if query.is_empty() {
        return raw_url.to_owned();
    }

    let host = parsed.host_str().unwrap_or_default().to_ascii_lowercase();
    let pieces: Vec<&str> = query.split('&').collect();
    let mut has_signature = false;
    let mut kept = Vec::with_capacity(pieces.len());

    for piece in &pieces {
        let raw_name = piece.split('=').next().unwrap_or_default();
        let decoded_name = url::form_urlencoded::parse(raw_name.as_bytes())
            .next()
            .map(|(k, _)| k.to_ascii_lowercase())
            .unwrap_or_else(|| raw_name.to_ascii_lowercase());
        if SIGNATURE_PARAMS.contains(&decoded_name.as_str()) {
            has_signature = true;
            break;
        }
        if !is_tracking_param(&decoded_name, &host) {
            kept.push(*piece);
        }
    }

    if has_signature || kept.len() == pieces.len() {
        return raw_url.to_owned();
    }

    if kept.is_empty() {
        parsed.set_query(None);
    } else {
        parsed.set_query(Some(&kept.join("&")));
    }
    parsed.to_string()
}

fn is_tracking_param(name: &str, host: &str) -> bool {
    if name.starts_with("utm_") || TRACKING_PARAMS.contains(&name) {
        return true;
    }
    if name == "si" {
        return ["youtube.com", "youtu.be", "spotify.com"]
            .iter()
            .any(|site| host == *site || host.ends_with(&format!(".{site}")));
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_domains_local_hosts_and_queries() {
        let engine = SearchEngine::Google;
        assert_eq!(
            resolve_input("example.com", &engine, ""),
            AddressResolution::Navigate("https://example.com/".to_owned())
        );
        assert_eq!(
            resolve_input("localhost:3000", &engine, ""),
            AddressResolution::Navigate("http://localhost:3000/".to_owned())
        );
        assert_eq!(
            resolve_input("http://0.0.0.0:8080/app", &engine, ""),
            AddressResolution::Navigate("http://localhost:8080/app".to_owned())
        );
        assert_eq!(
            resolve_input("192.168.1.50", &engine, ""),
            AddressResolution::Navigate("http://192.168.1.50/".to_owned())
        );
        assert_eq!(
            resolve_input("printer.local", &engine, ""),
            AddressResolution::Navigate("http://printer.local/".to_owned())
        );
        assert_eq!(
            resolve_input("hello world", &engine, ""),
            AddressResolution::Search("https://www.google.com/search?q=hello+world".to_owned())
        );
        assert_eq!(
            resolve_input("javascript:alert(1)", &engine, ""),
            AddressResolution::Search(
                "https://www.google.com/search?q=javascript%3Aalert%281%29".to_owned()
            )
        );
        assert_eq!(
            resolve_input("proton://settings", &engine, ""),
            AddressResolution::Internal("proton://settings".to_owned())
        );
    }

    #[test]
    fn clean_link_strips_trackers_but_keeps_functional_and_signed_urls() {
        assert_eq!(
            clean_link("https://example.com/post?id=42&utm_source=x&fbclid=123#top"),
            "https://example.com/post?id=42#top"
        );
        assert_eq!(
            clean_link("https://youtu.be/abc?si=sharetoken&t=10"),
            "https://youtu.be/abc?t=10"
        );
        assert_eq!(
            clean_link("https://example.com/file?X-Amz-Signature=deadbeef&utm_source=x"),
            "https://example.com/file?X-Amz-Signature=deadbeef&utm_source=x"
        );
    }

    #[test]
    fn editable_and_pretty_url_behave_cleanly() {
        assert_eq!(editable_url("https://example.com/"), "example.com");
        assert_eq!(editable_url("http://example.com/"), "http://example.com/");
        assert_eq!(
            pretty_url("https://www.rust-lang.org/learn"),
            "rust-lang.org/learn"
        );
    }
}
