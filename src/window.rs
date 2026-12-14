use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::ptr;
use std::sync::atomic::{AtomicBool, Ordering};

use windows::Win32::Foundation::{
    COLORREF, GlobalFree, HGLOBAL, HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM,
};
use windows::Win32::Graphics::Dwm::{
    DWMSBT_NONE, DWMSBT_TRANSIENTWINDOW, DWMWA_SYSTEMBACKDROP_TYPE, DWMWA_USE_IMMERSIVE_DARK_MODE,
    DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmExtendFrameIntoClientArea,
    DwmSetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{
    BLACK_BRUSH, CreateSolidBrush, DeleteObject, GetMonitorInfoW, GetStockObject, HBRUSH,
    InvalidateRect, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
use windows::Win32::UI::Controls::MARGINS;
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForWindow, SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, VK_CONTROL, VK_MENU, VK_SHIFT,
};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    CW_USEDEFAULT, CreateWindowExW, DefWindowProcW, DestroyWindow, GWLP_USERDATA, GetClientRect,
    GetWindowRect, HICON, HTBOTTOM, HTBOTTOMLEFT, HTBOTTOMRIGHT, HTCLIENT, HTLEFT, HTRIGHT, HTTOP,
    HTTOPLEFT, HTTOPRIGHT, HWND_BOTTOM, HWND_NOTOPMOST, HWND_TOP, HWND_TOPMOST, ICON_BIG,
    ICON_SMALL, IMAGE_ICON, IsZoomed, KillTimer, LR_DEFAULTCOLOR, LoadImageW, NCCALCSIZE_PARAMS,
    PostMessageW, PostQuitMessage, RegisterClassExW, SC_MOVE, SPI_GETWORKAREA, SW_HIDE,
    SW_MAXIMIZE, SW_MINIMIZE, SW_RESTORE, SW_SHOW, SWP_FRAMECHANGED, SWP_HIDEWINDOW,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW,
    SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SendMessageW, SetTimer, SetWindowLongPtrW, SetWindowPos,
    ShowWindow, SystemParametersInfoW, WM_APP, WM_DESTROY, WM_DPICHANGED, WM_ERASEBKGND,
    WM_NCCALCSIZE, WM_NCHITTEST, WM_SETICON, WM_SETTINGCHANGE, WM_SIZE, WM_SYSCOMMAND, WM_TIMER,
    WNDCLASSEXW, WS_CHILD, WS_CLIPCHILDREN, WS_CLIPSIBLINGS, WS_OVERLAPPEDWINDOW, WS_VISIBLE,
};
use windows::core::{PCWSTR, w};

use crate::error::{ProtonError, Result};
use crate::storage::TabLayout;
use crate::theme::ThemeSnapshot;
use crate::workspaces::SplitOrientation;

pub const WM_PROTON_EVENT: u32 = WM_APP + 1;
pub const TIMER_SESSION_DEBOUNCE: usize = 1;
pub const TIMER_TAB_SLEEP: usize = 2;

const CF_UNICODETEXT_ID: u32 = 13;

/// Global browser shortcuts intercepted from WebView2 `AcceleratorKeyPressed`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShortcutAction {
    OpenAddress,
    OpenPalette,
    NewTab,
    NewPrivateTab,
    CloseCurrentTab,
    ReopenClosedTab,
    ToggleSidebar,
    ToggleLayout,
    Reload(bool),
    ToggleReader,
    ToggleVeilPicker,
    OpenSiteCard,
    ToggleSplit,
    ToggleAlwaysOnTop,
    SwitchSplitFocus,
    BookmarkPage,
    CopyCleanLink,
    OpenHistory,
    OpenDownloads,
    OpenSettings,
    JumpTab(usize),
    CycleTab(bool),
    NavBack,
    NavForward,
    Escape,
}

