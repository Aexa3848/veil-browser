use crate::theme::ThemeConfig;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone)]
pub enum UserEvent {
    IpcMessage(String),
    TabTitleChanged { id: u64, title: String },
    TabUrlChanged { id: u64, url: String },
    OpenUrlInNewTab(String),
    RefreshStats,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum IpcCommand {
    Navigate { input: String },
    NewTab { url: Option<String> },
    SwitchTab { id: u64 },
    CloseTab { id: u64 },
    GoBack,
    GoForward,
    Reload,
    Panic,
    ToggleThemeStudio,
    SelectPreset { preset: String },
    UpdateTheme { theme: ThemeConfig },
    ResetTheme,
    SelectSearchEngine {
        engine: String,
    },
    UpdatePrivacy {
        block_trackers: bool,
        upstream_proxy: Option<String>,
        search_engine: String,
        strip_tracking_params: bool,
    },
    RequestState,
}

#[derive(Debug, Clone, Serialize)]
pub struct TabSummary {
    pub id: u64,
    pub title: String,
    pub url: String,
    pub active: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct UiStateSnapshot {
    pub tabs: Vec<TabSummary>,
    pub active_url: String,
    pub session_id: String,
    pub proxy_port: u16,
    pub total_requests: u64,
    pub blocked_requests: u64,
    pub studio_open: bool,
    pub block_trackers: bool,
    pub upstream_proxy: String,
    pub search_engine: String,
    pub strip_tracking_params: bool,
    pub theme: ThemeConfig,
    pub toast: Option<String>,
}
