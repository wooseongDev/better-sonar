mod devices;
mod editor;
mod mixer;
mod tray_menu;
mod volume_slider;

use std::rc::Rc;

use self::devices::{Device, DeviceSelect};
use super::{hint, title};
use crate::{
    app::{Event, Notice},
    features::{
        settings::{Layout, SettingsForm, ThemePreference, appearance_panel, apply_theme},
        sonar::{AppSnapshot, Change, Channel, ConnectionStatus, SonarAction},
        updates::{Updates, update_panel},
    },
    windows,
};
use async_channel::Sender;
use gpui::{
    App, AppContext, Context, Div, Entity, FocusHandle, KeyDownEvent, Subscription, Window, div, prelude::*, px,
};
use gpui_component::{
    ActiveTheme, Disableable, Icon, IconName, Sizable, StyledExt,
    alert::Alert,
    button::{Button, ButtonVariants},
    tab::{Tab, TabBar},
};

#[derive(Clone, Copy, PartialEq)]
enum Page {
    Mixer,
    Devices,
    Settings,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum PopupKind {
    Mixer,
    Menu,
}

type PopupResize = Rc<dyn Fn(i32, &Window, &App)>;

pub(crate) struct MainView {
    snapshot: Entity<AppSnapshot>,
    settings: Option<Entity<SettingsForm>>,
    updates: Option<Entity<Updates>>,
    notice: Entity<Option<Notice>>,
    events: Sender<Event>,
    popup: Option<(PopupKind, PopupResize)>,
    focus: FocusHandle,
    page: Page,
    stream: bool,
    devices: [DeviceSelect; 3],
    layout: Option<Layout>,
    _subscriptions: Vec<Subscription>,
}
fn row() -> Div {
    div().flex().items_center().gap_2()
}
fn pair() -> Div {
    row().justify_between().w_full()
}
fn column() -> Div {
    div().flex().flex_col().w_full().min_w_0()
}
fn icon(name: impl Into<gpui::SharedString>) -> Icon {
    Icon::empty().path(name).with_size(px(18.))
}
impl MainView {
    pub(crate) fn new(
        snapshot: Entity<AppSnapshot>,
        updates: Option<Entity<Updates>>,
        notice: Entity<Option<Notice>>,
        events: Sender<Event>,
        popup: Option<(PopupKind, PopupResize)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let settings = updates
            .as_ref()
            .map(|_| cx.new(|cx| SettingsForm::new(snapshot.clone(), events.clone(), window, cx)));
        if popup.is_some() {
            let close = events.clone();
            window.on_window_should_close(cx, move |window, _| {
                let _ = close.try_send(Event::Dismiss(window.window_handle().window_id()));
                false
            });
        }
        let focus = cx.focus_handle();
        window.focus(&focus);
        let mut subscriptions = vec![
            cx.observe_in(&snapshot, window, |view, _, window, cx| {
                for device in &mut view.devices {
                    device.sync(&view.snapshot, window, cx);
                }
                cx.notify();
            }),
            cx.observe(&notice, |_, _, cx| cx.notify()),
            cx.observe_window_appearance(window, |view, window, cx| {
                if view.snapshot.read(cx).settings.theme == ThemePreference::System {
                    apply_theme(ThemePreference::System, window, cx)
                }
            }),
            cx.observe_window_activation(window, |view, window, cx| {
                if !window.is_window_active() && view.popup.is_some() {
                    let _ = view.events.try_send(Event::Dismiss(window.window_handle().window_id()));
                }
                if !window.is_window_active() && view.stream {
                    view.stream = false;
                    cx.notify()
                }
            }),
        ];
        if let Some(updates) = &updates {
            subscriptions.push(cx.observe(updates, |_, _, cx| cx.notify()))
        }
        let devices = Device::ALL.map(|target| {
            let device = DeviceSelect::new(target, &snapshot, window, cx);
            subscriptions.push(
                cx.subscribe_in(&device.state, window, move |view, _, event, window, cx| {
                    devices::confirm(view, target, event, window, cx);
                }),
            );
            if popup.is_some() && target == Device::Personal {
                subscriptions.push(cx.observe(&device.state, |_, _, cx| cx.notify()));
            }
            device
        });
        Self {
            snapshot,
            settings,
            updates,
            notice,
            events,
            popup,
            focus,
            page: Page::Mixer,
            stream: false,
            devices,
            layout: None,
            _subscriptions: subscriptions,
        }
    }

    fn is_tray_menu(&self) -> bool {
        matches!(self.popup, Some((PopupKind::Menu, _)))
    }

    pub(crate) fn show_mixer(&mut self, cx: &mut Context<Self>) {
        self.page = Page::Mixer;
        self.layout = None;
        self.stream = false;
        cx.notify();
    }

    fn adjust(&self, channel: Channel, change: Change) {
        let _ = self.events.try_send(Event::Sonar(SonarAction::Adjust(channel, change)));
    }
    fn header(&self, cx: &Context<Self>) -> Div {
        let bar = pair().pb_3().border_b_1().border_color(cx.theme().border).child(
            row().child(icon("ghost")).child(div().font_semibold().child(
                if self.popup.is_some() && !self.is_tray_menu() {
                    "Personal"
                } else {
                    "Better Sonar"
                },
            )),
        );
        if self.popup.is_some() {
            return bar.child(self.status(cx));
        }
        bar.child(self.tabs(
            "pages",
            ["믹서", "장치", "설정"],
            192.,
            self.page as usize,
            Self::select_page,
            cx,
        ))
    }

