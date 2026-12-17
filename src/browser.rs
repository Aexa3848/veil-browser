use crate::ipc::{IpcCommand, TabSummary, UiStateSnapshot, UserEvent};
use crate::privacy::{content_privacy_init_script, PrivacyManager, SearchEngine};
use crate::proxy::ProxyStats;
use crate::theme::{apply_window_backdrop, ThemeConfig};
use http::{Request, Response, StatusCode};
use std::borrow::Cow;
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, RwLock};
use tao::event_loop::EventLoopProxy;
use tao::window::Window;
use url::Url;
use uuid::Uuid;
use wry::dpi::{LogicalPosition, LogicalSize, Position, Size};
use wry::{
    NewWindowResponse, ProxyConfig, ProxyEndpoint, Rect, WebContext, WebView, WebViewBuilder,
};

const CHROME_HEIGHT: f64 = 88.0;
const STUDIO_WIDTH: f64 = 360.0;

const CHROME_HTML: &str = include_str!("../assets/chrome.html");
const STUDIO_HTML: &str = include_str!("../assets/theme_studio.html");
const NEWTAB_HTML: &str = include_str!("../assets/newtab.html");
const ENGRAVING: &[u8] = include_bytes!("../assets/engraving.png");
const GAZE_JS: &[u8] = include_bytes!("../assets/gaze.js");

#[cfg(windows)]
pub const INTERNAL_NEWTAB_URL: &str = "http://veil.newtab/";
#[cfg(not(windows))]
pub const INTERNAL_NEWTAB_URL: &str = "veil://newtab/";

pub struct Tab {
    pub id: u64,
    pub title: String,
    pub display_url: String,
    pub webview: WebView,
}

pub struct BrowserController {
    proxy_event: EventLoopProxy<UserEvent>,
    proxy_port: u16,
    proxy_stats: Arc<ProxyStats>,
    last_pushed_stats: (u64, u64),
    pub privacy: PrivacyManager,
    pub theme: SharedTheme,
    ui_temp_dir: PathBuf,
    _ui_context: Option<WebContext>,
    content_context: WebContext,
    chrome_webview: Option<WebView>,
    studio_webview: Option<WebView>,
    studio_open: bool,
    tabs: Vec<Tab>,
    active_tab_id: u64,
    next_tab_id: u64,
}

type SharedTheme = Arc<RwLock<ThemeConfig>>;

impl BrowserController {
    pub fn new(
        window: &Window,
        proxy_event: EventLoopProxy<UserEvent>,
        privacy: PrivacyManager,
        initial_theme: ThemeConfig,
        proxy_port: u16,
        proxy_stats: Arc<ProxyStats>,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        apply_window_backdrop(window, &initial_theme);

        // Separate WebView2 user-data dir for internal UI (Chrome + Studio) so its flags
        // never conflict with the proxied ephemeral content WebContext.
        let ui_temp_dir = std::env::temp_dir()
            .join("veil-browser-ephemeral")
            .join(format!("ui-{}", Uuid::new_v4()));
        let _ = fs::create_dir_all(&ui_temp_dir);
        let mut ui_context = WebContext::new(Some(ui_temp_dir.clone()));

        let content_context = WebContext::new(Some(privacy.session_dir().to_path_buf()));
        let theme = Arc::new(RwLock::new(initial_theme));

        let (win_w, win_h) = logical_window_size(window);

        // 1. Top Chrome WebView
        let tx_chrome = proxy_event.clone();
        let chrome_webview = WebViewBuilder::new_with_web_context(&mut ui_context)
            .with_transparent(true)
            .with_bounds(make_rect(0.0, 0.0, win_w, CHROME_HEIGHT))
            .with_html(CHROME_HTML)
            .with_ipc_handler(move |req: Request<String>| {
                let _ = tx_chrome.send_event(UserEvent::IpcMessage(req.into_body()));
            })
            .build_as_child(window)?;

        // 2. Right-side Theme Studio WebView (initially hidden)
        let tx_studio = proxy_event.clone();
        let studio_x = (win_w - STUDIO_WIDTH).max(0.0);
        let studio_h = (win_h - CHROME_HEIGHT).max(10.0);
        let studio_webview = WebViewBuilder::new_with_web_context(&mut ui_context)
            .with_transparent(true)
            .with_visible(false)
            .with_bounds(make_rect(studio_x, CHROME_HEIGHT, STUDIO_WIDTH, studio_h))
            .with_html(STUDIO_HTML)
            .with_ipc_handler(move |req: Request<String>| {
                let _ = tx_studio.send_event(UserEvent::IpcMessage(req.into_body()));
            })
            .build_as_child(window)?;

        let mut controller = Self {
            proxy_event,
            proxy_port,
            proxy_stats,
            last_pushed_stats: (0, 0),
            privacy,
            theme,
            ui_temp_dir,
            _ui_context: Some(ui_context),
            content_context,
            chrome_webview: Some(chrome_webview),
            studio_webview: Some(studio_webview),
            studio_open: false,
            tabs: Vec::new(),
            active_tab_id: 0,
            next_tab_id: 1,
        };

        controller.open_tab(window, None)?;
        controller.relayout(window);
        controller.sync_all_views(None);

        Ok(controller)
    }

