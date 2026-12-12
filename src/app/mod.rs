pub(crate) mod shortcuts;
mod tray;

use std::{cell::Cell, collections::VecDeque, rc::Rc, sync::Arc, time::Instant};

use anyhow::Result;
use async_channel::{Receiver, Sender};
use global_hotkey::GlobalHotKeyEvent;
use gpui::{App, AppContext, Bounds, Context, Entity, WindowBounds, WindowHandle, WindowOptions, px, size};
use gpui_component::Root;
use tokio::{runtime::Handle, sync::mpsc};
use tray_icon::{MouseButton, MouseButtonState, TrayIconEvent};

use crate::{
    features::{
        settings::{AppSettings, Layout, Settings, ThemePreference, apply_theme},
        sonar::{AppRuntime, AppSnapshot, Change, Channel, Mixer, SonarAction, run_sonar},
        updates::{UpdateEvent, Updates, check_periodically},
    },
    views::{MainView, PopupKind},
    windows,
};

use self::{shortcuts::Hotkeys, tray::Tray};

#[derive(Clone)]
pub(crate) enum Notice {
    Error(String),
    Warning(String),
    Success(String),
    Info(String),
}

pub(crate) enum Event {
    Show,
    Popup(PopupKind, (i32, i32)),
    Dismiss(gpui::WindowId),
    SetLayout(Layout),
    Adjusted(Result<Mixer, String>),
    Hotkey(GlobalHotKeyEvent),
    Quit,
    Sonar(SonarAction),
    Save(AppSettings),
    SetTheme(ThemePreference),
    Snapshot(Box<AppSnapshot>),
    Notice(String),
    Update(UpdateEvent),
}

pub(crate) struct Desktop {
    events: Sender<Event>,
    actions: mpsc::UnboundedSender<SonarAction>,
    runtime: Arc<AppRuntime>,
    executor: Handle,
    snapshot: Entity<AppSnapshot>,
    notice: Entity<Option<Notice>>,
    updates: Entity<Updates>,
    window: Option<WindowHandle<Root>>,
    popup: Option<(PopupKind, WindowHandle<Root>)>,
    dismissed: Option<(PopupKind, Instant)>,
    adjustments: VecDeque<(Channel, Change)>,
    tray: Tray,
    hotkeys: Hotkeys,
    settings: Settings,
}

