use std::cell::RefCell;
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use serde::Deserialize;
use webview2_com::Microsoft::Web::WebView2::Win32::{
    COREWEBVIEW2_COLOR, COREWEBVIEW2_DOWNLOAD_STATE, COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED,
    COREWEBVIEW2_DOWNLOAD_STATE_INTERRUPTED, COREWEBVIEW2_KEY_EVENT_KIND,
    COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN, COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN,
    COREWEBVIEW2_SCROLLBAR_STYLE_FLUENT_OVERLAY, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
    CreateCoreWebView2EnvironmentWithOptions, ICoreWebView2, ICoreWebView2_4, ICoreWebView2_8,
    ICoreWebView2_13, ICoreWebView2_15, ICoreWebView2Controller, ICoreWebView2Controller2,
    ICoreWebView2DownloadOperation, ICoreWebView2Environment, ICoreWebView2Environment10,
    ICoreWebView2EnvironmentOptions, ICoreWebView2Profile7,
};
use webview2_com::{
    AcceleratorKeyPressedEventHandler, AddScriptToExecuteOnDocumentCreatedCompletedHandler,
    BrowserExtensionEnableCompletedHandler, BrowserExtensionRemoveCompletedHandler,
    BytesReceivedChangedEventHandler, CoreWebView2EnvironmentOptions,
    CreateCoreWebView2ControllerCompletedHandler, CreateCoreWebView2EnvironmentCompletedHandler,
    DocumentTitleChangedEventHandler, DownloadStartingEventHandler, ExecuteScriptCompletedHandler,
    FaviconChangedEventHandler, HistoryChangedEventHandler,
    IsDocumentPlayingAudioChangedEventHandler, NavigationCompletedEventHandler,
    NavigationStartingEventHandler, NewWindowRequestedEventHandler,
    ProfileAddBrowserExtensionCompletedHandler, ProfileGetBrowserExtensionsCompletedHandler,
    SourceChangedEventHandler, StateChangedEventHandler, WebMessageReceivedEventHandler,
    WebResourceRequestedEventHandler, take_pwstr,
};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_SHIFT};
use windows::Win32::UI::Shell::SHCreateMemStream;
use windows::core::{HSTRING, Interface, PCWSTR, PWSTR, w};
use windows_core::BOOL;

use crate::curtain::CurtainStore;
use crate::error::Result;
use crate::ipc::{HostEvent, UiCommand};
use crate::shield::{ShieldEngine, escape_js_template_literal};
use crate::storage::{DownloadRecord, DownloadState, ExtensionInfo, now_unix_secs};
use crate::window::{
    ShortcutAction, create_child_host_window, current_modifiers, decode_shortcut,
    destroy_child_host_window, hide_child_host_window, notify_proton_event,
    position_child_host_window,
};

const UI_INDEX_HTML: &str = include_str!("../ui/index.html");
const UI_STYLES_CSS: &str = include_str!("../ui/styles.css");
const UI_APP_JS: &str = include_str!("../ui/app.js");
const GOOGLE_SANS_WOFF2: &[u8] = include_bytes!("../assets/fonts/GoogleSans-Latin.woff2");
const PROTON_LOGO_PNG: &[u8] = include_bytes!("../assets/proton-logo.png");

pub const PEEK_VIRTUAL_TAB_ID: u64 = u64::MAX;

thread_local! {
    static MSG_QUEUE: RefCell<VecDeque<HostMsg>> = const { RefCell::new(VecDeque::new()) };
}

pub fn push_msg(hwnd: HWND, msg: HostMsg) {
    MSG_QUEUE.with(|q| q.borrow_mut().push_back(msg));
    notify_proton_event(hwnd);
}

pub fn drain_msgs() -> Vec<HostMsg> {
    MSG_QUEUE.with(|q| q.borrow_mut().drain(..).collect())
}

/// Messages produced asynchronously by WebView2 COM handlers on the STA UI thread.
pub enum HostMsg {
    EnvReady {
        profile_folder: String,
        env: ICoreWebView2Environment,
        is_default: bool,
    },
    ChromeReady {
        host_hwnd: HWND,
        controller: ICoreWebView2Controller,
        webview: ICoreWebView2,
    },
    TabReady {
        tab_id: u64,
        host_hwnd: HWND,
        controller: ICoreWebView2Controller,
        webview: ICoreWebView2,
        is_peek: bool,
    },
    TabSpawnFailed {
        tab_id: u64,
    },
    UiCommand(UiCommand),
    Shortcut(ShortcutAction),
    NavigationStarting {
        tab_id: u64,
        url: String,
    },
    NavigationCompleted {
        tab_id: u64,
        can_back: bool,
        can_forward: bool,
    },
    HistoryStateChanged {
        tab_id: u64,
        can_back: bool,
        can_forward: bool,
    },
    SourceChanged {
        tab_id: u64,
        url: String,
    },
    TitleChanged {
        tab_id: u64,
        title: String,
    },
    FaviconChanged {
        tab_id: u64,
        favicon: Option<String>,
    },
    AudioChanged {
        tab_id: u64,
        playing: bool,
    },
    ShieldBlocked {
        tab_id: u64,
        count: u64,
    },
    NewWindow {
        url: String,
        peek: bool,
    },
    PageVeilPicked {
        tab_id: u64,
        selector: String,
        label: String,
        note: String,
    },
    PageVeilStopped,
    DownloadUpdated(DownloadRecord),
    ExtensionsLoaded(Vec<ExtensionInfo>),
    ExtensionToast(String),
    InitError(String),
}

/// Lightweight shared state readable synchronously inside `WebResourceRequested` and `AcceleratorKeyPressed`.
pub struct SharedWebState {
    pub shield: ShieldEngine,
    pub curtain: CurtainStore,
    pub tab_urls: HashMap<u64, String>,
    pub overlay_active: bool,
    pub peek_open: bool,
    pub next_download_id: u64,
}

impl SharedWebState {
    pub fn new(shield: ShieldEngine, curtain: CurtainStore) -> Self {
        Self {
            shield,
            curtain,
            tab_urls: HashMap::new(),
            overlay_active: false,
            peek_open: false,
            next_download_id: 1,
        }
    }
}

#[derive(Default)]
struct WebTokens {
    accelerator: Option<i64>,
    web_message: Option<i64>,
    web_resource: Option<i64>,
    nav_starting: Option<i64>,
    nav_completed: Option<i64>,
    source_changed: Option<i64>,
    title_changed: Option<i64>,
    favicon_changed: Option<i64>,
    history_changed: Option<i64>,
    audio_changed: Option<i64>,
    new_window: Option<i64>,
    download_starting: Option<i64>,
    doc_script_id: Option<String>,
}

pub struct WebInstance {
    pub host_hwnd: HWND,
    pub is_chrome: bool,
    pub controller: ICoreWebView2Controller,
    pub webview: ICoreWebView2,
    tokens: WebTokens,
}