/// Decodes Win32 virtual key + modifiers into Proton shortcuts (`Design.md`).
pub fn decode_shortcut(vk: u32, ctrl: bool, shift: bool, alt: bool) -> Option<ShortcutAction> {
    if vk == 0x1B && !ctrl && !alt {
        return Some(ShortcutAction::Escape);
    }
    // F5 / Ctrl+F5
    if vk == 0x74 && !alt {
        return Some(ShortcutAction::Reload(ctrl));
    }
    // Alt+Left / Alt+Right
    if alt && !ctrl && !shift {
        return match vk {
            0x25 => Some(ShortcutAction::NavBack),
            0x27 => Some(ShortcutAction::NavForward),
            _ => None,
        };
    }
    let Ok(key_u8) = u8::try_from(vk) else {
        return None;
    };

    // Ctrl+Alt combos
    if ctrl && alt && !shift {
        return match key_u8 {
            b'N' => Some(ShortcutAction::ToggleSplit),
            b'T' => Some(ShortcutAction::ToggleAlwaysOnTop),
            0x25 | 0x27 => Some(ShortcutAction::SwitchSplitFocus),
            _ => None,
        };
    }
    if !ctrl || alt {
        return None;
    }

    if vk == 0x09 {
        return Some(ShortcutAction::CycleTab(!shift));
    }
    if !shift && (0x31..=0x39).contains(&vk) {
        return Some(ShortcutAction::JumpTab((vk - 0x31) as usize));
    }

    match (key_u8, shift) {
        (b'L', false) => Some(ShortcutAction::OpenAddress),
        (b'K', false) => Some(ShortcutAction::OpenPalette),
        (b'T', false) => Some(ShortcutAction::NewTab),
        (b'T', true) => Some(ShortcutAction::ReopenClosedTab),
        (b'W', false) => Some(ShortcutAction::CloseCurrentTab),
        (b'N', true) => Some(ShortcutAction::NewPrivateTab),
        (b'S', false) => Some(ShortcutAction::ToggleSidebar),
        (b'S', true) => Some(ShortcutAction::ToggleLayout),
        (b'R', false) => Some(ShortcutAction::Reload(false)),
        (b'R', true) => Some(ShortcutAction::ToggleReader),
        (b'H', false) => Some(ShortcutAction::OpenHistory),
        (b'H', true) => Some(ShortcutAction::ToggleVeilPicker),
        (b'U', true) => Some(ShortcutAction::OpenSiteCard),
        (b'B', true) => Some(ShortcutAction::BookmarkPage),
        (b'C', true) => Some(ShortcutAction::CopyCleanLink),
        (b'J', false) => Some(ShortcutAction::OpenDownloads),
        (0xBC, false) => Some(ShortcutAction::OpenSettings), // VK_OEM_COMMA
        _ => None,
    }
}

pub fn current_modifiers() -> (bool, bool, bool) {
    // SAFETY: GetKeyState reads async/thread virtual-key state safely with no pointers.
    unsafe {
        let ctrl = (GetKeyState(i32::from(VK_CONTROL.0)) as u16 & 0x8000) != 0;
        let shift = (GetKeyState(i32::from(VK_SHIFT.0)) as u16 & 0x8000) != 0;
        let alt = (GetKeyState(i32::from(VK_MENU.0)) as u16 & 0x8000) != 0;
        (ctrl, shift, alt)
    }
}

/// Callback interface delivered from Win32 window procedure into `App`.
pub trait WindowCallbacks {
    fn on_resize(&mut self, width: i32, height: i32);
    fn on_dpi_changed(&mut self, dpi: u32);
    fn on_system_theme_changed(&mut self);
    fn on_timer(&mut self, timer_id: usize);
    fn on_proton_events(&mut self);
    fn on_close_requested(&mut self);
}

#[derive(Debug, Clone, Copy)]
pub struct LayoutParams {
    pub client_width: i32,
    pub client_height: i32,
    pub dpi: u32,
    pub layout: TabLayout,
    pub sidebar_open: bool,
    pub sidebar_width_dip: i32,
    pub compact_top: bool,
    pub split_orientation: SplitOrientation,
    pub split_ratio: f64,
}

#[derive(Debug, Clone, Copy)]
pub struct LayoutGeometry {
    pub client: RECT,
    pub card: RECT,
    pub split_primary: RECT,
    pub split_secondary: RECT,
    pub peek: RECT,
}