impl Desktop {
    pub fn start(events: Sender<Event>, receiver: Receiver<Event>, executor: Handle, cx: &mut App) -> Result<()> {
        let executable = std::env::current_exe()?;
        let installation = windows::installer_kind(&executable);
        let settings = Settings::load(&executable, installation.is_some())?;
        let runtime = AppRuntime::new(settings.current().clone())?;
        let initial_snapshot = executor.block_on(runtime.snapshot());
        let snapshot = cx.new(|_| initial_snapshot);
        let notice = cx.new(|_| None);
        let updates = Updates::new(installation.unwrap_or(windows::InstallerKind::Nsis))?;
        let updates = cx.new(|_| updates);
        let tray = Tray::new()?;
        let mut hotkeys = Hotkeys::new()?;
        if let Err(message) = hotkeys.set_user(&settings.current().shortcut) {
            let _ = events.try_send(Event::Notice(message));
        }
        if let Some(message) = hotkeys.set_media(settings.current().media_keys_enabled) {
            let _ = events.try_send(Event::Notice(message));
        }

        let (actions, requests) = mpsc::unbounded_channel();
        executor.spawn(run_sonar(runtime.clone(), requests, events.clone()));
        executor.spawn(check_periodically(events.clone()));
        let send = events.clone();
        GlobalHotKeyEvent::set_event_handler(Some(move |key| {
            let _ = send.try_send(Event::Hotkey(key));
        }));
        let send = events.clone();
        TrayIconEvent::set_event_handler(Some(move |event| match event {
            TrayIconEvent::Click {
                button,
                button_state,
                position,
                ..
            } => {
                let kind = match (button, button_state) {
                    (MouseButton::Left, MouseButtonState::Down) => PopupKind::Mixer,
                    (MouseButton::Right, MouseButtonState::Up) => PopupKind::Menu,
                    _ => return,
                };
                let _ = send.try_send(Event::Popup(kind, (position.x as i32, position.y as i32)));
            }
            TrayIconEvent::DoubleClick {
                button: MouseButton::Left,
                ..
            } => {
                let _ = send.try_send(Event::Show);
            }
            _ => {}
        }));

        let desktop = cx.new(|_| Self {
            events,
            actions,
            runtime,
            executor,
            snapshot,
            notice,
            updates,
            window: None,
            popup: None,
            dismissed: None,
            adjustments: VecDeque::new(),
            tray,
            hotkeys,
            settings,
        });
        cx.spawn(async move |cx| {
            while let Ok(event) = receiver.recv().await {
                if desktop.update(cx, |desktop, cx| desktop.handle(event, cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
        Ok(())
    }

    fn handle(&mut self, event: Event, cx: &mut Context<Self>) {
        match event {
            Event::Show => {
                self.dismiss(cx);
                self.show(cx)
            }
            Event::Popup(kind, anchor) => {
                if let Some((open, _)) = self.popup {
                    self.dismiss(cx);
                    if open == kind {
                        return;
                    }
                } else if self
                    .dismissed
                    .take()
                    .is_some_and(|(last, at)| last == kind && at.elapsed().as_millis() < 180)
                {
                    return;
                }
                self.open_popup(kind, anchor, cx);
            }
            Event::Dismiss(id) => {
                if self.popup.is_some_and(|(_, handle)| handle.window_id() == id) {
                    self.dismiss(cx);
                }
            }
            Event::Quit => cx.quit(),
            Event::SetLayout(layout) => {
                if let Err(error) = self.settings.set_layout(layout) {
                    self.notice(error.to_string(), cx);
                    return;
                }
                self.snapshot.update(cx, |s, cx| {
                    s.settings.layout = layout;
                    cx.notify()
                });
            }
            Event::Sonar(SonarAction::Adjust(channel, change)) => {
                if self.snapshot.read(cx).mixer.personal[channel as usize].is_none() {
                    return;
                }
                let pending = &mut self.adjustments;
                if pending.is_empty() {
                    let _ = self.actions.send(SonarAction::Adjust(channel, change));
                }
                if pending.len() > 1
                    && matches!(change, Change::Volume(_))
                    && matches!(pending.back(), Some((last, Change::Volume(_))) if *last == channel)
                {
                    pending.pop_back();
                }
                pending.push_back((channel, change));
                self.snapshot.update(cx, |s, cx| {
                    if let Some(level) = &mut s.mixer.personal[channel as usize] {
                        change.apply(level)
                    }
                    cx.notify()
                });
            }
            Event::Adjusted(result) => {
                self.adjustments.pop_front();
                match result {
                    Ok(mut mixer) => {
                        self.overlay(&mut mixer);
                        self.snapshot.update(cx, |s, cx| {
                            s.mixer = mixer;
                            cx.notify()
                        });
                        if let Some(&(channel, change)) = self.adjustments.front() {
                            let _ = self.actions.send(SonarAction::Adjust(channel, change));
                        }
                    }
                    Err(error) => {
                        self.adjustments.clear();
                        self.notice(error, cx);
                        let _ = self.actions.send(SonarAction::Refresh);
                    }
                }
            }
            Event::Hotkey(key) => {
                if self.hotkeys.handle(key, &self.runtime, &self.executor, &self.events) {
                    let _ = self.actions.send(SonarAction::Toggle);
                }
            }
            Event::Sonar(action) => {
                let _ = self.actions.send(action);
            }
            Event::Save(settings) => {
                let message = match self.settings.save(settings, &mut self.hotkeys) {
                    Ok(warning) => {
                        let _ = self
                            .actions
                            .send(SonarAction::Settings(self.settings.current().clone()));
                        warning
                            .map(Notice::Warning)
                            .unwrap_or_else(|| Notice::Success("설정을 저장했습니다".into()))
                    }
                    Err(error) => Notice::Error(format!("설정을 저장하지 못했습니다: {error:#}")),
                };
                self.set_notice(message, cx);
            }
            Event::SetTheme(preference) => {
                if let Err(error) = self.set_theme(preference, cx) {
                    self.notice(format!("테마를 저장하지 못했습니다: {error:#}"), cx);
                }
            }
            Event::Snapshot(mut snapshot) => {
                snapshot.settings = self.settings.current().clone();
                self.overlay(&mut snapshot.mixer);
                if let Err(error) = self.tray.update(&snapshot) {
                    eprintln!("트레이를 갱신할 수 없습니다: {error:#}");
                }
                self.snapshot.update(cx, |current, cx| {
                    *current = *snapshot;
                    cx.notify();
                });
            }
            Event::Notice(message) => self.notice(message, cx),
            Event::Update(event) => {
                let notice = self.updates.update(cx, |updates, cx| {
                    updates.handle(event, &self.events, &self.executor, cx)
                });
                if let Some(notice) = notice {
                    self.set_notice(notice, cx);
                }
            }
        }
    }

    fn overlay(&self, mixer: &mut Mixer) {
        for &(channel, change) in &self.adjustments {
            if let Some(level) = &mut mixer.personal[channel as usize] {
                change.apply(level)
            }
        }
    }

    fn dismiss(&mut self, cx: &mut Context<Self>) {
        if let Some((kind, handle)) = self.popup.take() {
            self.dismissed = Some((kind, Instant::now()));
            let _ = handle.update(cx, |_, window, _| window.remove_window());
        }
    }

    fn open_popup(&mut self, kind: PopupKind, anchor: (i32, i32), cx: &mut Context<Self>) {
        let width = px(windows::POPUP_WIDTH as f32);
        let options = WindowOptions {
            kind: gpui::WindowKind::PopUp,
            titlebar: None,
            is_resizable: false,
            is_minimizable: false,
            is_movable: false,
            show: false,
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, size(width, width), cx))),
            ..Default::default()
        };
        let snapshot = self.snapshot.clone();
        let notice = self.notice.clone();
        let events = self.events.clone();
        let preference = self.settings.current().theme;
        match cx.open_window(options, |window, cx| {
            window.set_window_title(match kind {
                PopupKind::Mixer => "Better Sonar Mini",
                PopupKind::Menu => "Better Sonar Menu",
            });
            apply_theme(preference, window, cx);
            let last_size = Cell::new(None);
            let resize = Rc::new(move |height, window: &gpui::Window, cx: &App| {
                let size = (height, window.scale_factor());
                let previous = last_size.replace(Some(size));
                if previous.is_none() {
                    window.activate_window();
                }
                if previous != Some(size) {
                    windows::position_popup(window, cx, anchor, height);
                }
            });
            let view = cx.new(|cx| MainView::new(snapshot, None, notice, events, Some((kind, resize)), window, cx));
            cx.new(|cx| Root::new(view, window, cx))
        }) {
            Ok(handle) => {
                self.popup = Some((kind, handle));
                let _ = self.actions.send(SonarAction::Refresh);
            }
            Err(e) => self.notice(e.to_string(), cx),
        }
    }

    fn show(&mut self, cx: &mut App) {
        if let Some(handle) = self.window
            && handle
                .update(cx, |root, window, cx| {
                    if let Ok(view) = root.view().clone().downcast::<MainView>() {
                        view.update(cx, MainView::show_mixer);
                    }
                    windows::show(window)
                })
                .is_ok()
        {
            return;
        }
        let snapshot = self.snapshot.clone();
        let updates = self.updates.clone();
        let notice = self.notice.clone();
        let events = self.events.clone();
        let preference = self.settings.current().theme;
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                None,
                size(px(660.), px(640.)),
                cx,
            ))),
            window_min_size: Some(size(px(520.), px(630.))),
            ..WindowOptions::default()
        };
        match cx.open_window(options, |window, cx| {
            window.set_window_title(windows::PRODUCT_NAME);
            apply_theme(preference, window, cx);
            window.on_window_should_close(cx, |window, _| {
                windows::hide(window);
                false
            });
            let view = cx.new(|cx| MainView::new(snapshot, Some(updates), notice, events, None, window, cx));
            cx.new(|cx| Root::new(view, window, cx))
        }) {
            Ok(handle) => {
                self.window = Some(handle);
                cx.activate(true);
            }
            Err(error) => self.notice(format!("창을 열 수 없습니다: {error:#}"), cx),
        }
    }

    fn set_theme(&mut self, preference: ThemePreference, cx: &mut App) -> Result<()> {
        if !self.settings.set_theme(preference)? {
            return Ok(());
        }
        self.snapshot.update(cx, |snapshot, cx| {
            snapshot.settings.theme = preference;
            cx.notify();
        });
        if let Some(handle) = self.window {
            let _ = handle.update(cx, |_, window, cx| apply_theme(preference, window, cx));
        }
        if let Some((_, handle)) = self.popup {
            let _ = handle.update(cx, |_, window, cx| apply_theme(preference, window, cx));
        }
        Ok(())
    }

    fn notice(&self, message: String, cx: &mut App) {
        self.set_notice(Notice::Error(message), cx);
    }

    fn set_notice(&self, message: Notice, cx: &mut App) {
        if let Notice::Error(error) | Notice::Warning(error) = &message {
            eprintln!("{error}");
        }
        self.notice.update(cx, |notice, cx| {
            *notice = Some(message);
            cx.notify();
        });
    }
}
