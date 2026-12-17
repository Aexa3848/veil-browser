#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod blocklist;
mod browser;
mod ipc;
mod privacy;
mod proxy;
mod theme;

use browser::BrowserController;
use ipc::UserEvent;
use privacy::PrivacyManager;
use std::time::Duration;
use tao::dpi::LogicalSize;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tao::window::WindowBuilder;
use theme::ThemeConfig;

fn main() {
    if let Err(err) = run() {
        eprintln!("Veil Browser error: {err}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    // 1. Initialize ephemeral privacy session & load UI theme preferences
    let privacy = PrivacyManager::new();
    let initial_theme = ThemeConfig::load();

    // 2. Start the built-in local Rust filtering HTTP/CONNECT proxy on 127.0.0.1:0
    let proxy_handle = proxy::spawn_background_proxy(privacy.settings.clone())?;

    // 3. Create window & custom UserEvent loop
    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let proxy_event = event_loop.create_proxy();

    let builder = WindowBuilder::new();
    #[cfg(windows)]
    let builder = {
        use tao::dpi::PhysicalSize;
        use tao::platform::windows::{IconExtWindows, WindowBuilderExtWindows};
        use tao::window::Icon;

        let icon = |size| Icon::from_resource(101, Some(PhysicalSize::new(size, size))).ok();
        builder
            .with_window_icon(icon(32))
            .with_taskbar_icon(icon(64))
    };
    let window = builder
        .with_title(format!(
            "Veil Browser — Анонимная сессия [{}]",
            blocklist::blocklist_size()
        ))
        .with_inner_size(LogicalSize::new(1280.0, 840.0))
        .with_min_inner_size(LogicalSize::new(720.0, 480.0))
        .with_transparent(true)
        .build(&event_loop)?;

    // 4. Build multi-webview browser controller
    let mut controller = Some(BrowserController::new(
        &window,
        proxy_event.clone(),
        privacy,
        initial_theme,
        proxy_handle.addr.port(),
        proxy_handle.stats,
    )?);

    // 5. Lightweight background ticker to push live blocked-tracker counts when changed
    std::thread::Builder::new()
        .name("veil-stats-ticker".into())
        .spawn(move || loop {
            std::thread::sleep(Duration::from_millis(1200));
            if proxy_event.send_event(UserEvent::RefreshStats).is_err() {
                break;
            }
        })?;

    // 6. Run main event loop and guarantee full ephemeral wipe on exit
    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;

        match event {
            Event::WindowEvent {
                event: WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. },
                ..
            } => {
                if let Some(ctrl) = controller.as_ref() {
                    ctrl.relayout(&window);
                }
            }
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                if let Some(mut ctrl) = controller.take() {
                    ctrl.shutdown_cleanup();
                }
                *control_flow = ControlFlow::Exit;
            }
            Event::UserEvent(user_evt) => {
                if let Some(ctrl) = controller.as_mut() {
                    match user_evt {
                        UserEvent::IpcMessage(raw) => ctrl.handle_ipc(&window, &raw),
                        UserEvent::TabTitleChanged { id, title } => {
                            ctrl.on_tab_title_changed(id, title)
                        }
                        UserEvent::TabUrlChanged { id, url } => ctrl.on_tab_url_changed(id, url),
                        UserEvent::OpenUrlInNewTab(url) => {
                            let _ = ctrl.open_tab(&window, Some(url));
                        }
                        UserEvent::RefreshStats => ctrl.refresh_stats_if_changed(),
                    }
                }
            }
            Event::LoopDestroyed => {
                if let Some(mut ctrl) = controller.take() {
                    ctrl.shutdown_cleanup();
                }
            }
            _ => {}
        }
    });
}