impl WebInstance {
    pub fn set_layout(&self, rect: RECT, visible: bool) {
        if !visible && !self.is_chrome {
            self.hide();
            return;
        }
        position_child_host_window(self.host_hwnd, rect, visible, !self.is_chrome);
        let local = RECT {
            left: 0,
            top: 0,
            right: (rect.right - rect.left).max(1),
            bottom: (rect.bottom - rect.top).max(1),
        };
        // SAFETY: Valid COM controller on UI STA thread.
        unsafe {
            let _ = self.controller.SetBounds(local);
            let _ = self.controller.SetIsVisible(visible);
            let _ = self.controller.NotifyParentWindowPositionChanged();
        }
    }

    pub fn hide(&self) {
        // SAFETY: Valid COM controller on UI STA thread.
        unsafe {
            let _ = self.controller.SetIsVisible(false);
        }
        hide_child_host_window(self.host_hwnd);
    }

    pub fn set_background_color(&self, color: COREWEBVIEW2_COLOR) {
        // SAFETY: Cast to ICoreWebView2Controller2 is safe; ignored if unsupported.
        unsafe {
            if let Ok(c2) = self.controller.cast::<ICoreWebView2Controller2>() {
                let _ = c2.SetDefaultBackgroundColor(color);
            }
        }
    }

    pub fn focus(&self) {
        use webview2_com::Microsoft::Web::WebView2::Win32::COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC;
        // SAFETY: Valid COM controller on UI STA thread.
        unsafe {
            let _ = self
                .controller
                .MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC);
        }
    }

    pub fn navigate(&self, url: &str) {
        let wide = HSTRING::from(url);
        // SAFETY: `wide` stays alive for the duration of synchronous COM `Navigate` call.
        unsafe {
            let _ = self.webview.Navigate(&wide);
        }
    }

    pub fn go_back(&self) {
        // SAFETY: Valid COM webview on UI thread.
        unsafe {
            let _ = self.webview.GoBack();
        }
    }

    pub fn go_forward(&self) {
        // SAFETY: Valid COM webview on UI thread.
        unsafe {
            let _ = self.webview.GoForward();
        }
    }

    pub fn reload(&self, hard: bool) {
        // SAFETY: Valid COM webview on UI thread.
        unsafe {
            if hard {
                let _ = self.webview.ExecuteScript(
                    w!("location.reload(true);"),
                    &ExecuteScriptCompletedHandler::create(Box::new(|_, _| Ok(()))),
                );
            } else {
                let _ = self.webview.Reload();
            }
        }
    }

    pub fn set_muted(&self, muted: bool) {
        // SAFETY: Cast to ICoreWebView2_8 is safe on Edge WebView2 >= 94.
        unsafe {
            if let Ok(wv8) = self.webview.cast::<ICoreWebView2_8>() {
                let _ = wv8.SetIsMuted(muted);
            }
        }
    }

    pub fn execute_script(&self, js: &str) {
        let wide = HSTRING::from(js);
        let handler = ExecuteScriptCompletedHandler::create(Box::new(|_, _| Ok(())));
        // SAFETY: `wide` is valid UTF-16 string during synchronous call.
        unsafe {
            let _ = self.webview.ExecuteScript(&wide, &handler);
        }
    }

    pub fn post_json<T: serde::Serialize>(&self, event: &T) {
        if let Ok(json) = serde_json::to_string(event) {
            let wide = HSTRING::from(json);
            // SAFETY: Valid COM webview on STA thread.
            unsafe {
                let _ = self.webview.PostWebMessageAsJson(&wide);
            }
        }
    }

    /// Updates the document-start injection script holding Shield cosmetic & Curtain hidden rules.
    pub fn update_document_start_script(&mut self, js: Option<String>) {
        // SAFETY: Valid COM webview on STA thread.
        unsafe {
            if let Some(old_id) = self.tokens.doc_script_id.take() {
                let wide_id = HSTRING::from(old_id);
                let _ = self
                    .webview
                    .RemoveScriptToExecuteOnDocumentCreated(&wide_id);
            }
            if let Some(script) = js {
                let wide = HSTRING::from(script);
                let wv = self.webview.clone();
                let handler = AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(
                    Box::new(move |err, id| {
                        let _ = (err, id, &wv);
                        Ok(())
                    }),
                );
                let _ = self
                    .webview
                    .AddScriptToExecuteOnDocumentCreated(&wide, &handler);
            }
        }
    }

    /// Revokes every registered event token and closes the WebView2 controller cleanly.
    pub fn close(self) {
        // SAFETY: Revokes tokens on the same STA thread before closing controller.
        unsafe {
            if let Some(tok) = self.tokens.accelerator {
                let _ = self.controller.remove_AcceleratorKeyPressed(tok);
            }
            if let Some(tok) = self.tokens.web_message {
                let _ = self.webview.remove_WebMessageReceived(tok);
            }
            if let Some(tok) = self.tokens.web_resource {
                let _ = self.webview.remove_WebResourceRequested(tok);
            }
            if let Some(tok) = self.tokens.nav_starting {
                let _ = self.webview.remove_NavigationStarting(tok);
            }
            if let Some(tok) = self.tokens.nav_completed {
                let _ = self.webview.remove_NavigationCompleted(tok);
            }
            if let Some(tok) = self.tokens.source_changed {
                let _ = self.webview.remove_SourceChanged(tok);
            }
            if let Some(tok) = self.tokens.title_changed {
                let _ = self.webview.remove_DocumentTitleChanged(tok);
            }
            if let Some(tok) = self.tokens.history_changed {
                let _ = self.webview.remove_HistoryChanged(tok);
            }
            if let Some(tok) = self.tokens.new_window {
                let _ = self.webview.remove_NewWindowRequested(tok);
            }
            if let Ok(wv4) = self.webview.cast::<ICoreWebView2_4>()
                && let Some(tok) = self.tokens.download_starting
            {
                let _ = wv4.remove_DownloadStarting(tok);
            }
            if let Ok(wv8) = self.webview.cast::<ICoreWebView2_8>()
                && let Some(tok) = self.tokens.audio_changed
            {
                let _ = wv8.remove_IsDocumentPlayingAudioChanged(tok);
            }
            if let Ok(wv15) = self.webview.cast::<ICoreWebView2_15>()
                && let Some(tok) = self.tokens.favicon_changed
            {
                let _ = wv15.remove_FaviconChanged(tok);
            }
            let _ = self.controller.Close();
        }
        destroy_child_host_window(self.host_hwnd);
    }
}

#[derive(Clone)]
pub struct PendingTabSpawn {
    pub tab_id: u64,
    pub url: String,
    pub is_private: bool,
    pub is_peek: bool,
    pub bg_color: COREWEBVIEW2_COLOR,
    pub bounds: RECT,
    pub visible: bool,
    pub muted: bool,
}

pub struct WebViewManager {
    pub hwnd: HWND,
    pub shared: Rc<RefCell<SharedWebState>>,
    pub environments: HashMap<String, ICoreWebView2Environment>,
    pub pending_env_creating: HashMap<String, bool>,
    pub pending_tabs: HashMap<String, Vec<PendingTabSpawn>>,
    pub spawning_tabs: HashSet<u64>,
    pub chrome: Option<WebInstance>,
    pub tabs: HashMap<u64, WebInstance>,
    pub peek: Option<WebInstance>,
}