    pub fn open_tab(
        &mut self,
        window: &Window,
        initial_url: Option<String>,
    ) -> Result<u64, wry::Error> {
        let id = self.next_tab_id;
        self.next_tab_id += 1;

        for tab in &self.tabs {
            let _ = tab.webview.set_visible(false);
        }

        let (target_load_url, display_url, title) = match initial_url {
            Some(raw) if !raw.trim().is_empty() && !is_newtab_alias(&raw) => {
                let search_engine = self.privacy.settings.read().unwrap().search_engine;
                let resolved = smart_url(&raw, search_engine);
                let disp = normalize_display_url(&resolved);
                (resolved, disp.clone(), disp)
            }
            _ => (
                "veil://newtab".to_string(),
                "veil://newtab".to_string(),
                "Новая вкладка".to_string(),
            ),
        };

        let strip_params = self.privacy.settings.read().unwrap().strip_tracking_params;
        let init_script = content_privacy_init_script(strip_params);

        let theme_for_proto = Arc::clone(&self.theme);
        let stats_for_proto = Arc::clone(&self.proxy_stats);
        let settings_for_proto = Arc::clone(&self.privacy.settings);
        let session_short = self.privacy.short_session_id().to_string();
        let proxy_port = self.proxy_port;

        let tx_ipc = self.proxy_event.clone();
        let tx_title = self.proxy_event.clone();
        let tx_nav = self.proxy_event.clone();
        let tx_popup = self.proxy_event.clone();

        let content_rect = self.content_bounds(window);

        let webview = WebViewBuilder::new_with_web_context(&mut self.content_context)
            .with_transparent(true)
            .with_bounds(content_rect)
            .with_proxy_config(ProxyConfig::Http(ProxyEndpoint {
                host: "127.0.0.1".to_string(),
                port: proxy_port.to_string(),
            }))
            .with_initialization_script(&init_script)
            .with_custom_protocol("veil".into(), move |_webview_id, req| {
                let asset = match req.uri().path() {
                    "/engraving.png" => Some(("image/png", ENGRAVING)),
                    "/gaze.js" => Some(("text/javascript; charset=utf-8", GAZE_JS)),
                    _ => None,
                };
                if let Some((mime, bytes)) = asset {
                    return Response::builder()
                        .header("Content-Type", mime)
                        .header("Cache-Control", "private, max-age=86400")
                        .body(Cow::Borrowed(bytes))
                        .unwrap();
                }
                let theme = theme_for_proto.read().unwrap().clone();
                let (total, blocked, _) = stats_for_proto.snapshot();
                let settings = settings_for_proto.read().unwrap();

                let boot_json = serde_json::json!({
                    "theme": theme,
                    "session_id": session_short,
                    "proxy_port": proxy_port,
                    "total_requests": total,
                    "blocked_requests": blocked,
                    "upstream_proxy": settings.upstream_proxy,
                    "search_engine": settings.search_engine,
                });
                let injection = format!("window.__VEIL_BOOT_STATE__ = {boot_json};");
                let body = NEWTAB_HTML.replace("/* __INITIAL_STATE_INJECTION__ */", &injection);

                Response::builder()
                    .status(StatusCode::OK)
                    .header("Content-Type", "text/html; charset=utf-8")
                    .header("Cache-Control", "no-store")
                    .body(Cow::Owned(body.into_bytes()))
                    .unwrap()
            })
            .with_ipc_handler(move |req: Request<String>| {
                // Security boundary: ONLY accept IPC messages originating from our internal veil://newtab page!
                if is_trusted_veil_uri(&req.uri().to_string()) {
                    let _ = tx_ipc.send_event(UserEvent::IpcMessage(req.into_body()));
                }
            })
            .with_document_title_changed_handler(move |new_title| {
                let _ = tx_title.send_event(UserEvent::TabTitleChanged {
                    id,
                    title: new_title,
                });
            })
            .with_navigation_handler(move |nav_url| {
                let _ = tx_nav.send_event(UserEvent::TabUrlChanged {
                    id,
                    url: normalize_display_url(&nav_url),
                });
                true
            })
            .with_new_window_req_handler(move |popup_url, _features| {
                let _ = tx_popup.send_event(UserEvent::OpenUrlInNewTab(popup_url));
                NewWindowResponse::Deny
            })
            .with_url(&target_load_url)
            .build_as_child(window)?;

        self.tabs.push(Tab {
            id,
            title,
            display_url,
            webview,
        });
        self.active_tab_id = id;
        self.sync_all_views(None);
        Ok(id)
    }

