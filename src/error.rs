use std::fmt;

/// Unified error type across Proton's domain logic, storage, and Win32/WebView2 host.
#[derive(Debug)]
pub enum ProtonError {
    Io(std::io::Error),
    Json(serde_json::Error),
    Url(url::ParseError),
    Windows(windows::core::Error),
    WebView2(webview2_com::Error),
    Message(String),
}

pub type Result<T> = std::result::Result<T, ProtonError>;

impl fmt::Display for ProtonError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(err) => write!(f, "I/O error: {err}"),
            Self::Json(err) => write!(f, "JSON error: {err}"),
            Self::Url(err) => write!(f, "URL error: {err}"),
            Self::Windows(err) => write!(f, "Windows error: {err}"),
            Self::WebView2(err) => write!(f, "WebView2 error: {err}"),
            Self::Message(msg) => f.write_str(msg),
        }
    }
}

impl std::error::Error for ProtonError {}

impl From<std::io::Error> for ProtonError {
    fn from(err: std::io::Error) -> Self {
        Self::Io(err)
    }
}

impl From<serde_json::Error> for ProtonError {
    fn from(err: serde_json::Error) -> Self {
        Self::Json(err)
    }
}

impl From<url::ParseError> for ProtonError {
    fn from(err: url::ParseError) -> Self {
        Self::Url(err)
    }
}

impl From<windows::core::Error> for ProtonError {
    fn from(err: windows::core::Error) -> Self {
        Self::Windows(err)
    }
}

impl From<windows::core::HRESULT> for ProtonError {
    fn from(err: windows::core::HRESULT) -> Self {
        Self::Windows(windows::core::Error::from(err))
    }
}

impl From<webview2_com::Error> for ProtonError {
    fn from(err: webview2_com::Error) -> Self {
        Self::WebView2(err)
    }
}

impl From<&str> for ProtonError {
    fn from(msg: &str) -> Self {
        Self::Message(msg.to_owned())
    }
}

impl From<String> for ProtonError {
    fn from(msg: String) -> Self {
        Self::Message(msg)
    }
}