impl WebViewManager {
    pub fn new(hwnd: HWND, shared: Rc<RefCell<SharedWebState>>) -> Self {
        Self {
            hwnd,
            shared,
            environments: HashMap::new(),
            pending_env_creating: HashMap::new(),
            pending_tabs: HashMap::new(),
            spawning_tabs: HashSet::new(),
            chrome: None,
            tabs: HashMap::new(),
            peek: None,
        }
    }

    pub fn ensure_environment(&mut self, profile_folder: &str, data_dir: &Path, is_default: bool) {
        if self.environments.contains_key(profile_folder)
            || self
                .pending_env_creating
                .get(profile_folder)
                .copied()
                .unwrap_or(false)
        {
            return;
        }
        self.pending_env_creating
            .insert(profile_folder.to_owned(), true);

        let hwnd = self.hwnd;
        let folder_name = profile_folder.to_owned();
        let wide_dir = HSTRING::from(data_dir.to_string_lossy().as_ref());

        let handler =
            CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(move |err, env| {
                if let Err(e) = err {
                    push_msg(
                        hwnd,
                        HostMsg::InitError(format!("WebView2 env failed: {e}")),
                    );
                    return Ok(());
                }
                if let Some(env) = env {
                    push_msg(
                        hwnd,
                        HostMsg::EnvReady {
                            profile_folder: folder_name.clone(),
                            env,
                            is_default,
                        },
                    );
                }
                Ok(())
            }));

