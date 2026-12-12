mod editor;
mod mixer;
mod volume_slider;

use std::rc::Rc;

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
};

#[derive(Clone, Copy, PartialEq)]
enum Page {
    Mixer,
    Devices,
    Settings,
}
#[derive(Clone, Copy, PartialEq)]
enum Device {
    Personal,
    Stream,
    Mic,
}
impl Device {
    fn label(self) -> &'static str {
        match self {
            Self::Personal => "Personal 출력",
            Self::Stream => "Stream 출력",
            Self::Mic => "마이크 입력",
        }
    }
    fn current(self, s: &AppSnapshot) -> (Option<&str>, Option<&str>) {
        match self {
            Self::Personal => (s.personal_device_id.as_deref(), s.personal_device_name.as_deref()),
            Self::Stream => (s.stream_device_id.as_deref(), s.stream_device_name.as_deref()),
            Self::Mic => (s.mic_device_id.as_deref(), s.mic_device_name.as_deref()),
        }
    }
}

type PopupResize = Rc<dyn Fn(i32, &Window, &App)>;

pub(crate) struct MainView {
    snapshot: Entity<AppSnapshot>,
    settings: Option<Entity<SettingsForm>>,
    updates: Option<Entity<Updates>>,
    notice: Entity<Option<Notice>>,
    events: Sender<Event>,
    popup: Option<PopupResize>,
    focus: FocusHandle,
    page: Page,
    stream: bool,
    picker: Option<Device>,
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
        popup: Option<PopupResize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let settings = updates
            .as_ref()
            .map(|_| cx.new(|cx| SettingsForm::new(snapshot.clone(), events.clone(), window, cx)));
        if popup.is_some() {
            let close = events.clone();
            window.on_window_should_close(cx, move |_, _| {
                let _ = close.try_send(Event::Dismiss);
                false
            });
        }
        let focus = cx.focus_handle();
        window.focus(&focus);
        let mut subscriptions = vec![
            cx.observe(&snapshot, |_, _, cx| cx.notify()),
            cx.observe(&notice, |_, _, cx| cx.notify()),
            cx.observe_window_appearance(window, |view, window, cx| {
                if view.snapshot.read(cx).settings.theme == ThemePreference::System {
                    apply_theme(ThemePreference::System, window, cx)
                }
            }),
            cx.observe_window_activation(window, |view, window, cx| {
                if !window.is_window_active() && view.popup.is_some() {
                    let _ = view.events.try_send(Event::Dismiss);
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
            picker: None,
            layout: None,
            _subscriptions: subscriptions,
        }
    }

    pub(crate) fn show_mixer(&mut self, cx: &mut Context<Self>) {
        self.page = Page::Mixer;
        self.picker = None;
        self.layout = None;
        self.stream = false;
        cx.notify();
    }

    fn adjust(&self, channel: Channel, change: Change) {
        let _ = self.events.try_send(Event::Sonar(SonarAction::Adjust(channel, change)));
    }
    fn header(&self, cx: &Context<Self>) -> Div {
        let bar = pair()
            .pb_3()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                row()
                    .child(icon("ghost"))
                    .child(div().font_semibold().child(if self.popup.is_some() {
                        "Personal"
                    } else {
                        "Better Sonar"
                    })),
            );
        if self.popup.is_some() {
            return bar.child(self.status(cx));
        }
        let mut tabs = row();
        for (label, page) in [("믹서", Page::Mixer), ("장치", Page::Devices), ("설정", Page::Settings)] {
            tabs = tabs.child(
                Button::new(label)
                    .ghost()
                    .label(label)
                    .when(self.page == page, |b| b.bg(cx.theme().accent))
                    .on_click(cx.listener(move |view, _, _, cx| {
                        view.page = page;
                        view.picker = None;
                        view.layout = None;
                        view.stream = false;
                        if let Some(form) = &view.settings {
                            form.update(cx, |form, cx| {
                                form.devices_page = page == Page::Devices;
                                cx.notify()
                            })
                        }
                        cx.notify()
                    })),
            );
        }
        bar.child(tabs)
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
    fn device(&self, target: Device, cx: &Context<Self>) -> Div {
        let s = self.snapshot.read(cx);
        let (_, name) = target.current(s);
        let mut container = column().flex_1().gap_1();
        if self.popup.is_none() {
            container = container.child(hint(cx, target.label().into()))
        }
        container.child(
            pair()
                .id(target.label())
                .h(px(40.))
                .px_3()
                .rounded_md()
                .bg(cx.theme().group_box)
                .hover(|d| d.bg(cx.theme().accent))
                .cursor_pointer()
                .child(icon(match target {
                    Device::Mic => "Mic",
                    Device::Stream => "speaker",
                    _ => "head",
                }))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .child(name.unwrap_or("장치 선택").to_owned()),
                )
                .child(IconName::ChevronDown)
                .on_click(cx.listener(move |view, _, _, cx| {
                    view.picker = Some(target);
                    cx.notify()
                })),
        )
    }
    fn devices(&self, target: Device, cx: &Context<Self>) -> Div {
        let s = self.snapshot.read(cx);
        let devices = if target == Device::Mic {
            &s.input_devices
        } else {
            &s.devices
        };
        let mut list = column()
            .gap_1()
            .child(row().child(self.back(cx)).child(title(target.label())));
        let mut empty = true;
        for (idx, device) in devices.iter().enumerate().filter(|(_, d)| d.state == "active") {
            empty = false;
            let id = device.id.clone();
            let active = target.current(s).0 == Some(&id);
            list = list.child(
                row()
                    .id(("pick", idx))
                    .min_h(px(44.))
                    .px_2()
                    .rounded_md()
                    .cursor_pointer()
                    .when(active, |d| d.bg(cx.theme().group_box).text_color(cx.theme().slider_bar))
                    .hover(|d| d.bg(cx.theme().accent))
                    .child(div().flex_1().child(device.name.clone()))
                    .when(active, |d| d.child(IconName::Check))
                    .on_click(cx.listener(move |view, _, _, cx| {
                        let action = match target {
                            Device::Personal => SonarAction::Personal(id.clone()),
                            Device::Stream => SonarAction::Stream(id.clone()),
                            Device::Mic => SonarAction::Mic(id.clone()),
                        };
                        let _ = view.events.try_send(Event::Sonar(action));
                        view.picker = None;
                        cx.notify()
                    })),
            );
        }
        if empty {
            list = list.child(hint(cx, "사용 가능한 장치가 없습니다".into()))
        }
        list
    }
    fn back(&self, cx: &Context<Self>) -> Button {
        Button::new("back")
            .ghost()
            .icon(IconName::ArrowLeft)
            .on_click(cx.listener(|view, _, _, cx| {
                view.picker = None;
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
        if !mini || (self.layout.is_none() && self.picker.is_none()) {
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
        if let Some(layout) = self.layout {
            body = body.child(self.editor(layout, cx))
        } else if let Some(picker) = self.picker {
            body = body.child(self.devices(picker, cx))
        } else if let (Some(settings), Some(updates)) = (&self.settings, &self.updates) {
            body = match self.page {
                Page::Mixer => body.child(self.mixer(cx)),
                Page::Devices => body
                    .child(title("오디오 장치"))
                    .when(s.status == ConnectionStatus::Connected, |d| {
                        d.children(
                            [Device::Personal, Device::Stream, Device::Mic].map(|target| self.device(target, cx)),
                        )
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
        div()
            .when_some(self.popup.clone(), |root, resize| {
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
            .on_key_down(cx.listener(|view, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" {
                    if view.popup.is_some() {
                        let _ = view.events.try_send(Event::Dismiss);
                    } else {
                        view.picker = None;
                        view.layout = None;
                        cx.notify()
                    }
                }
            }))
            .child(body)
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;
    use gpui::{TestAppContext, point, size};

    #[gpui::test]
    fn popup_fits_wrapped_notice_and_shrinks_after_dismissal(cx: &mut TestAppContext) {
        cx.update(gpui_component::theme::init);
        let (events, _) = async_channel::unbounded();
        let height = Rc::new(Cell::new(0));
        let measured = height.clone();
        let notice = cx.new(|_| None);
        let snapshot = cx.new(|_| {
            AppSnapshot::disconnected(
                ConnectionStatus::CommunicationError,
                "연결 실패",
                crate::features::settings::AppSettings {
                    theme: ThemePreference::Light,
                    ..Default::default()
                },
            )
        });
        let (_, cx) = cx.add_window_view(|window, cx| {
            MainView::new(
                snapshot,
                None,
                notice.clone(),
                events,
                Some(Rc::new(move |h, _, _| measured.set(h))),
                window,
                cx,
            )
        });
        cx.simulate_resize(size(px(380.), px(260.)));
        cx.run_until_parked();
        let initial = cx.debug_bounds("main-body").unwrap().size.height;
        let mut previous = initial;
        for message in [
            "장치 연결 실패".to_owned(),
            "오디오 장치에 연결할 수 없습니다. 케이블과 전원 상태를 확인해 주세요. ".repeat(3),
        ] {
            notice.update(cx, |value, cx| {
                *value = Some(Notice::Error(message));
                cx.notify();
            });
            cx.run_until_parked();
            let body = cx.debug_bounds("main-body").unwrap();
            assert!(body.size.height > previous);
            assert_eq!(height.get(), f32::from(body.size.height).ceil() as i32);
            previous = body.size.height;
        }
        let alert = cx.debug_bounds("notice").unwrap();
        assert!(alert.size.height > px(72.));
        cx.simulate_click(
            point(alert.right() - px(22.), alert.top() + px(19.)),
            Default::default(),
        );
        cx.run_until_parked();
        assert!(cx.update(|_, cx| notice.read(cx).is_none()));
        assert_eq!(height.get(), f32::from(initial).ceil() as i32);
    }
}