    pub fn switch_tab(&mut self, window: &Window, id: u64) {
        if !self.tabs.iter().any(|t| t.id == id) {
            return;
        }
        self.active_tab_id = id;
        let rect = self.content_bounds(window);
        for tab in &self.tabs {
            if tab.id == id {
                let _ = tab.webview.set_bounds(rect);
                let _ = tab.webview.set_visible(true);
            } else {
                let _ = tab.webview.set_visible(false);
            }
        }
        self.sync_all_views(None);
    }

    pub fn close_tab(&mut self, window: &Window, id: u64) {
        let Some(pos) = self.tabs.iter().position(|t| t.id == id) else {
            return;
        };
        let removed = self.tabs.remove(pos);
        let _ = removed.webview.set_visible(false);
        drop(removed);

        if self.tabs.is_empty() {
            let _ = self.open_tab(window, None);
            return;
        }

        if self.active_tab_id == id {
            let next_idx = pos.saturating_sub(1).min(self.tabs.len() - 1);
            let next_id = self.tabs[next_idx].id;
            self.switch_tab(window, next_id);
        } else {
            self.sync_all_views(None);
        }
    }

    pub fn navigate_active(&mut self, raw_input: &str) {
        let engine = self.privacy.settings.read().unwrap().search_engine;
        let resolved = smart_url(raw_input, engine);
        let disp = normalize_display_url(&resolved);

        if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == self.active_tab_id) {
            tab.display_url = disp;
            let _ = tab.webview.load_url(&resolved);
        }
        self.sync_all_views(None);
    }

    pub fn handle_ipc(&mut self, window: &Window, raw_json: &str) {
        let Ok(cmd) = serde_json::from_str::<IpcCommand>(raw_json) else {
            return;
        };

        match cmd {
            IpcCommand::Navigate { input } => self.navigate_active(&input),
            IpcCommand::NewTab { url } => {
                let _ = self.open_tab(window, url);
            }
            IpcCommand::SwitchTab { id } => self.switch_tab(window, id),
            IpcCommand::CloseTab { id } => self.close_tab(window, id),
            IpcCommand::GoBack => {
                if let Some(tab) = self.active_tab() {
                    let _ = tab.webview.go_back();
                }
            }
            IpcCommand::GoForward => {
                if let Some(tab) = self.active_tab() {
                    let _ = tab.webview.go_forward();
                }
            }
            IpcCommand::Reload => {
                if let Some(tab) = self.active_tab() {
                    let _ = tab.webview.reload();
                }
            }
            IpcCommand::Panic => self.panic_wipe(window),
            IpcCommand::ToggleThemeStudio => {
                self.studio_open = !self.studio_open;
                if let Some(studio) = self.studio_webview.as_ref() {
                    let _ = studio.set_visible(self.studio_open);
                }
                self.relayout(window);
                self.sync_all_views(None);
            }
            IpcCommand::SelectPreset { preset } => {
                let persist = self.theme.read().unwrap().persist_to_disk;
                let mut next = ThemeConfig::from_preset(&preset);
                next.persist_to_disk = persist;
                self.apply_theme(window, next, Some(format!("Тема: {preset}")));
            }
            IpcCommand::UpdateTheme { theme } => {
                self.apply_theme(window, theme.sanitized(), None);
            }
            IpcCommand::ResetTheme => {
                self.apply_theme(
                    window,
                    ThemeConfig::default(),
                    Some("Тема сброшена".into()),
                );
            }
            IpcCommand::SelectSearchEngine { engine } => {
                self.privacy.settings.write().unwrap().search_engine =
                    SearchEngine::from_name(&engine);
                self.sync_all_views(None);
            }
            IpcCommand::UpdatePrivacy {
                block_trackers,
                upstream_proxy,
                search_engine,
                strip_tracking_params,
            } => {
                {
                    let mut guard = self.privacy.settings.write().unwrap();
                    guard.block_trackers = block_trackers;
                    guard.upstream_proxy = upstream_proxy
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty());
                    guard.search_engine = SearchEngine::from_name(&search_engine);
                    guard.strip_tracking_params = strip_tracking_params;
                }
                self.sync_all_views(Some("Настройки анонимности обновлены".into()));
            }
            IpcCommand::RequestState => self.sync_all_views(None),
        }
    }

    pub fn on_tab_title_changed(&mut self, id: u64, title: String) {
        if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id)
            && !title.trim().is_empty()
        {
            tab.title = title;
            self.sync_all_views(None);
        }
    }

    pub fn on_tab_url_changed(&mut self, id: u64, display_url: String) {
        if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) {
            tab.display_url = display_url;
            self.sync_all_views(None);
        }
    }

    pub fn refresh_stats_if_changed(&mut self) {
        let (total, blocked, _) = self.proxy_stats.snapshot();
        if (total, blocked) != self.last_pushed_stats {
            self.sync_all_views(None);
        }
    }

    /// Instant "Panic Button": destroys all open tabs, clears WebView2 browsing data,
    /// rotates to a fresh ephemeral user-data folder on disk, resets proxy stats, and opens a clean tab.
    pub fn panic_wipe(&mut self, window: &Window) {
        for tab in &self.tabs {
            let _ = tab.webview.clear_all_browsing_data();
            let _ = tab.webview.set_visible(false);
        }
        self.tabs.clear();

        let new_session_dir = self.privacy.rotate_session();
        self.content_context = WebContext::new(Some(new_session_dir));
        self.proxy_stats.reset();

        let _ = self.open_tab(window, None);
        self.relayout(window);
        self.sync_all_views(Some(
            "Сессия уничтожена — cookies, кэш и вкладки стёрты".into(),
        ));
    }

    pub fn relayout(&self, window: &Window) {
        let (win_w, win_h) = logical_window_size(window);
        if let Some(chrome) = self.chrome_webview.as_ref() {
            let _ = chrome.set_bounds(make_rect(0.0, 0.0, win_w, CHROME_HEIGHT));
        }

        let body_h = (win_h - CHROME_HEIGHT).max(10.0);
        if self.studio_open {
            let studio_w = STUDIO_WIDTH.min((win_w * 0.6).max(240.0));
            let content_w = (win_w - studio_w).max(60.0);
            if let Some(studio) = self.studio_webview.as_ref() {
                let _ = studio.set_bounds(make_rect(
                    content_w,
                    CHROME_HEIGHT,
                    studio_w,
                    body_h,
                ));
            }
            if let Some(tab) = self.active_tab() {
                let _ = tab
                    .webview
                    .set_bounds(make_rect(0.0, CHROME_HEIGHT, content_w, body_h));
            }
        } else if let Some(tab) = self.active_tab() {
            let _ = tab
                .webview
                .set_bounds(make_rect(0.0, CHROME_HEIGHT, win_w, body_h));
        }
    }

    pub fn shutdown_cleanup(&mut self) {
        for tab in &self.tabs {
            let _ = tab.webview.clear_all_browsing_data();
            let _ = tab.webview.set_visible(false);
        }
        self.tabs.clear();
        // Drop UI webviews & UI WebContext first so WebView2 releases file handles on ui_temp_dir
        drop(self.chrome_webview.take());
        drop(self.studio_webview.take());
        drop(self._ui_context.take());

        self.privacy.wipe_all_blocking();
        for _ in 0..8 {
            if !self.ui_temp_dir.exists() || fs::remove_dir_all(&self.ui_temp_dir).is_ok() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(80));
        }
    }

    fn apply_theme(&mut self, window: &Window, next: ThemeConfig, toast: Option<String>) {
        apply_window_backdrop(window, &next);
        next.save_or_remove();
        *self.theme.write().unwrap() = next;
        self.sync_all_views(toast);
    }

    fn active_tab(&self) -> Option<&Tab> {
        self.tabs.iter().find(|t| t.id == self.active_tab_id)
    }

    fn content_bounds(&self, window: &Window) -> Rect {
        let (win_w, win_h) = logical_window_size(window);
        let body_h = (win_h - CHROME_HEIGHT).max(10.0);
        let content_w = if self.studio_open {
            let studio_w = STUDIO_WIDTH.min((win_w * 0.6).max(240.0));
            (win_w - studio_w).max(60.0)
        } else {
            win_w
        };
        make_rect(0.0, CHROME_HEIGHT, content_w, body_h)
    }

    fn sync_all_views(&mut self, toast: Option<String>) {
        let (total, blocked, _) = self.proxy_stats.snapshot();
        self.last_pushed_stats = (total, blocked);

        let (block_trackers, upstream_proxy, search_engine, strip_tracking_params) = {
            let g = self.privacy.settings.read().unwrap();
            (
                g.block_trackers,
                g.upstream_proxy.clone().unwrap_or_default(),
                g.search_engine.as_str().to_string(),
                g.strip_tracking_params,
            )
        };

        let active_url = self
            .active_tab()
            .map(|t| t.display_url.clone())
            .unwrap_or_else(|| "veil://newtab".into());

        let tabs: Vec<TabSummary> = self
            .tabs
            .iter()
            .map(|t| TabSummary {
                id: t.id,
                title: t.title.clone(),
                url: t.display_url.clone(),
                active: t.id == self.active_tab_id,
            })
            .collect();

        let snapshot = UiStateSnapshot {
            tabs,
            active_url,
            session_id: self.privacy.short_session_id().to_string(),
            proxy_port: self.proxy_port,
            total_requests: total,
            blocked_requests: blocked,
            studio_open: self.studio_open,
            block_trackers,
            upstream_proxy,
            search_engine,
            strip_tracking_params,
            theme: self.theme.read().unwrap().clone(),
            toast,
        };

        let Ok(json) = serde_json::to_string(&snapshot) else {
            return;
        };
        let script = format!("if (window.__syncState) window.__syncState({json});");

        if let Some(chrome) = self.chrome_webview.as_ref() {
            let _ = chrome.evaluate_script(&script);
        }
        if let Some(studio) = self.studio_webview.as_ref() {
            let _ = studio.evaluate_script(&script);
        }
        for tab in &self.tabs {
            if tab.display_url == "veil://newtab" {
                let _ = tab.webview.evaluate_script(&script);
            }
        }
    }
}