        // SAFETY: Called on STA UI thread; `wide_dir` & `opts_iface` remain live across COM call.
        unsafe {
            let opts = CoreWebView2EnvironmentOptions::default();
            opts.set_are_browser_extensions_enabled(true);
            opts.set_scroll_bar_style(COREWEBVIEW2_SCROLLBAR_STYLE_FLUENT_OVERLAY);
            let opts_iface: ICoreWebView2EnvironmentOptions = opts.into();
            if let Err(e) =
                CreateCoreWebView2EnvironmentWithOptions(None, &wide_dir, &opts_iface, &handler)
            {
                push_msg(hwnd, HostMsg::InitError(format!("CreateEnv failed: {e}")));
            }
        }
    }

    pub fn spawn_chrome_ui(
        &self,
        env: &ICoreWebView2Environment,
        initial_rect: RECT,
    ) -> Result<()> {
        let hwnd = self.hwnd;
        let host_hwnd = create_child_host_window(hwnd, initial_rect, true, false)?;
        let handler = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(
            move |err, controller| {
                if let Err(e) = err {
                    destroy_child_host_window(host_hwnd);
                    push_msg(
                        hwnd,
                        HostMsg::InitError(format!("Chrome UI controller failed: {e}")),
                    );
                    return Ok(());
                }
                if let Some(controller) = controller {
                    // SAFETY: Retrieving CoreWebView2 from valid controller on STA thread.
                    if let Ok(webview) = unsafe { controller.CoreWebView2() } {
                        push_msg(
                            hwnd,
                            HostMsg::ChromeReady {
                                host_hwnd,
                                controller,
                                webview,
                            },
                        );
                        return Ok(());
                    }
                    // SAFETY: Releasing orphan controller when CoreWebView2 fetch fails.
                    unsafe {
                        let _ = controller.Close();
                    }
                }
                destroy_child_host_window(host_hwnd);
                Ok(())
            },
        ));
        // SAFETY: Valid environment & child `host_hwnd` on STA thread.
        let res = unsafe { env.CreateCoreWebView2Controller(host_hwnd, &handler) };
        if let Err(err) = res {
            destroy_child_host_window(host_hwnd);
            return Err(err.into());
        }
        Ok(())
    }

    pub fn wire_chrome_ui(
        &mut self,
        host_hwnd: HWND,
        controller: ICoreWebView2Controller,
        webview: ICoreWebView2,
        env: &ICoreWebView2Environment,
        bounds: RECT,
        bg_color: COREWEBVIEW2_COLOR,
    ) -> Result<()> {
        let mut tokens = WebTokens::default();
        let hwnd = self.hwnd;
        let shared = self.shared.clone();
        let env_clone = env.clone();

        position_child_host_window(host_hwnd, bounds, true, false);
        let local = RECT {
            left: 0,
            top: 0,
            right: (bounds.right - bounds.left).max(1),
            bottom: (bounds.bottom - bounds.top).max(1),
        };

        // SAFETY: Configuring Chrome UI WebView2 on STA thread.
        unsafe {
            if let Ok(c2) = controller.cast::<ICoreWebView2Controller2>() {
                let _ = c2.SetDefaultBackgroundColor(bg_color);
            }
            let _ = controller.SetBounds(local);
            let _ = controller.SetIsVisible(true);

            if let Ok(settings) = webview.Settings() {
                let _ = settings.SetAreDefaultContextMenusEnabled(false);
                let _ = settings.SetIsStatusBarEnabled(false);
                let _ = settings.SetIsZoomControlEnabled(false);
            }

            let _ = webview.AddWebResourceRequestedFilter(
                w!("https://proton.ui/*"),
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
            );

            let mut tok_res = 0i64;
            webview.add_WebResourceRequested(
                &WebResourceRequestedEventHandler::create(Box::new(move |_, args| {
                    if let Some(args) = args
                        && let Ok(req) = args.Request()
                    {
                        let mut uri_pwstr = PWSTR::null();
                        if req.Uri(&mut uri_pwstr).is_ok() {
                            let uri = take_pwstr(uri_pwstr);
                            let (bytes, headers): (&[u8], PCWSTR) = if uri.ends_with("/styles.css")
                            {
                                (
                                    UI_STYLES_CSS.as_bytes(),
                                    w!("Content-Type: text/css; charset=utf-8"),
                                )
                            } else if uri.ends_with("/app.js") {
                                (
                                    UI_APP_JS.as_bytes(),
                                    w!("Content-Type: application/javascript; charset=utf-8"),
                                )
                            } else if uri.ends_with("/fonts/GoogleSans.woff2") {
                                (GOOGLE_SANS_WOFF2, w!("Content-Type: font/woff2"))
                            } else if uri.ends_with("/assets/proton-logo.png") {
                                (PROTON_LOGO_PNG, w!("Content-Type: image/png"))
                            } else {
                                (
                                    UI_INDEX_HTML.as_bytes(),
                                    w!("Content-Type: text/html; charset=utf-8"),
                                )
                            };
                            if let Some(stream) = SHCreateMemStream(Some(bytes))
                                && let Ok(resp) = env_clone.CreateWebResourceResponse(
                                    &stream,
                                    200,
                                    w!("OK"),
                                    headers,
                                )
                            {
                                let _ = args.SetResponse(&resp);
                            }
                        }
                    }
                    Ok(())
                })),
                &mut tok_res,
            )?;
            tokens.web_resource = Some(tok_res);

            let mut tok_msg = 0i64;
            webview.add_WebMessageReceived(
                &WebMessageReceivedEventHandler::create(Box::new(move |_, args| {
                    if let Some(args) = args {
                        let mut raw = PWSTR::null();
                        if args.WebMessageAsJson(&mut raw).is_ok() {
                            let text = take_pwstr(raw);
                            if let Ok(cmd) = serde_json::from_str::<UiCommand>(&text) {
                                push_msg(hwnd, HostMsg::UiCommand(cmd));
                            }
                        }
                    }
                    Ok(())
                })),
                &mut tok_msg,
            )?;
            tokens.web_message = Some(tok_msg);

            let shared_acc = shared;
            let mut tok_acc = 0i64;
            controller.add_AcceleratorKeyPressed(
                &AcceleratorKeyPressedEventHandler::create(Box::new(move |_, args| {
                    if let Some(args) = args {
                        let mut kind = COREWEBVIEW2_KEY_EVENT_KIND::default();
                        let mut vk = 0u32;
                        let _ = args.KeyEventKind(&mut kind);
                        let _ = args.VirtualKey(&mut vk);
                        if kind == COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN
                            || kind == COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN
                        {
                            let (ctrl, shift, alt) = current_modifiers();
                            if let Some(action) = decode_shortcut(vk, ctrl, shift, alt) {
                                let should_intercept = if action == ShortcutAction::Escape {
                                    let st = shared_acc.borrow();
                                    st.overlay_active || st.peek_open
                                } else {
                                    true
                                };
                                if should_intercept {
                                    let _ = args.SetHandled(true);
                                    push_msg(hwnd, HostMsg::Shortcut(action));
                                }
                            }
                        }
                    }
                    Ok(())
                })),
                &mut tok_acc,
            )?;
            tokens.accelerator = Some(tok_acc);
        }

        let instance = WebInstance {
            host_hwnd,
            is_chrome: true,
            controller,
            webview,
            tokens,
        };
        instance.navigate("https://proton.ui/index.html");
        self.chrome = Some(instance);
        Ok(())
    }

    pub fn spawn_tab(&mut self, profile_folder: &str, data_dir: &Path, spawn: PendingTabSpawn) {
        let Some(env) = self.environments.get(profile_folder).cloned() else {
            if !spawn.is_peek {
                if self.tabs.contains_key(&spawn.tab_id)
                    || self.spawning_tabs.contains(&spawn.tab_id)
                {
                    return;
                }
                let already_queued = self
                    .pending_tabs
                    .get(profile_folder)
                    .is_some_and(|q| q.iter().any(|p| p.tab_id == spawn.tab_id));
                if already_queued {
                    return;
                }
            }
            self.pending_tabs
                .entry(profile_folder.to_owned())
                .or_default()
                .push(spawn);
            self.ensure_environment(profile_folder, data_dir, profile_folder == "default");
            return;
        };

        if !spawn.is_peek
            && (self.tabs.contains_key(&spawn.tab_id) || !self.spawning_tabs.insert(spawn.tab_id))
        {
            return;
        }

        let hwnd = self.hwnd;
        let tab_id = spawn.tab_id;
        let is_peek = spawn.is_peek;
        let Ok(host_hwnd) = create_child_host_window(hwnd, spawn.bounds, false, true) else {
            if !is_peek {
                self.spawning_tabs.remove(&tab_id);
            }
            push_msg(
                hwnd,
                HostMsg::InitError(String::from("Create child host window failed")),
            );
            return;
        };

        let handler = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(
            move |err, controller| {
                if let Err(e) = err {
                    destroy_child_host_window(host_hwnd);
                    if !is_peek {
                        push_msg(hwnd, HostMsg::TabSpawnFailed { tab_id });
                    }
                    push_msg(
                        hwnd,
                        HostMsg::InitError(format!("Tab controller failed: {e}")),
                    );
                    return Ok(());
                }
                if let Some(controller) = controller {
                    // SAFETY: Retrieving CoreWebView2 from newly created controller on STA thread.
                    if let Ok(webview) = unsafe { controller.CoreWebView2() } {
                        push_msg(
                            hwnd,
                            HostMsg::TabReady {
                                tab_id,
                                host_hwnd,
                                controller,
                                webview,
                                is_peek,
                            },
                        );
                        return Ok(());
                    }
                    // SAFETY: Closing orphan controller when CoreWebView2 lookup fails.
                    unsafe {
                        let _ = controller.Close();
                    }
                }
                destroy_child_host_window(host_hwnd);
                if !is_peek {
                    push_msg(hwnd, HostMsg::TabSpawnFailed { tab_id });
                }
                Ok(())
            },
        ));

        // SAFETY: Uses InPrivate controller options when `is_private` is true, hosted on `host_hwnd`.
        let res = unsafe {
            if spawn.is_private
                && let Ok(env10) = env.cast::<ICoreWebView2Environment10>()
                && let Ok(opts) = env10.CreateCoreWebView2ControllerOptions()
            {
                let _ = opts.SetIsInPrivateModeEnabled(true);
                env10.CreateCoreWebView2ControllerWithOptions(host_hwnd, &opts, &handler)
            } else {
                env.CreateCoreWebView2Controller(host_hwnd, &handler)
            }
        };
        if let Err(err) = res {
            destroy_child_host_window(host_hwnd);
            if !is_peek {
                self.spawning_tabs.remove(&tab_id);
            }
            push_msg(
                hwnd,
                HostMsg::InitError(format!("Create tab controller failed: {err}")),
            );
        }
    }

    pub fn wire_tab(
        &mut self,
        spawn: &PendingTabSpawn,
        host_hwnd: HWND,
        controller: ICoreWebView2Controller,
        webview: ICoreWebView2,
        env: &ICoreWebView2Environment,
    ) -> Result<()> {
        let mut tokens = WebTokens::default();
        let hwnd = self.hwnd;
        let shared = self.shared.clone();
        let tab_id = spawn.tab_id;
        let env_clone = env.clone();
        self.spawning_tabs.remove(&tab_id);

        let local = RECT {
            left: 0,
            top: 0,
            right: (spawn.bounds.right - spawn.bounds.left).max(1),
            bottom: (spawn.bounds.bottom - spawn.bounds.top).max(1),
        };

        // SAFETY: Configuring page WebView2 instance and registering tracked event tokens on STA thread.
        unsafe {
            if let Ok(c2) = controller.cast::<ICoreWebView2Controller2>() {
                let _ = c2.SetDefaultBackgroundColor(spawn.bg_color);
            }
            let _ = controller.SetBounds(local);
            let _ = controller.SetIsVisible(spawn.visible);

            if let Ok(settings) = webview.Settings() {
                let _ = settings.SetIsStatusBarEnabled(false);
            }

            // Network-level Ad-Blocker filter across all subresource types.
            let _ = webview
                .AddWebResourceRequestedFilter(w!("*"), COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL);
            let shared_res = shared.clone();
            let mut tok_res = 0i64;
            webview.add_WebResourceRequested(
                &WebResourceRequestedEventHandler::create(Box::new(move |_, args| {
                    if let Some(args) = args
                        && let Ok(req) = args.Request()
                    {
                        let mut uri_pwstr = PWSTR::null();
                        if req.Uri(&mut uri_pwstr).is_ok() {
                            let req_url = take_pwstr(uri_pwstr);
                            let blocked = {
                                let mut st = shared_res.borrow_mut();
                                let page_url = st.tab_urls.get(&tab_id).cloned();
                                if st
                                    .shield
                                    .should_block_request(&req_url, page_url.as_deref())
                                {
                                    let count = st.shield.record_blocked(tab_id);
                                    Some(count)
                                } else {
                                    None
                                }
                            };
                            if let Some(count) = blocked {
                                if let Ok(resp) = env_clone.CreateWebResourceResponse(
                                    None,
                                    403,
                                    w!("Blocked by Proton Shield"),
                                    w!(""),
                                ) {
                                    let _ = args.SetResponse(&resp);
                                }
                                push_msg(hwnd, HostMsg::ShieldBlocked { tab_id, count });
                            }
                        }
                    }
                    Ok(())
                })),
                &mut tok_res,
            )?;
            tokens.web_resource = Some(tok_res);

            // Route global shortcuts even when focus is inside web page fields.
            let shared_acc = shared.clone();
            let mut tok_acc = 0i64;
            controller.add_AcceleratorKeyPressed(
                &AcceleratorKeyPressedEventHandler::create(Box::new(move |_, args| {
                    if let Some(args) = args {
                        let mut kind = COREWEBVIEW2_KEY_EVENT_KIND::default();
                        let mut vk = 0u32;
                        let _ = args.KeyEventKind(&mut kind);
                        let _ = args.VirtualKey(&mut vk);
                        if kind == COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN
                            || kind == COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN
                        {
                            let (ctrl, shift, alt) = current_modifiers();
                            if let Some(action) = decode_shortcut(vk, ctrl, shift, alt) {
                                let should_intercept = if action == ShortcutAction::Escape {
                                    let st = shared_acc.borrow();
                                    st.overlay_active || st.peek_open
                                } else {
                                    true
                                };
                                if should_intercept {
                                    let _ = args.SetHandled(true);
                                    push_msg(hwnd, HostMsg::Shortcut(action));
                                }
                            }
                        }
                    }
                    Ok(())
                })),
                &mut tok_acc,
            )?;
            tokens.accelerator = Some(tok_acc);

            // Narrow page message handler strictly for Element Hider (`curtain.rs`) picks.
            let mut tok_msg = 0i64;
            webview.add_WebMessageReceived(
                &WebMessageReceivedEventHandler::create(Box::new(move |_, args| {
                    if let Some(args) = args {
                        let mut raw = PWSTR::null();
                        if args.WebMessageAsJson(&mut raw).is_ok() {
                            let text = take_pwstr(raw);
                            if let Ok(msg) = serde_json::from_str::<PageVeilMsg>(&text) {
                                if msg.proton_page_event == "veil_pick" {
                                    if let Some(selector) = msg.selector {
                                        push_msg(
                                            hwnd,
                                            HostMsg::PageVeilPicked {
                                                tab_id,
                                                selector,
                                                label: msg.label.unwrap_or_default(),
                                                note: msg.note.unwrap_or_default(),
                                            },
                                        );
                                    }
                                } else if msg.proton_page_event == "veil_stop" {
                                    push_msg(hwnd, HostMsg::PageVeilStopped);
                                }
                            }
                        }
                    }
                    Ok(())
                })),
                &mut tok_msg,
            )?;
            tokens.web_message = Some(tok_msg);

            let shared_nav = shared.clone();
            let mut tok_nav_start = 0i64;
            webview.add_NavigationStarting(
                &NavigationStartingEventHandler::create(Box::new(move |_, args| {
                    if let Some(args) = args {
                        let mut uri = PWSTR::null();
                        if args.Uri(&mut uri).is_ok() {
                            let url = take_pwstr(uri);
                            shared_nav.borrow_mut().tab_urls.insert(tab_id, url.clone());
                            push_msg(hwnd, HostMsg::NavigationStarting { tab_id, url });
                        }
                    }
                    Ok(())
                })),
                &mut tok_nav_start,
            )?;
            tokens.nav_starting = Some(tok_nav_start);

            let mut tok_nav_done = 0i64;
            webview.add_NavigationCompleted(
                &NavigationCompletedEventHandler::create(Box::new(move |wv, _| {
                    let (mut back, mut fwd) = (BOOL(0), BOOL(0));
                    if let Some(wv) = wv {
                        let _ = wv.CanGoBack(&mut back);
                        let _ = wv.CanGoForward(&mut fwd);
                    }
                    push_msg(
                        hwnd,
                        HostMsg::NavigationCompleted {
                            tab_id,
                            can_back: back.as_bool(),
                            can_forward: fwd.as_bool(),
                        },
                    );
                    Ok(())
                })),
                &mut tok_nav_done,
            )?;
            tokens.nav_completed = Some(tok_nav_done);

            let shared_src = shared.clone();
            let mut tok_src = 0i64;
            webview.add_SourceChanged(
                &SourceChangedEventHandler::create(Box::new(move |wv, _| {
                    if let Some(wv) = wv {
                        let mut uri = PWSTR::null();
                        if wv.Source(&mut uri).is_ok() {
                            let url = take_pwstr(uri);
                            shared_src.borrow_mut().tab_urls.insert(tab_id, url.clone());
                            push_msg(hwnd, HostMsg::SourceChanged { tab_id, url });
                        }
                    }
                    Ok(())
                })),
                &mut tok_src,
            )?;
            tokens.source_changed = Some(tok_src);

            let mut tok_hist = 0i64;
            webview.add_HistoryChanged(
                &HistoryChangedEventHandler::create(Box::new(move |wv, _| {
                    if let Some(wv) = wv {
                        let (mut back, mut fwd) = (BOOL(0), BOOL(0));
                        let _ = wv.CanGoBack(&mut back);
                        let _ = wv.CanGoForward(&mut fwd);
                        push_msg(
                            hwnd,
                            HostMsg::HistoryStateChanged {
                                tab_id,
                                can_back: back.as_bool(),
                                can_forward: fwd.as_bool(),
                            },
                        );
                    }
                    Ok(())
                })),
                &mut tok_hist,
            )?;
            tokens.history_changed = Some(tok_hist);

            let mut tok_title = 0i64;
            webview.add_DocumentTitleChanged(
                &DocumentTitleChangedEventHandler::create(Box::new(move |wv, _| {
                    if let Some(wv) = wv {
                        let mut t = PWSTR::null();
                        if wv.DocumentTitle(&mut t).is_ok() {
                            let title = take_pwstr(t);
                            push_msg(hwnd, HostMsg::TitleChanged { tab_id, title });
                        }
                    }
                    Ok(())
                })),
                &mut tok_title,
            )?;
            tokens.title_changed = Some(tok_title);

            let mut tok_nw = 0i64;
            webview.add_NewWindowRequested(
                &NewWindowRequestedEventHandler::create(Box::new(move |_, args| {
                    if let Some(args) = args {
                        let mut uri = PWSTR::null();
                        if args.Uri(&mut uri).is_ok() {
                            let url = take_pwstr(uri);
                            let shift_down =
                                (GetKeyState(i32::from(VK_SHIFT.0)) as u16 & 0x8000) != 0;
                            let _ = args.SetHandled(true);
                            push_msg(
                                hwnd,
                                HostMsg::NewWindow {
                                    url,
                                    peek: shift_down,
                                },
                            );
                        }
                    }
                    Ok(())
                })),
                &mut tok_nw,
            )?;
            tokens.new_window = Some(tok_nw);

            if let Ok(wv8) = webview.cast::<ICoreWebView2_8>() {
                let mut tok_aud = 0i64;
                let _ = wv8.add_IsDocumentPlayingAudioChanged(
                    &IsDocumentPlayingAudioChangedEventHandler::create(Box::new(move |wv, _| {
                        let mut playing = BOOL(0);
                        if let Some(wv) = wv
                            && let Ok(wv8_inner) = wv.cast::<ICoreWebView2_8>()
                        {
                            let _ = wv8_inner.IsDocumentPlayingAudio(&mut playing);
                        }
                        push_msg(
                            hwnd,
                            HostMsg::AudioChanged {
                                tab_id,
                                playing: playing.as_bool(),
                            },
                        );
                        Ok(())
                    })),
                    &mut tok_aud,
                );
                tokens.audio_changed = Some(tok_aud);
            }

            if let Ok(wv15) = webview.cast::<ICoreWebView2_15>() {
                let mut tok_fav = 0i64;
                let _ = wv15.add_FaviconChanged(
                    &FaviconChangedEventHandler::create(Box::new(move |wv, _| {
                        let mut fav = PWSTR::null();
                        let favicon = if let Some(wv) = wv {
                            if let Ok(wv15_inner) = wv.cast::<ICoreWebView2_15>() {
                                if wv15_inner.FaviconUri(&mut fav).is_ok() {
                                    let s = take_pwstr(fav);
                                    if s.is_empty() { None } else { Some(s) }
                                } else {
                                    None
                                }
                            } else {
                                None
                            }
                        } else {
                            None
                        };
                        push_msg(hwnd, HostMsg::FaviconChanged { tab_id, favicon });
                        Ok(())
                    })),
                    &mut tok_fav,
                );
                tokens.favicon_changed = Some(tok_fav);
            }

            if let Ok(wv4) = webview.cast::<ICoreWebView2_4>() {
                let shared_dl = shared;
                let mut tok_dl = 0i64;
                let _ = wv4.add_DownloadStarting(
                    &DownloadStartingEventHandler::create(Box::new(move |_, args| {
                        if let Some(args) = args
                            && let Ok(op) = args.DownloadOperation()
                        {
                            let dl_id = {
                                let mut st = shared_dl.borrow_mut();
                                let id = st.next_download_id;
                                st.next_download_id = id.saturating_add(1);
                                id
                            };
                            let started = now_unix_secs();
                            let initial = snapshot_download(dl_id, &op, started);
                            push_msg(hwnd, HostMsg::DownloadUpdated(initial));

                            let op_bytes = op.clone();
                            let mut tok_b = 0i64;
                            let _ = op.add_BytesReceivedChanged(
                                &BytesReceivedChangedEventHandler::create(Box::new(move |_, _| {
                                    push_msg(
                                        hwnd,
                                        HostMsg::DownloadUpdated(snapshot_download(
                                            dl_id, &op_bytes, started,
                                        )),
                                    );
                                    Ok(())
                                })),
                                &mut tok_b,
                            );

                            let op_state = op.clone();
                            let mut tok_s = 0i64;
                            let _ = op.add_StateChanged(
                                &StateChangedEventHandler::create(Box::new(move |_, _| {
                                    push_msg(
                                        hwnd,
                                        HostMsg::DownloadUpdated(snapshot_download(
                                            dl_id, &op_state, started,
                                        )),
                                    );
                                    Ok(())
                                })),
                                &mut tok_s,
                            );
                        }
                        Ok(())
                    })),
                    &mut tok_dl,
                );
                tokens.download_starting = Some(tok_dl);
            }
        }

        let mut instance = WebInstance {
            host_hwnd,
            is_chrome: false,
            controller,
            webview,
            tokens,
        };
        if spawn.muted {
            instance.set_muted(true);
        }
        let doc_script = {
            let st = self.shared.borrow();
            build_combined_doc_script(&st.shield, &st.curtain)
        };
        instance.update_document_start_script(doc_script);

        if !spawn.url.is_empty() && spawn.url != "proton://newtab" {
            instance.navigate(&spawn.url);
        }

        if spawn.is_peek {
            if let Some(old_peek) = self.peek.take() {
                old_peek.close();
            }
            self.peek = Some(instance);
        } else {
            if let Some(old_tab) = self.tabs.insert(spawn.tab_id, instance) {
                old_tab.close();
            }
        }
        Ok(())
    }

    pub fn post_to_chrome(&self, event: &HostEvent) {
        if let Some(chrome) = &self.chrome {
            chrome.post_json(event);
        }
    }

    pub fn close_tab(&mut self, tab_id: u64) {
        self.spawning_tabs.remove(&tab_id);
        self.shared.borrow_mut().tab_urls.remove(&tab_id);
        if let Some(inst) = self.tabs.remove(&tab_id) {
            inst.close();
        }
    }

    pub fn close_peek(&mut self) {
        self.shared
            .borrow_mut()
            .tab_urls
            .remove(&PEEK_VIRTUAL_TAB_ID);
        if let Some(inst) = self.peek.take() {
            inst.close();
        }
    }

    pub fn refresh_all_doc_scripts(&mut self) {
        let script = {
            let st = self.shared.borrow();
            build_combined_doc_script(&st.shield, &st.curtain)
        };
        for inst in self.tabs.values_mut() {
            inst.update_document_start_script(script.clone());
        }
    }

    fn default_profile7(&self) -> Option<ICoreWebView2Profile7> {
        let wv = self
            .chrome
            .as_ref()
            .map(|c| &c.webview)
            .or_else(|| self.tabs.values().next().map(|t| &t.webview))?;
        // SAFETY: Querying profile interfaces on STA UI thread.
        unsafe {
            let wv13 = wv.cast::<ICoreWebView2_13>().ok()?;
            let profile = wv13.Profile().ok()?;
            profile.cast::<ICoreWebView2Profile7>().ok()
        }
    }

    pub fn refresh_extensions(&self) {
        let Some(p7) = self.default_profile7() else {
            return;
        };
        let hwnd = self.hwnd;
        let handler =
            ProfileGetBrowserExtensionsCompletedHandler::create(Box::new(move |err, list| {
                if err.is_err() {
                    return Ok(());
                }
                let mut out = Vec::new();
                if let Some(list) = list {
                    // SAFETY: Iterating WebView2 COM extension collection on STA thread.
                    unsafe {
                        let mut count = 0u32;
                        if list.Count(&mut count).is_ok() {
                            for idx in 0..count {
                                if let Ok(ext) = list.GetValueAtIndex(idx) {
                                    let mut id_pw = PWSTR::null();
                                    let mut name_pw = PWSTR::null();
                                    let mut enabled = BOOL(0);
                                    let id = if ext.Id(&mut id_pw).is_ok() {
                                        take_pwstr(id_pw)
                                    } else {
                                        String::new()
                                    };
                                    let name = if ext.Name(&mut name_pw).is_ok() {
                                        take_pwstr(name_pw)
                                    } else {
                                        String::new()
                                    };
                                    let _ = ext.IsEnabled(&mut enabled);
                                    if !id.is_empty() {
                                        out.push(ExtensionInfo {
                                            id,
                                            name: if name.is_empty() {
                                                String::from("Unnamed Extension")
                                            } else {
                                                name
                                            },
                                            enabled: enabled.as_bool(),
                                        });
                                    }
                                }
                            }
                        }
                    }
                }
                push_msg(hwnd, HostMsg::ExtensionsLoaded(out));
                Ok(())
            }));
        // SAFETY: Valid COM Profile7 on STA thread.
        unsafe {
            let _ = p7.GetBrowserExtensions(&handler);
        }
    }

    pub fn load_extension(&self, folder_path: &str) {
        let trimmed = folder_path.trim().trim_matches('"');
        let path = Path::new(trimmed);
        if !path.is_dir() || !path.join("manifest.json").is_file() {
            push_msg(
                self.hwnd,
                HostMsg::ExtensionToast(String::from(
                    "Invalid extension folder (must contain manifest.json)",
                )),
            );
            return;
        }
        let Some(p7) = self.default_profile7() else {
            push_msg(
                self.hwnd,
                HostMsg::ExtensionToast(String::from("WebView2 profile not ready yet")),
            );
            return;
        };
        let hwnd = self.hwnd;
        let wide = HSTRING::from(trimmed);
        let p7_refresh = p7.clone();
        let handler =
            ProfileAddBrowserExtensionCompletedHandler::create(Box::new(move |err, ext| {
                if let Err(e) = err {
                    push_msg(
                        hwnd,
                        HostMsg::ExtensionToast(format!("Failed to load extension: {e}")),
                    );
                    return Ok(());
                }
                let name = if let Some(ext) = ext {
                    let mut pw = PWSTR::null();
                    // SAFETY: Reading extension name on STA thread.
                    if unsafe { ext.Name(&mut pw).is_ok() } {
                        take_pwstr(pw)
                    } else {
                        String::from("Extension")
                    }
                } else {
                    String::from("Extension")
                };
                push_msg(
                    hwnd,
                    HostMsg::ExtensionToast(format!("Loaded extension: {name}")),
                );
                refresh_extensions_from_profile(hwnd, &p7_refresh);
                Ok(())
            }));
        // SAFETY: Valid COM Profile7 & UTF-16 path on STA thread.
        unsafe {
            let _ = p7.AddBrowserExtension(&wide, &handler);
        }
    }

    pub fn set_extension_enabled(&self, ext_id: &str, enabled: bool) {
        let Some(p7) = self.default_profile7() else {
            return;
        };
        let hwnd = self.hwnd;
        let target_id = ext_id.to_owned();
        let p7_refresh = p7.clone();
        let handler =
            ProfileGetBrowserExtensionsCompletedHandler::create(Box::new(move |err, list| {
                if err.is_err() {
                    return Ok(());
                }
                if let Some(list) = list {
                    // SAFETY: Searching WebView2 extension list on STA thread.
                    unsafe {
                        let mut count = 0u32;
                        if list.Count(&mut count).is_ok() {
                            for idx in 0..count {
                                if let Ok(ext) = list.GetValueAtIndex(idx) {
                                    let mut id_pw = PWSTR::null();
                                    if ext.Id(&mut id_pw).is_ok() && take_pwstr(id_pw) == target_id
                                    {
                                        let p7_done = p7_refresh.clone();
                                        let done = BrowserExtensionEnableCompletedHandler::create(
                                            Box::new(move |_| {
                                                refresh_extensions_from_profile(hwnd, &p7_done);
                                                Ok(())
                                            }),
                                        );
                                        let _ = ext.Enable(enabled, &done);
                                        break;
                                    }
                                }
                            }
                        }
                    }
                }
                Ok(())
            }));
        // SAFETY: Valid COM Profile7 on STA thread.
        unsafe {
            let _ = p7.GetBrowserExtensions(&handler);
        }
    }

    pub fn remove_extension(&self, ext_id: &str) {
        let Some(p7) = self.default_profile7() else {
            return;
        };
        let hwnd = self.hwnd;
        let target_id = ext_id.to_owned();
        let p7_refresh = p7.clone();
        let handler =
            ProfileGetBrowserExtensionsCompletedHandler::create(Box::new(move |err, list| {
                if err.is_err() {
                    return Ok(());
                }
                if let Some(list) = list {
                    // SAFETY: Searching WebView2 extension list on STA thread.
                    unsafe {
                        let mut count = 0u32;
                        if list.Count(&mut count).is_ok() {
                            for idx in 0..count {
                                if let Ok(ext) = list.GetValueAtIndex(idx) {
                                    let mut id_pw = PWSTR::null();
                                    if ext.Id(&mut id_pw).is_ok() && take_pwstr(id_pw) == target_id
                                    {
                                        let p7_done = p7_refresh.clone();
                                        let done = BrowserExtensionRemoveCompletedHandler::create(
                                            Box::new(move |_| {
                                                push_msg(
                                                    hwnd,
                                                    HostMsg::ExtensionToast(String::from(
                                                        "Extension removed",
                                                    )),
                                                );
                                                refresh_extensions_from_profile(hwnd, &p7_done);
                                                Ok(())
                                            }),
                                        );
                                        let _ = ext.Remove(&done);
                                        break;
                                    }
                                }
                            }
                        }
                    }
                }
                Ok(())
            }));
        // SAFETY: Valid COM Profile7 on STA thread.
        unsafe {
            let _ = p7.GetBrowserExtensions(&handler);
        }
    }
}

