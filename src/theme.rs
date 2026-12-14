use serde::{Deserialize, Serialize};
use webview2_com::Microsoft::Web::WebView2::Win32::COREWEBVIEW2_COLOR;

/// User-selected theme preference (matches Look in Search Design.swift).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Look {
    Light,
    Dark,
    #[default]
    System,
}

/// Resolved theme and accessibility state communicated to Win32 and Chrome UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThemeSnapshot {
    pub look: Look,
    pub is_dark: bool,
    pub high_contrast: bool,
    pub reduce_motion: bool,
    pub battery_saver: bool,
}

impl ThemeSnapshot {
    /// Resolves effective dark/light state using Windows system flags when `look == System`.
    pub fn resolve(look: Look, force_reduce_motion: bool) -> Self {
        let sys_dark = detect_system_dark_mode();
        let is_dark = match look {
            Look::Light => false,
            Look::Dark => true,
            Look::System => sys_dark,
        };
        Self {
            look,
            is_dark,
            high_contrast: detect_high_contrast(),
            reduce_motion: force_reduce_motion || detect_reduce_motion(),
            battery_saver: detect_battery_saver(),
        }
    }

    /// Background RGB matching `ground` in Design.md (`#FFFFFF` light / `#1C1C1C` dark).
    pub fn ground_rgb(self) -> (u8, u8, u8) {
        if self.is_dark {
            (0x1C, 0x1C, 0x1C)
        } else {
            (0xFF, 0xFF, 0xFF)
        }
    }

    /// Frame RGB matching `frame` in Design.md (`#F4F4F4` light / `#131313` dark).
    pub fn frame_rgb(self) -> (u8, u8, u8) {
        if self.is_dark {
            (0x13, 0x13, 0x13)
        } else {
            (0xF4, 0xF4, 0xF4)
        }
    }

    /// Win32 COLORREF (0x00BBGGRR) for frame brush so initial paint avoids white flash.
    pub fn frame_colorref(self) -> u32 {
        let (r, g, b) = self.frame_rgb();
        u32::from(r) | (u32::from(g) << 8) | (u32::from(b) << 16)
    }

    /// WebView2 page controller default background color matching `ground` to prevent flash.
    pub fn webview_ground_color(self) -> COREWEBVIEW2_COLOR {
        let (r, g, b) = self.ground_rgb();
        COREWEBVIEW2_COLOR {
            A: 255,
            R: r,
            G: g,
            B: b,
        }
    }

    /// WebView2 Chrome UI background color (`A = 0` transparent when Liquid Glass mode is active).
    pub fn webview_chrome_color(self, glass_mode: bool) -> COREWEBVIEW2_COLOR {
        if glass_mode {
            COREWEBVIEW2_COLOR {
                A: 0,
                R: 0,
                G: 0,
                B: 0,
            }
        } else {
            self.webview_frame_color()
        }
    }

    /// WebView2 Chrome UI solid background color matching `frame`.
    pub fn webview_frame_color(self) -> COREWEBVIEW2_COLOR {
        let (r, g, b) = self.frame_rgb();
        COREWEBVIEW2_COLOR {
            A: 255,
            R: r,
            G: g,
            B: b,
        }
    }
}

#[cfg(windows)]
fn detect_system_dark_mode() -> bool {
    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
    use windows::core::w;

    let mut value: u32 = 1;
    let mut size: u32 = std::mem::size_of::<u32>() as u32;
    // SAFETY: `value` and `size` are valid stack locals of matching DWORD size.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some((&mut value as *mut u32).cast()),
            Some(&mut size),
        )
    };
    if status.is_ok() { value == 0 } else { false }
}

#[cfg(not(windows))]
fn detect_system_dark_mode() -> bool {
    false
}

#[cfg(windows)]
fn detect_high_contrast() -> bool {
    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_SZ, RegGetValueW};
    use windows::core::w;

    let mut buf = [0u16; 32];
    let mut size: u32 = (buf.len() * std::mem::size_of::<u16>()) as u32;
    // SAFETY: `buf` is a valid stack UTF-16 buffer of `size` bytes.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Control Panel\\Accessibility\\HighContrast"),
            w!("Flags"),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    if status.is_err() {
        return false;
    }
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    let flags_val: u32 = String::from_utf16_lossy(&buf[..len])
        .trim()
        .parse()
        .unwrap_or(0);
    (flags_val & 0x1) != 0
}

#[cfg(not(windows))]
fn detect_high_contrast() -> bool {
    false
}

#[cfg(windows)]
fn detect_reduce_motion() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{
        SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
    };
    use windows_core::BOOL;

    let mut animations_enabled = BOOL(1);
    // SAFETY: `animations_enabled` is a valid stack `BOOL` out-parameter.
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some((&mut animations_enabled as *mut BOOL).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    ok.is_ok() && !animations_enabled.as_bool()
}

#[cfg(not(windows))]
fn detect_reduce_motion() -> bool {
    false
}

#[cfg(windows)]
fn detect_battery_saver() -> bool {
    use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};

    let mut status = SYSTEM_POWER_STATUS::default();
    // SAFETY: `status` is a valid stack `SYSTEM_POWER_STATUS`.
    let ok = unsafe { GetSystemPowerStatus(&mut status) };
    ok.is_ok() && status.SystemStatusFlag == 1
}

#[cfg(not(windows))]
fn detect_battery_saver() -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_explicit_light_and_dark() {
        let light = ThemeSnapshot::resolve(Look::Light, false);
        assert!(!light.is_dark);
        assert_eq!(light.ground_rgb(), (0xFF, 0xFF, 0xFF));
        assert_eq!(light.frame_rgb(), (0xF4, 0xF4, 0xF4));

        let dark = ThemeSnapshot::resolve(Look::Dark, true);
        assert!(dark.is_dark);
        assert!(dark.reduce_motion);
        assert_eq!(dark.ground_rgb(), (0x1C, 0x1C, 0x1C));
        assert_eq!(dark.frame_rgb(), (0x13, 0x13, 0x13));
    }
}