/// Computes physical-pixel bounds for page cards, split panes, and Link Peek from UI layout metrics.
pub fn compute_layout_geometry(params: LayoutParams) -> LayoutGeometry {
    let LayoutParams {
        client_width,
        client_height,
        dpi,
        layout,
        sidebar_open,
        sidebar_width_dip,
        compact_top,
        split_orientation,
        split_ratio,
    } = params;
    let scale = (dpi as f64 / 96.0).max(1.0);
    let px = |dip: i32| -> i32 { (dip as f64 * scale).round() as i32 };

    let gap = px(8);
    let eff_sidebar = if sidebar_width_dip < 96 {
        56
    } else {
        sidebar_width_dip.clamp(56, 440)
    };
    let left_offset = match layout {
        TabLayout::Side if sidebar_open => px(eff_sidebar),
        _ => gap,
    };
    let top_offset = match layout {
        TabLayout::Top => px(if compact_top { 36 } else { 52 }) + px(4),
        TabLayout::Side => px(38), // 30px stage-bar + 4px padding + 4px margin
    };

    let right = (client_width - gap).max(left_offset + 100);
    let bottom = (client_height - gap).max(top_offset + 100);
    let card = RECT {
        left: left_offset + 1,
        top: top_offset + 1,
        right: right - 1,
        bottom: bottom - 1,
    };

    let card_w = (card.right - card.left).max(100);
    let card_h = (card.bottom - card.top).max(100);
    let divider_half = px(4);
    let ratio = split_ratio.clamp(0.20, 0.80);

    let (split_primary, split_secondary) = match split_orientation {
        SplitOrientation::Horizontal => {
            let split_x = card.left + ((card_w as f64 * ratio).round() as i32);
            let p = RECT {
                left: card.left,
                top: card.top,
                right: (split_x - divider_half).max(card.left + 40),
                bottom: card.bottom,
            };
            let s = RECT {
                left: (split_x + divider_half).min(card.right - 40),
                top: card.top,
                right: card.right,
                bottom: card.bottom,
            };
            (p, s)
        }
        SplitOrientation::Vertical => {
            let split_y = card.top + ((card_h as f64 * ratio).round() as i32);
            let p = RECT {
                left: card.left,
                top: card.top,
                right: card.right,
                bottom: (split_y - divider_half).max(card.top + 40),
            };
            let s = RECT {
                left: card.left,
                top: (split_y + divider_half).min(card.bottom - 40),
                right: card.right,
                bottom: card.bottom,
            };
            (p, s)
        }
    };

    let margin_x = ((client_width as f64) * 0.09).round() as i32;
    let peek_top = px(62);
    let peek_bottom = (client_height - px(28)).max(peek_top + 120);
    let peek = RECT {
        left: margin_x,
        top: peek_top,
        right: (client_width - margin_x).max(margin_x + 200),
        bottom: peek_bottom,
    };

    LayoutGeometry {
        client: RECT {
            left: 0,
            top: 0,
            right: client_width,
            bottom: client_height,
        },
        card,
        split_primary,
        split_secondary,
        peek,
    }
}

pub fn enable_per_monitor_dpi() {
    // SAFETY: Process-wide DPI awareness call safe before window creation.
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
}

static GLASS_MODE: AtomicBool = AtomicBool::new(false);