fn refresh_extensions_from_profile(hwnd: HWND, p7: &ICoreWebView2Profile7) {
    let handler =
        ProfileGetBrowserExtensionsCompletedHandler::create(Box::new(move |err, list| {
            if err.is_err() {
                return Ok(());
            }
            let mut out = Vec::new();
            if let Some(list) = list {
                // SAFETY: Reading extension collection on STA thread.
                unsafe {
                    let mut count = 0u32;
                    if list.Count(&mut count).is_ok() {
                        for idx in 0..count {
                            if let Ok(ext) = list.GetValueAtIndex(idx) {
                                let mut id_pw = PWSTR::null();
                                let mut name_pw = PWSTR::null();
                                let mut enabled = BOOL(0);
                                let id = if ext.Id(&mut id_pw).is_ok() {
                                    take_pwstr(id_pw)
                                } else {
                                    String::new()
                                };
                                let name = if ext.Name(&mut name_pw).is_ok() {
                                    take_pwstr(name_pw)
                                } else {
                                    String::new()
                                };
                                let _ = ext.IsEnabled(&mut enabled);
                                if !id.is_empty() {
                                    out.push(ExtensionInfo {
                                        id,
                                        name: if name.is_empty() {
                                            String::from("Unnamed Extension")
                                        } else {
                                            name
                                        },
                                        enabled: enabled.as_bool(),
                                    });
                                }
                            }
                        }
                    }
                }
            }
            push_msg(hwnd, HostMsg::ExtensionsLoaded(out));
            Ok(())
        }));
    // SAFETY: Valid COM Profile7 on STA thread.
    unsafe {
        let _ = p7.GetBrowserExtensions(&handler);
    }
}