    fn select_page(&mut self, index: usize, cx: &mut Context<Self>) {
        self.page = [Page::Mixer, Page::Devices, Page::Settings][index];
        self.layout = None;
        self.stream = false;
        if let Some(form) = &self.settings {
            form.update(cx, |form, cx| {
                form.devices_page = self.page == Page::Devices;
                cx.notify()
            });
        }
        cx.notify()
    }

    fn tabs<const N: usize>(
        &self,
        id: &'static str,
        labels: [&'static str; N],
        width: f32,
        selected: usize,
        select: fn(&mut Self, usize, &mut Context<Self>),
        cx: &Context<Self>,
    ) -> impl IntoElement + use<N> {
        let border = cx.theme().ring;
        div()
            .id(id)
            .debug_selector(|| id.into())
            .focusable()
            .tab_stop(true)
            .rounded_md()
            .border_1()
            .border_color(gpui::transparent_black())
            .focus(|d| d.border_color(border))
            .on_key_down(cx.listener(move |view, event: &KeyDownEvent, _, cx| {
                let index = match event.keystroke.key.as_str() {
                    "left" => (selected + N - 1) % N,
                    "right" => (selected + 1) % N,
                    _ => return,
                };
                select(view, index, cx);
                cx.stop_propagation();
            }))
            .child(
                TabBar::new(id)
                    .segmented()
                    .small()
                    .w(px(width))
                    .children(labels.map(|label| Tab::new().label(label).flex_1()))
                    .selected_index(selected)
                    .on_click(cx.listener(move |view, index: &usize, _, cx| select(view, *index, cx))),
            )
    }
    fn status(&self, cx: &App) -> Div {
        let connected = self.snapshot.read(cx).status == ConnectionStatus::Connected;
        row()
            .text_xs()
            .text_color(cx.theme().muted_foreground)
            .child(div().size(px(7.)).rounded_full().bg(if connected {
                cx.theme().slider_bar
            } else {
                cx.theme().muted_foreground
            }))
            .child(if connected {
                "Sonar 연결됨"
            } else {
                "연결 대기 중"
            })
    }
    fn back(&self, cx: &Context<Self>) -> Button {
        Button::new("back")
            .ghost()
            .icon(IconName::ArrowLeft)
            .on_click(cx.listener(|view, _, _, cx| {
                view.layout = None;
                cx.notify()
            }))
    }
}
impl Render for MainView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let s = self.snapshot.read(cx);
        let mini = self.popup.is_some();
        let mut body = column()
            .debug_selector(|| "main-body".into())
            .gap_3()
            .p_4()
            .text_sm()
            .text_color(cx.theme().foreground);
        if !mini || self.layout.is_none() {
            body = body.child(self.header(cx))
        }
        if let Some(notice) = self.notice.read(cx).clone() {
            let alert = match notice {
                Notice::Error(message) => Alert::error("notice", message),
                Notice::Warning(message) => Alert::warning("notice", message),
                Notice::Success(message) => Alert::success("notice", message),
                Notice::Info(message) => Alert::info("notice", message),
            };
            let notice = self.notice.clone();
            body = body.child(
                div()
                    .debug_selector(|| "notice".into())
                    .w_full()
                    .child(alert.small().on_close(move |_, _, cx| {
                        notice.update(cx, |value, cx| {
                            *value = None;
                            cx.notify();
                        });
                    })),
            );
        }
        if self.is_tray_menu() {
            body = body.child(self.tray_menu(cx))
        } else if let Some(layout) = self.layout {
            body = body.child(self.editor(layout, cx))
        } else if let (Some(settings), Some(updates)) = (&self.settings, &self.updates) {
            body = match self.page {
                Page::Mixer => body.child(self.mixer(cx)),
                Page::Devices => body
                    .child(title("오디오 장치"))
                    .when(s.status == ConnectionStatus::Connected, |d| {
                        d.children(Device::ALL.map(|target| self.device(target, cx)))
                    })
                    .when(
                        s.status != ConnectionStatus::Connected || s.settings.has_missing_output(&s.devices),
                        |d| d.child(hint(cx, s.message.clone().into())),
                    )
                    .child(settings.clone()),
                Page::Settings => body
                    .child(pair().child(title("미니 믹서")).child(self.edit(cx)))
                    .child(settings.clone())
                    .child(appearance_panel(s.settings.theme, &self.events, cx))
                    .child(update_panel(updates.read(cx), &self.events, cx)),
            };
            body = body.child(
                pair().pt_2().child(self.status(cx)).child(
                    Button::new("hide")
                        .ghost()
                        .label("트레이로 돌아가기")
                        .on_click(|_, window, _| windows::hide(window)),
                ),
            );
        } else {
            body = body.child(self.mixer(cx))
        }
        if mini && !self.is_tray_menu() && self.layout.is_none() && s.status == ConnectionStatus::Connected {
            body = body.min_h(self.devices[Device::Personal as usize].menu_height(cx));
        }
        div()
            .when_some(self.popup.clone(), |root, (_, resize)| {
                root.on_children_prepainted(move |children, window, cx| {
                    let height = f32::from(children[0].size.height).ceil() as i32;
                    resize(height, window, cx);
                })
            })
            .id("main")
            .track_focus(&self.focus)
            .size_full()
            .overflow_y_scroll()
            .bg(cx.theme().background)
            .on_key_down(cx.listener(|view, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" {
                    if view.popup.is_some() {
                        let _ = view.events.try_send(Event::Dismiss(window.window_handle().window_id()));
                    } else {
                        view.layout = None;
                        cx.notify()
                    }
                }
            }))
            .child(body)
    }
}

#[cfg(test)]
mod tests;
