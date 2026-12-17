use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};
use std::thread;
use std::time::Duration;
use uuid::Uuid;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SearchEngine {
    #[default]
    DuckDuckGo,
    Startpage,
    Brave,
}

impl SearchEngine {
    pub fn from_name(name: &str) -> Self {
        match name.trim().to_ascii_lowercase().as_str() {
            "startpage" => Self::Startpage,
            "brave" => Self::Brave,
            _ => Self::DuckDuckGo,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::DuckDuckGo => "duckduckgo",
            Self::Startpage => "startpage",
            Self::Brave => "brave",
        }
    }

    pub fn search_url(&self, encoded_query: &str) -> String {
        match self {
            Self::DuckDuckGo => format!("https://duckduckgo.com/?q={encoded_query}&kae=d&k1=-1"),
            Self::Startpage => format!("https://www.startpage.com/sp/search?query={encoded_query}"),
            Self::Brave => format!("https://search.brave.com/search?q={encoded_query}"),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrivacySettings {
    pub block_trackers: bool,
    /// Optional upstream proxy URL, e.g. `socks5://127.0.0.1:9050` or `http://127.0.0.1:8080`
    pub upstream_proxy: Option<String>,
    pub search_engine: SearchEngine,
    pub strip_tracking_params: bool,
}

impl Default for PrivacySettings {
    fn default() -> Self {
        Self {
            block_trackers: true,
            upstream_proxy: None,
            search_engine: SearchEngine::DuckDuckGo,
            strip_tracking_params: true,
        }
    }
}

pub type SharedPrivacySettings = Arc<RwLock<PrivacySettings>>;

/// Manages ephemeral WebView2 profile directories, session IDs, and guaranteed wipe on exit/panic.
pub struct PrivacyManager {
    base_temp_dir: PathBuf,
    current_session_id: String,
    current_session_dir: PathBuf,
    retired_dirs: Vec<PathBuf>,
    pub settings: SharedPrivacySettings,
}

impl PrivacyManager {
    pub fn new() -> Self {
        let base_temp_dir = std::env::temp_dir().join("veil-browser-ephemeral");
        Self::with_base_dir(base_temp_dir)
    }

    pub fn with_base_dir(base_temp_dir: PathBuf) -> Self {
        let _ = fs::create_dir_all(&base_temp_dir);
        // Best-effort sweep of any leftover directories from a previous force-killed process
        sweep_leftover_dirs(&base_temp_dir, None);

        let (session_id, session_dir) = create_fresh_session(&base_temp_dir);
        Self {
            base_temp_dir,
            current_session_id: session_id,
            current_session_dir: session_dir,
            retired_dirs: Vec::new(),
            settings: Arc::new(RwLock::new(PrivacySettings::default())),
        }
    }

    #[cfg(test)]
    pub fn session_id(&self) -> &str {
        &self.current_session_id
    }

    pub fn short_session_id(&self) -> &str {
        &self.current_session_id[..8.min(self.current_session_id.len())]
    }

    pub fn session_dir(&self) -> &Path {
        &self.current_session_dir
    }

    /// Rotates to a brand-new ephemeral session directory and schedules physical deletion
    /// of the previous directory (retrying briefly if WebView2 child processes are still releasing handles).
    pub fn rotate_session(&mut self) -> PathBuf {
        let old_dir = self.current_session_dir.clone();
        let (new_id, new_dir) = create_fresh_session(&self.base_temp_dir);
        self.current_session_id = new_id;
        self.current_session_dir = new_dir.clone();

        if fs::remove_dir_all(&old_dir).is_err() {
            self.retired_dirs.push(old_dir.clone());
            spawn_retry_delete(old_dir);
        }

        // Also retry deleting any previously retired dirs
        self.retired_dirs.retain(|dir| dir.exists() && fs::remove_dir_all(dir).is_err());

        new_dir
    }

    /// Forces cleanup of current and retired ephemeral session directories on shutdown.
    pub fn wipe_all_blocking(&mut self) {
        let targets: Vec<PathBuf> = self
            .retired_dirs
            .drain(..)
            .chain(std::iter::once(self.current_session_dir.clone()))
            .collect();

        for attempt in 0..8 {
            let mut remaining = false;
            for dir in &targets {
                if dir.exists() && fs::remove_dir_all(dir).is_err() {
                    remaining = true;
                }
            }
            if !remaining {
                break;
            }
            if attempt < 7 {
                thread::sleep(Duration::from_millis(90));
            }
        }
    }
}

impl Drop for PrivacyManager {
    fn drop(&mut self) {
        self.wipe_all_blocking();
    }
}

fn create_fresh_session(base: &Path) -> (String, PathBuf) {
    let id = Uuid::new_v4().to_string();
    let dir = base.join(format!("session-{id}"));
    let _ = fs::create_dir_all(&dir);
    (id, dir)
}

fn sweep_leftover_dirs(base: &Path, keep: Option<&Path>) {
    if let Ok(entries) = fs::read_dir(base) {
        for entry in entries.flatten() {
            let path = entry.path();
            if Some(path.as_path()) == keep {
                continue;
            }
            if path.is_dir() {
                let _ = fs::remove_dir_all(&path);
            }
        }
    }
}

fn spawn_retry_delete(path: PathBuf) {
    thread::spawn(move || {
        for _ in 0..15 {
            if !path.exists() || fs::remove_dir_all(&path).is_ok() {
                return;
            }
            thread::sleep(Duration::from_millis(200));
        }
    });
}

/// Client-side JavaScript injected into every content tab before page scripts execute.
/// Enforces Global Privacy Control, Do Not Track, and strips tracking query parameters.
pub fn content_privacy_init_script(strip_tracking_params: bool) -> String {
    format!(
        r#"
(function() {{
  try {{
    Object.defineProperty(navigator, 'doNotTrack', {{ get: () => '1', configurable: true }});
    Object.defineProperty(navigator, 'globalPrivacyControl', {{ get: () => true, configurable: true }});
  }} catch (_) {{}}

  const stripParams = {strip};
  if (stripParams && window.location && window.location.search) {{
    try {{
      const url = new URL(window.location.href);
      const dropExact = new Set([
        'fbclid', 'gclid', 'dclid', 'yclid', 'msclkid', 'twclid', 'igshid',
        'mc_cid', 'mc_eid', '_hsenc', '_hsmi', 'oly_anon_id', 'oly_enc_id', 'vero_id'
      ]);
      let changed = false;
      for (const key of Array.from(url.searchParams.keys())) {{
        const lower = key.toLowerCase();
        if (lower.startsWith('utm_') || dropExact.has(lower)) {{
          url.searchParams.delete(key);
          changed = true;
        }}
      }}
      if (changed && window.history && window.history.replaceState) {{
        window.history.replaceState(null, '', url.toString());
      }}
    }} catch (_) {{}}
  }}
}})();
"#,
        strip = if strip_tracking_params { "true" } else { "false" }
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ephemeral_session_creates_rotates_and_wipes() {
        let test_root = std::env::temp_dir().join(format!("veil-test-{}", Uuid::new_v4()));
        let mut mgr = PrivacyManager::with_base_dir(test_root.clone());

        let first_id = mgr.session_id().to_string();
        let first_dir = mgr.session_dir().to_path_buf();
        assert!(first_dir.exists());

        // Simulate writing cache/cookie file inside session dir
        fs::write(first_dir.join("Cookies"), b"dummy-cookie").unwrap();
        assert!(first_dir.join("Cookies").exists());

        // Rotate session ("Panic button")
        let second_dir = mgr.rotate_session();
        assert_ne!(first_id, mgr.session_id());
        assert!(second_dir.exists());
        assert!(!first_dir.exists(), "Old session directory must be deleted on rotation");

        // Drop wipes active session too
        drop(mgr);
        assert!(!second_dir.exists(), "Active session directory must be wiped on drop");
        let _ = fs::remove_dir_all(&test_root);
    }
}