#[derive(Deserialize)]
struct PageVeilMsg {
    proton_page_event: String,
    #[allow(dead_code)]
    tab_id: Option<u64>,
    selector: Option<String>,
    label: Option<String>,
    note: Option<String>,
}

unsafe fn snapshot_download(
    id: u64,
    op: &ICoreWebView2DownloadOperation,
    started_at_secs: u64,
) -> DownloadRecord {
    // SAFETY: `op` is a live COM download operation passed synchronously on the STA thread.
    unsafe {
        let mut uri_pw = PWSTR::null();
        let url = if op.Uri(&mut uri_pw).is_ok() {
            take_pwstr(uri_pw)
        } else {
            String::new()
        };

        let mut path_pw = PWSTR::null();
        let save_path = if op.ResultFilePath(&mut path_pw).is_ok() {
            take_pwstr(path_pw)
        } else {
            String::new()
        };

        let filename = PathBuf::from(&save_path)
            .file_name()
            .and_then(|n| n.to_str())
            .map(ToOwned::to_owned)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| String::from("download"));

        let mut received = 0i64;
        let mut total = 0i64;
        let _ = op.BytesReceived(&mut received);
        let _ = op.TotalBytesToReceive(&mut total);

        let mut st = COREWEBVIEW2_DOWNLOAD_STATE::default();
        let _ = op.State(&mut st);
        let state = if st == COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED {
            DownloadState::Completed
        } else if st == COREWEBVIEW2_DOWNLOAD_STATE_INTERRUPTED {
            DownloadState::Interrupted
        } else {
            DownloadState::InProgress
        };

        DownloadRecord {
            id,
            url,
            filename,
            save_path,
            bytes_received: received,
            total_bytes: total,
            state,
            started_at_secs,
        }
    }
}

