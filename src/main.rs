#![cfg_attr(not(test), windows_subsystem = "windows")]

mod address;
mod app;
mod commands;
mod curtain;
mod error;
mod ipc;
mod reader;
mod session;
mod shield;
mod storage;
mod tabs;
mod theme;
mod webview;
mod window;
mod workspaces;

use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetMessageW, MSG, TranslateMessage,
};

use app::ProtonApp;
use error::Result;
use storage::DataPaths;
use theme::ThemeSnapshot;
use window::{
    WindowCallbacks, attach_callbacks, create_main_window, detach_callbacks,
    enable_per_monitor_dpi, show_window,
};

fn run() -> Result<()> {
    // SAFETY: Initializes COM apartment for Win32 and WebView2 on the UI thread.
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
    }
    enable_per_monitor_dpi();

    let force_portable = std::env::args().any(|arg| arg == "--portable");
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()));
    let paths = DataPaths::resolve(exe_dir.as_deref(), force_portable)?;

    let initial_settings =
        storage::read_json_with_backup::<storage::Settings>(&paths.settings_file())
            .unwrap_or_default();
    let initial_theme =
        ThemeSnapshot::resolve(initial_settings.look, initial_settings.reduce_animations);

    let hwnd = create_main_window(initial_theme, initial_settings.glass_mode)?;
    let mut app = Box::new(ProtonApp::initialize(hwnd, paths));
    let raw_ptr: *mut ProtonApp = &mut *app;
    attach_callbacks(hwnd, raw_ptr as *mut dyn WindowCallbacks);

    show_window(hwnd);

    let mut msg = MSG::default();
    loop {
        app.process_host_messages();
        // SAFETY: Standard Win32 message pump on STA thread.
        let ret = unsafe { GetMessageW(&mut msg, None, 0, 0).0 };
        if ret <= 0 {
            break;
        }
        // SAFETY: Dispatches translated message to registered window procedure.
        unsafe {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }

    detach_callbacks(hwnd);
    drop(app);
    // SAFETY: Paired COM uninitialization on exit.
    unsafe {
        CoUninitialize();
    }
    Ok(())
}

fn main() {
    if let Err(err) = run() {
        eprintln!("Proton failed to start: {err}");
        std::process::exit(1);
    }
}