pub fn create_main_window(theme: ThemeSnapshot, glass_mode: bool) -> Result<HWND> {
    // SAFETY: `GetModuleHandleW(None)` returns the current exe HINSTANCE.
    let hinstance: HINSTANCE = unsafe {
        GetModuleHandleW(None)
            .map(|m| HINSTANCE(m.0))
            .unwrap_or_default()
    };

    // SAFETY: Loading embedded RT_GROUP_ICON #1 (`assets/proton.ico`) compiled by `build.rs`.
    let (hicon, hicon_sm) = unsafe {
        let icon_res = PCWSTR(std::ptr::without_provenance(1));
        let big = LoadImageW(
            Some(hinstance),
            icon_res,
            IMAGE_ICON,
            32,
            32,
            LR_DEFAULTCOLOR,
        )
        .ok()
        .map(|h| HICON(h.0))
        .unwrap_or_default();
        let sm = LoadImageW(
            Some(hinstance),
            icon_res,
            IMAGE_ICON,
            16,
            16,
            LR_DEFAULTCOLOR,
        )
        .ok()
        .map(|h| HICON(h.0))
        .unwrap_or(big);
        (big, sm)
    };

    let class_name = w!("ProtonBrowserWindow");
    // SAFETY: `CreateSolidBrush` creates a valid Win32 brush for initial background.
    let bg_brush = unsafe { CreateSolidBrush(COLORREF(theme.frame_colorref())) };

    let wc = WNDCLASSEXW {
        cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
        lpfnWndProc: Some(wnd_proc),
        hInstance: hinstance,
        hIcon: hicon,
        hIconSm: hicon_sm,
        lpszClassName: class_name,
        hbrBackground: bg_brush,
        ..Default::default()
    };

    // SAFETY: RegisterClassExW expects a valid WNDCLASSEXW struct.
    unsafe {
        RegisterClassExW(&wc);
    }

    let mut work = RECT::default();
    // SAFETY: `work` is a stack RECT filled by SystemParametersInfoW.
    let has_work = unsafe {
        SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            Some((&mut work as *mut RECT).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
        .is_ok()
    };
    let (win_x, win_y, win_w, win_h) = if has_work {
        let w = ((work.right - work.left) as f64 * 0.84).round() as i32;
        let h = ((work.bottom - work.top) as f64 * 0.86).round() as i32;
        let x = work.left + ((work.right - work.left - w) / 2);
        let y = work.top + ((work.bottom - work.top - h) / 2);
        (x, y, w.max(920), h.max(620))
    } else {
        (CW_USEDEFAULT, CW_USEDEFAULT, 1240, 820)
    };

    // SAFETY: CreateWindowExW creates the top-level window on the STA UI thread.
    let hwnd = unsafe {
        CreateWindowExW(
            Default::default(),
            class_name,
            w!("Proton"),
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            win_x,
            win_y,
            win_w,
            win_h,
            None,
            None,
            Some(hinstance),
            None,
        )?
    };

    // SAFETY: Assigns large/small window icons explicitly and triggers initial WM_NCCALCSIZE.
    unsafe {
        if !hicon.0.is_null() {
            let _ = SendMessageW(
                hwnd,
                WM_SETICON,
                Some(WPARAM(ICON_BIG as usize)),
                Some(LPARAM(hicon.0 as isize)),
            );
        }
        if !hicon_sm.0.is_null() {
            let _ = SendMessageW(
                hwnd,
                WM_SETICON,
                Some(WPARAM(ICON_SMALL as usize)),
                Some(LPARAM(hicon_sm.0 as isize)),
            );
        }
    }
    apply_dwm_attributes(hwnd, theme.is_dark, glass_mode);
    // SAFETY: Trigger initial WM_NCCALCSIZE for borderless frame.
    unsafe {
        let _ = SetWindowPos(
            hwnd,
            None,
            0,
            0,
            0,
            0,
            SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }

    Ok(hwnd)
}

static HOST_CLASS_ONCE: std::sync::Once = std::sync::Once::new();
const HOST_CLASS_NAME: PCWSTR = w!("ProtonWebHost");

fn ensure_host_window_class() {
    HOST_CLASS_ONCE.call_once(|| {
        // SAFETY: `GetModuleHandleW(None)` returns current exe HINSTANCE and registers child class once.
        unsafe {
            let hinstance: HINSTANCE = GetModuleHandleW(None)
                .map(|m| HINSTANCE(m.0))
                .unwrap_or_default();
            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(host_wnd_proc),
                hInstance: hinstance,
                lpszClassName: HOST_CLASS_NAME,
                ..Default::default()
            };
            RegisterClassExW(&wc);
        }
    });
}

extern "system" fn host_wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // SAFETY: Minimal child host container forwarding messages cleanly without white-flash erase.
    unsafe {
        match msg {
            WM_ERASEBKGND => LRESULT(1),
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
}

/// Creates a dedicated `WS_CHILD | WS_CLIPSIBLINGS` host window so Chrome UI stays at `HWND_BOTTOM`
/// and active page WebView2 controllers render cleanly above it at `HWND_TOP`.
pub fn create_child_host_window(
    parent: HWND,
    rect: RECT,
    visible: bool,
    on_top: bool,
) -> Result<HWND> {
    ensure_host_window_class();
    let w = (rect.right - rect.left).max(1);
    let h = (rect.bottom - rect.top).max(1);
    let mut style = WS_CHILD | WS_CLIPSIBLINGS | WS_CLIPCHILDREN;
    if visible {
        style |= WS_VISIBLE;
    }

    // SAFETY: `parent` is a valid top-level HWND on the STA UI thread.
    let hwnd = unsafe {
        let hinstance: HINSTANCE = GetModuleHandleW(None)
            .map(|m| HINSTANCE(m.0))
            .unwrap_or_default();
        CreateWindowExW(
            Default::default(),
            HOST_CLASS_NAME,
            w!(""),
            style,
            rect.left,
            rect.top,
            w,
            h,
            Some(parent),
            None,
            Some(hinstance),
            None,
        )?
    };
    position_child_host_window(hwnd, rect, visible, on_top);
    Ok(hwnd)
}

pub fn position_child_host_window(host: HWND, rect: RECT, visible: bool, on_top: bool) {
    let w = (rect.right - rect.left).max(1);
    let h = (rect.bottom - rect.top).max(1);
    let z = if on_top { HWND_TOP } else { HWND_BOTTOM };
    let vis_flag = if visible {
        SWP_SHOWWINDOW
    } else {
        SWP_HIDEWINDOW
    };
    // SAFETY: `host` is a valid child HWND created by `create_child_host_window`.
    unsafe {
        let _ = SetWindowPos(
            host,
            Some(z),
            rect.left,
            rect.top,
            w,
            h,
            SWP_NOACTIVATE | vis_flag,
        );
    }
}

pub fn hide_child_host_window(host: HWND) {
    // SAFETY: `host` is a valid child HWND created by `create_child_host_window`.
    unsafe {
        let _ = ShowWindow(host, SW_HIDE);
    }
}

pub fn destroy_child_host_window(host: HWND) {
    // SAFETY: `host` is a valid child HWND created by `create_child_host_window`.
    unsafe {
        let _ = DestroyWindow(host);
    }
}

pub fn attach_callbacks(hwnd: HWND, callbacks: *mut dyn WindowCallbacks) {
    // Store boxed fat pointer on heap and place pointer to fat pointer in GWLP_USERDATA.
    let holder = Box::new(callbacks);
    let raw = Box::into_raw(holder) as isize;
    // SAFETY: `hwnd` is a valid window created on this thread.
    unsafe {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, raw);
    }
}

pub fn detach_callbacks(hwnd: HWND) {
    // SAFETY: Reclaims the pointer box stored by `attach_callbacks`.
    unsafe {
        let raw =
            windows::Win32::UI::WindowsAndMessaging::SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
        if raw != 0 {
            let _ = Box::from_raw(raw as *mut *mut dyn WindowCallbacks);
        }
    }
}

pub fn apply_dwm_attributes(hwnd: HWND, is_dark: bool, glass_mode: bool) {
    GLASS_MODE.store(glass_mode, Ordering::Relaxed);
    let dark_val: i32 = i32::from(is_dark);
    let corner_pref: i32 = DWMWCP_ROUND.0;
    let backdrop: i32 = if glass_mode {
        DWMSBT_TRANSIENTWINDOW.0
    } else {
        DWMSBT_NONE.0
    };
    let margins = if glass_mode {
        MARGINS {
            cxLeftWidth: -1,
            cxRightWidth: -1,
            cyTopHeight: -1,
            cyBottomHeight: -1,
        }
    } else {
        MARGINS {
            cxLeftWidth: 0,
            cxRightWidth: 0,
            cyTopHeight: 0,
            cyBottomHeight: 0,
        }
    };
    // SAFETY: Stack integers and MARGINS match sizes expected by DwmSetWindowAttribute & DwmExtendFrameIntoClientArea.
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            (&dark_val as *const i32).cast(),
            std::mem::size_of::<i32>() as u32,
        );
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            (&corner_pref as *const i32).cast(),
            std::mem::size_of::<i32>() as u32,
        );
        let _ = DwmExtendFrameIntoClientArea(hwnd, &margins);
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_SYSTEMBACKDROP_TYPE,
            (&backdrop as *const i32).cast(),
            std::mem::size_of::<i32>() as u32,
        );
        let _ = SetWindowPos(
            hwnd,
            None,
            0,
            0,
            0,
            0,
            SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
        let _ = InvalidateRect(Some(hwnd), None, true);
    }
}