/// Builds a single lightweight document-start JS script that applies Shield cosmetic CSS and
/// Curtain hidden selectors per hostname before the browser paints the first frame.
pub fn build_combined_doc_script(shield: &ShieldEngine, curtain: &CurtainStore) -> Option<String> {
    let mut curtain_map: HashMap<&str, String> = HashMap::new();
    for host in curtain.by_host.keys() {
        let css = curtain.css_for_host(Some(host));
        if !css.is_empty() {
            curtain_map.insert(host.as_str(), css);
        }
    }
    let generic_shield = if shield.enabled {
        shield.cosmetic_css_for_host(None)
    } else {
        String::new()
    };

    let mut site_shield_map: HashMap<&str, String> = HashMap::new();
    if shield.enabled {
        for host in shield.site_cosmetic.keys() {
            let css = shield.cosmetic_css_for_host(Some(host));
            if !css.is_empty() {
                site_shield_map.insert(host.as_str(), css);
            }
        }
    }

    if !shield.enabled && curtain_map.is_empty() {
        return None;
    }

    let shield_enabled = shield.enabled;
    let paused_json = serde_json::to_string(&shield.paused_hosts).unwrap_or_else(|_| "[]".into());
    let curtain_json = serde_json::to_string(&curtain_map).unwrap_or_else(|_| "{}".into());
    let site_shield_json = serde_json::to_string(&site_shield_map).unwrap_or_else(|_| "{}".into());
    let escaped_generic = escape_js_template_literal(&generic_shield);

    Some(format!(
        r#"(function() {{
  var host = (location.hostname || '').toLowerCase().replace(/^www\./, '');
  var paused = {paused_json};
  var isPaused = paused.some(function(p) {{ return host === p || host.endsWith('.' + p); }});
  var isYouTube = {shield_enabled} && !isPaused && (
    host === 'youtube.com' || host.endsWith('.youtube.com') ||
    host === 'youtube-nocookie.com' || host.endsWith('.youtube-nocookie.com')
  );
  if (isYouTube) {{
    try {{
      var adKeys = ['adPlacements', 'adSlots', 'playerAds', 'adBreakHeartbeatParams'];
      var marks = ['responseContext', 'playabilityStatus', 'streamingData', 'videoDetails'];
      var stripAds = function(obj) {{
        if (!obj || typeof obj !== 'object') return obj;
        var hasMark = marks.some(function(k) {{ return Object.prototype.hasOwnProperty.call(obj, k); }});
        if (hasMark) {{
          for (var i = 0; i < adKeys.length; i++) {{
            if (Object.prototype.hasOwnProperty.call(obj, adKeys[i])) delete obj[adKeys[i]];
          }}
        }}
        if (obj.playerResponse && typeof obj.playerResponse === 'object') stripAds(obj.playerResponse);
        return obj;
      }};
      var rawParse = JSON.parse;
      JSON.parse = function() {{
        var res = rawParse.apply(this, arguments);
        try {{
          if (Array.isArray(res)) {{ for (var i = 0; i < res.length && i < 8; i++) stripAds(res[i]); }}
          else stripAds(res);
        }} catch (e) {{}}
        return res;
      }};
      if (typeof Response === 'function' && Response.prototype.json) {{
        var rawJson = Response.prototype.json;
        Response.prototype.json = function() {{
          return rawJson.apply(this, arguments).then(function(data) {{
            try {{ stripAds(data); }} catch (e) {{}}
            return data;
          }});
        }};
      }}
      if (window.ytInitialPlayerResponse) stripAds(window.ytInitialPlayerResponse);
      var adMuteState = new WeakMap();
      var watchAd = function(e) {{
        var v = e && e.target;
        if (!v || v.tagName !== 'VIDEO') return;
        var player = v.closest('.html5-video-player');
        var adShowing = !!(player && player.classList.contains('ad-showing'));
        var prev = adMuteState.get(v);
        if (adShowing) {{
          if (!prev) {{ adMuteState.set(v, {{ muted: v.muted }}); v.muted = true; }}
          var skip = player.querySelector('.ytp-skip-ad-button, .ytp-ad-skip-button, .ytp-ad-skip-button-modern');
          if (skip) try {{ skip.click(); }} catch (err) {{}}
        }} else if (prev) {{
          adMuteState.delete(v);
          v.muted = prev.muted;
        }}
      }};
      ['playing', 'timeupdate', 'durationchange', 'emptied'].forEach(function(ev) {{
        document.addEventListener(ev, watchAd, true);
      }});
    }} catch (e) {{}}
  }}

  var shieldGeneric = `{escaped_generic}`;
  var shieldSites = {site_shield_json};
  var curtainMap = {curtain_json};

  var css = '';
  if (!isPaused) {{
    css += shieldGeneric;
    for (var sHost in shieldSites) {{
      if (host === sHost || host.endsWith('.' + sHost)) css += shieldSites[sHost];
    }}
  }}
  if (curtainMap[host]) css += curtainMap[host];
  if (!css) return;

  function apply() {{
    try {{
      var sheet = window.__protonPreSheet || (window.__protonPreSheet = new CSSStyleSheet());
      sheet.replaceSync(css);
      var a = document.adoptedStyleSheets;
      if (a.indexOf(sheet) < 0) document.adoptedStyleSheets = a.concat([sheet]);
      return;
    }} catch (e) {{}}
    var el = document.getElementById('proton-pre-style');
    if (!el) {{
      el = document.createElement('style');
      el.id = 'proton-pre-style';
      (document.head || document.documentElement).appendChild(el);
    }}
    el.textContent = css;
  }}
  apply();
  if (!document.head) document.addEventListener('DOMContentLoaded', apply, {{ once: true }});
}})();"#
    ))
}