impl Drop for BrowserController {
    fn drop(&mut self) {
        self.shutdown_cleanup();
    }
}

fn logical_window_size(window: &Window) -> (f64, f64) {
    let scale = window.scale_factor();
    let logical = window.inner_size().to_logical::<f64>(scale);
    (logical.width.max(320.0), logical.height.max(200.0))
}

fn make_rect(x: f64, y: f64, w: f64, h: f64) -> Rect {
    Rect {
        position: Position::Logical(LogicalPosition::new(x, y)),
        size: Size::Logical(LogicalSize::new(w.max(1.0), h.max(1.0))),
    }
}

pub fn is_newtab_alias(input: &str) -> bool {
    matches!(
        input.trim().to_ascii_lowercase().as_str(),
        "veil://newtab"
            | "veil://newtab/"
            | "http://veil.newtab"
            | "http://veil.newtab/"
            | "https://veil.newtab"
            | "https://veil.newtab/"
            | "about:newtab"
            | "about:blank"
    )
}

pub fn is_trusted_veil_uri(uri: &str) -> bool {
    let Ok(parsed) = Url::parse(uri.trim()) else {
        return false;
    };
    if parsed.scheme().eq_ignore_ascii_case("veil") {
        return true;
    }
    matches!(parsed.scheme(), "http" | "https")
        && parsed
            .host_str()
            .is_some_and(|h| h.eq_ignore_ascii_case("veil.newtab"))
}