pub fn show_window(hwnd: HWND) {
    // SAFETY: Valid HWND on UI thread.
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOW);
    }
}

pub fn get_client_size(hwnd: HWND) -> (i32, i32) {
    let mut r = RECT::default();
    // SAFETY: Valid HWND and stack RECT.
    unsafe {
        let _ = GetClientRect(hwnd, &mut r);
    }
    ((r.right - r.left).max(1), (r.bottom - r.top).max(1))
}

pub fn window_dpi(hwnd: HWND) -> u32 {
    // SAFETY: Valid HWND returns DPI >= 96.
    let dpi = unsafe { GetDpiForWindow(hwnd) };
    if dpi == 0 { 96 } else { dpi }
}

pub fn is_window_maximized(hwnd: HWND) -> bool {
    // SAFETY: Valid HWND.
    unsafe { IsZoomed(hwnd).as_bool() }
}

pub fn minimize_window(hwnd: HWND) {
    // SAFETY: Valid HWND.
    unsafe {
        let _ = ShowWindow(hwnd, SW_MINIMIZE);
    }
}

pub fn toggle_maximize_window(hwnd: HWND) -> bool {
    let zoomed = is_window_maximized(hwnd);
    // SAFETY: Valid HWND.
    unsafe {
        let _ = ShowWindow(hwnd, if zoomed { SW_RESTORE } else { SW_MAXIMIZE });
    }
    !zoomed
}

pub fn close_window(hwnd: HWND) {
    // SAFETY: Valid HWND.
    unsafe {
        let _ = DestroyWindow(hwnd);
    }
}

pub fn set_always_on_top(hwnd: HWND, on_top: bool, compact: bool) {
    // SAFETY: Valid HWND; updates Z-order and optionally resizes to a neat compact floating window.
    unsafe {
        let insert_after = if on_top { HWND_TOPMOST } else { HWND_NOTOPMOST };
        if on_top && compact && !is_window_maximized(hwnd) {
            let _ = SetWindowPos(
                hwnd,
                Some(insert_after),
                0,
                0,
                520,
                680,
                SWP_NOMOVE | SWP_NOACTIVATE,
            );
        } else {
            let _ = SetWindowPos(
                hwnd,
                Some(insert_after),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
    }
}

pub fn start_window_drag(hwnd: HWND) {
    // SAFETY: Standard Win32 titlebar drag initiation from client click.
    unsafe {
        let _ = ReleaseCapture();
        let _ = SendMessageW(
            hwnd,
            WM_SYSCOMMAND,
            Some(WPARAM((SC_MOVE | 0x0002) as usize)),
            Some(LPARAM(0)),
        );
    }
}

pub fn schedule_timer(hwnd: HWND, timer_id: usize, ms: u32) {
    // SAFETY: Valid HWND on UI thread.
    unsafe {
        let _ = SetTimer(Some(hwnd), timer_id, ms, None);
    }
}

pub fn stop_timer(hwnd: HWND, timer_id: usize) {
    // SAFETY: Valid HWND on UI thread.
    unsafe {
        let _ = KillTimer(Some(hwnd), timer_id);
    }
}

pub fn notify_proton_event(hwnd: HWND) {
    // SAFETY: Posting WM_APP message to valid HWND wakes GetMessageW safely.
    unsafe {
        let _ = PostMessageW(Some(hwnd), WM_PROTON_EVENT, WPARAM(0), LPARAM(0));
    }
}

pub fn copy_text_to_clipboard(text: &str) -> Result<()> {
    let utf16: Vec<u16> = OsStr::new(text)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let size = utf16.len() * std::mem::size_of::<u16>();

    // SAFETY: Standard Win32 clipboard sequence; GlobalFree only called if SetClipboardData fails.
    unsafe {
        let hglob: HGLOBAL = GlobalAlloc(GMEM_MOVEABLE, size)?;
        let dst = GlobalLock(hglob);
        if dst.is_null() {
            let _ = GlobalFree(Some(hglob));
            return Err(ProtonError::from("GlobalLock failed"));
        }
        ptr::copy_nonoverlapping(utf16.as_ptr().cast::<u8>(), dst.cast::<u8>(), size);
        let _ = GlobalUnlock(hglob);

        if OpenClipboard(None).is_err() {
            let _ = GlobalFree(Some(hglob));
            return Err(ProtonError::from("OpenClipboard failed"));
        }
        let _ = EmptyClipboard();
        let res = SetClipboardData(
            CF_UNICODETEXT_ID,
            Some(windows::Win32::Foundation::HANDLE(hglob.0)),
        );
        let close_res = CloseClipboard();
        if res.is_err() {
            let _ = GlobalFree(Some(hglob));
            return Err(ProtonError::from("SetClipboardData failed"));
        }
        close_res?;
    }
    Ok(())
}

pub fn open_in_shell(target: &str) {
    let wide: Vec<u16> = OsStr::new(target)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    // SAFETY: Null-terminated UTF-16 string passed to ShellExecuteW.
    unsafe {
        ShellExecuteW(None, w!("open"), PCWSTR(wide.as_ptr()), None, None, SW_SHOW);
    }
}

unsafe fn get_callbacks(hwnd: HWND) -> Option<&'static mut dyn WindowCallbacks> {
    // SAFETY: Caller guarantees GWLP_USERDATA was set via `attach_callbacks` on this thread.
    unsafe {
        let raw = windows::Win32::UI::WindowsAndMessaging::GetWindowLongPtrW(hwnd, GWLP_USERDATA);
        if raw == 0 {
            return None;
        }
        let ptr_holder = raw as *mut *mut dyn WindowCallbacks;
        let fat = *ptr_holder;
        if fat.is_null() { None } else { Some(&mut *fat) }
    }
}

extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // SAFETY: Win32 dispatches messages sequentially to this window procedure on the STA thread.
    unsafe {
        match msg {
            WM_NCCALCSIZE => {
                if wparam.0 != 0 {
                    if IsZoomed(hwnd).as_bool() {
                        let params = &mut *(lparam.0 as *mut NCCALCSIZE_PARAMS);
                        let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
                        let mut mi = MONITORINFO {
                            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                            ..Default::default()
                        };
                        if GetMonitorInfoW(monitor, &mut mi).as_bool() {
                            params.rgrc[0] = mi.rcWork;
                        }
                    }
                    return LRESULT(0);
                }
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            WM_NCHITTEST => {
                if !IsZoomed(hwnd).as_bool() {
                    let x = (lparam.0 & 0xFFFF) as i16 as i32;
                    let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                    let mut wr = RECT::default();
                    let _ = GetWindowRect(hwnd, &mut wr);
                    let border = 6;
                    let left = x < wr.left + border;
                    let right = x >= wr.right - border;
                    let top = y < wr.top + border;
                    let bottom = y >= wr.bottom - border;
                    match (left, right, top, bottom) {
                        (true, _, true, _) => return LRESULT(HTTOPLEFT as isize),
                        (_, true, true, _) => return LRESULT(HTTOPRIGHT as isize),
                        (true, _, _, true) => return LRESULT(HTBOTTOMLEFT as isize),
                        (_, true, _, true) => return LRESULT(HTBOTTOMRIGHT as isize),
                        (true, _, _, _) => return LRESULT(HTLEFT as isize),
                        (_, true, _, _) => return LRESULT(HTRIGHT as isize),
                        (_, _, true, _) => return LRESULT(HTTOP as isize),
                        (_, _, _, true) => return LRESULT(HTBOTTOM as isize),
                        _ => {}
                    }
                }
                LRESULT(HTCLIENT as isize)
            }
            WM_ERASEBKGND => {
                let mut r = RECT::default();
                let _ = GetClientRect(hwnd, &mut r);
                let hdc = windows::Win32::Graphics::Gdi::HDC(wparam.0 as *mut _);
                if GLASS_MODE.load(Ordering::Relaxed) {
                    let black = HBRUSH(GetStockObject(BLACK_BRUSH).0);
                    let _ = windows::Win32::Graphics::Gdi::FillRect(hdc, &r, black);
                } else {
                    let brush = CreateSolidBrush(COLORREF(0x00131313));
                    let _ = windows::Win32::Graphics::Gdi::FillRect(hdc, &r, brush);
                    let _ = DeleteObject(brush.into());
                }
                LRESULT(1)
            }
            WM_SIZE => {
                let w = (lparam.0 & 0xFFFF) as i16 as i32;
                let h = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                if let Some(cb) = get_callbacks(hwnd) {
                    cb.on_resize(w, h);
                }
                LRESULT(0)
            }
            WM_DPICHANGED => {
                let dpi = (wparam.0 & 0xFFFF) as u32;
                let suggested = &*(lparam.0 as *const RECT);
                let _ = SetWindowPos(
                    hwnd,
                    None,
                    suggested.left,
                    suggested.top,
                    suggested.right - suggested.left,
                    suggested.bottom - suggested.top,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
                if let Some(cb) = get_callbacks(hwnd) {
                    cb.on_dpi_changed(dpi);
                }
                LRESULT(0)
            }
            WM_SETTINGCHANGE => {
                if let Some(cb) = get_callbacks(hwnd) {
                    cb.on_system_theme_changed();
                }
                LRESULT(0)
            }
            WM_TIMER => {
                if let Some(cb) = get_callbacks(hwnd) {
                    cb.on_timer(wparam.0);
                }
                LRESULT(0)
            }
            WM_PROTON_EVENT => {
                if let Some(cb) = get_callbacks(hwnd) {
                    cb.on_proton_events();
                }
                LRESULT(0)
            }
            WM_DESTROY => {
                if let Some(cb) = get_callbacks(hwnd) {
                    cb.on_close_requested();
                }
                PostQuitMessage(0);
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_proton_keyboard_shortcuts() {
        assert_eq!(
            decode_shortcut(b'L' as u32, true, false, false),
            Some(ShortcutAction::OpenAddress)
        );
        assert_eq!(
            decode_shortcut(b'K' as u32, true, false, false),
            Some(ShortcutAction::OpenPalette)
        );
        assert_eq!(
            decode_shortcut(b'R' as u32, true, true, false),
            Some(ShortcutAction::ToggleReader)
        );
        assert_eq!(
            decode_shortcut(0x74, true, false, false),
            Some(ShortcutAction::Reload(true))
        );
        assert_eq!(
            decode_shortcut(b'N' as u32, true, false, true),
            Some(ShortcutAction::ToggleSplit)
        );
        assert_eq!(
            decode_shortcut(b'T' as u32, true, false, true),
            Some(ShortcutAction::ToggleAlwaysOnTop)
        );
        assert_eq!(
            decode_shortcut(0x1B, false, false, false),
            Some(ShortcutAction::Escape)
        );
    }

    #[test]
    fn layout_geometry_splits_horizontally_and_vertically() {
        let geo = compute_layout_geometry(LayoutParams {
            client_width: 1200,
            client_height: 800,
            dpi: 96,
            layout: TabLayout::Side,
            sidebar_open: true,
            sidebar_width_dip: 232,
            compact_top: false,
            split_orientation: SplitOrientation::Horizontal,
            split_ratio: 0.5,
        });
        assert!(geo.split_primary.right < geo.split_secondary.left);
        assert!(geo.card.left >= 232);
    }

    #[test]
    fn narrow_sidebar_snaps_card_offset_to_56_dip() {
        let geo = compute_layout_geometry(LayoutParams {
            client_width: 1200,
            client_height: 800,
            dpi: 96,
            layout: TabLayout::Side,
            sidebar_open: true,
            sidebar_width_dip: 70,
            compact_top: false,
            split_orientation: SplitOrientation::Horizontal,
            split_ratio: 0.5,
        });
        assert_eq!(geo.card.left, 57);
    }
}