pub fn normalize_display_url(raw: &str) -> String {
    if is_newtab_alias(raw) {
        "veil://newtab".to_string()
    } else {
        raw.to_string()
    }
}

/// Converts omnibox user input into either an internal URL, a direct HTTP/HTTPS URL,
/// or a privacy-respecting search engine query URL.
pub fn smart_url(raw_input: &str, engine: SearchEngine) -> String {
    let trimmed = raw_input.trim();
    if trimmed.is_empty() || is_newtab_alias(trimmed) {
        return INTERNAL_NEWTAB_URL.to_string();
    }

    if (trimmed.starts_with("http://") || trimmed.starts_with("https://"))
        && let Ok(parsed) = Url::parse(trimmed)
    {
        return parsed.to_string();
    }

    // No whitespace -> check if localhost, IP literal, or domain name
    if !trimmed.chars().any(char::is_whitespace) {
        let host_part = trimmed.split('/').next().unwrap_or(trimmed);
        let host_only = host_part.split(':').next().unwrap_or(host_part);

        if host_only.eq_ignore_ascii_case("localhost")
            || host_only.parse::<std::net::IpAddr>().is_ok()
            || host_part.starts_with("[::1]")
        {
            return format!("http://{trimmed}");
        }

        if let Some((_left, right)) = host_only.rsplit_once('.')
            && !right.is_empty()
            && right.len() >= 2
            && right.chars().all(|c| c.is_ascii_alphabetic())
        {
            let candidate = format!("https://{trimmed}");
            if let Ok(parsed) = Url::parse(&candidate) {
                return parsed.to_string();
            }
        }
    }

    let encoded: String = url::form_urlencoded::byte_serialize(trimmed.as_bytes()).collect();
    engine.search_url(&encoded)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_tab_engine_buttons_match_ipc_and_search_settings() {
        for engine in ["duckduckgo", "startpage", "brave"] {
            assert!(NEWTAB_HTML.contains(&format!("data-engine=\"{engine}\"")));
            let message = serde_json::json!({ "cmd": "select_search_engine", "engine": engine });
            let IpcCommand::SelectSearchEngine { engine: selected } =
                serde_json::from_value(message).unwrap()
            else {
                panic!("Unexpected new tab command");
            };
            assert_eq!(SearchEngine::from_name(&selected).as_str(), engine);
        }
    }

    #[test]
    fn smart_url_resolves_urls_domains_localhost_and_searches() {
        assert_eq!(
            smart_url("veil://newtab", SearchEngine::DuckDuckGo),
            INTERNAL_NEWTAB_URL
        );
        assert_eq!(
            smart_url("https://rust-lang.org/learn", SearchEngine::DuckDuckGo),
            "https://rust-lang.org/learn"
        );
        assert_eq!(
            smart_url("duckduckgo.com", SearchEngine::DuckDuckGo),
            "https://duckduckgo.com/"
        );
        assert_eq!(
            smart_url("localhost:3000/api", SearchEngine::DuckDuckGo),
            "http://localhost:3000/api"
        );
        assert_eq!(
            smart_url("127.0.0.1:8080", SearchEngine::DuckDuckGo),
            "http://127.0.0.1:8080"
        );

        let search = smart_url("rust anonymous browser", SearchEngine::DuckDuckGo);
        assert!(search.starts_with("https://duckduckgo.com/?q=rust+anonymous+browser"));

        let sp_search = smart_url("what is my ip", SearchEngine::Startpage);
        assert!(sp_search.starts_with("https://www.startpage.com/sp/search?query=what+is+my+ip"));
    }

    #[test]
    fn trusted_veil_uri_blocks_external_origins() {
        assert!(is_trusted_veil_uri("veil://newtab"));
        assert!(is_trusted_veil_uri("http://veil.newtab/"));
        assert!(!is_trusted_veil_uri("https://evil.example.com/veil://newtab"));
        assert!(!is_trusted_veil_uri("http://veil.newtab.attacker.com/"));
    }
}
