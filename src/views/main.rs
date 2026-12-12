mod editor;
mod mixer;

use super::{hint, title};
use crate::{
    app::Event,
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
    button::{Button, ButtonVariants},
    slider::{SliderEvent, SliderState},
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

pub(crate) struct MainView {
    snapshot: Entity<AppSnapshot>,
    settings: Option<Entity<SettingsForm>>,
    updates: Option<Entity<Updates>>,
    notice: Entity<Option<String>>,
    events: Sender<Event>,
    anchor: Option<(i32, i32)>,
    height: i32,
    focus: FocusHandle,
    page: Page,
    stream: bool,
    picker: Option<Device>,
    layout: Option<Layout>,
    sliders: [Entity<SliderState>; 6],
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
        notice: Entity<Option<String>>,
        events: Sender<Event>,
        anchor: Option<(i32, i32)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let settings = updates
            .as_ref()
            .map(|_| cx.new(|cx| SettingsForm::new(snapshot.clone(), events.clone(), window, cx)));
        if anchor.is_some() {
            let close = events.clone();
            window.on_window_should_close(cx, move |_, _| {
                let _ = close.try_send(Event::Dismiss);
                false
            });
        }
        let focus = cx.focus_handle();
        window.focus(&focus);
        let mut subscriptions = vec![
            cx.observe_in(&snapshot, window, |view, _, window, cx| view.sync(window, cx)),
            cx.observe(&notice, |_, _, cx| cx.notify()),
            cx.observe_window_appearance(window, |view, window, cx| {
                if view.snapshot.read(cx).settings.theme == ThemePreference::System {
                    apply_theme(ThemePreference::System, window, cx)
                }
            }),
            cx.observe_window_activation(window, |view, window, cx| {
                if !window.is_window_active() && view.anchor.is_some() {
                    let _ = view.events.try_send(Event::Dismiss);
                }
                if !window.is_window_active() && view.stream {
                    view.stream = false;
                    view.sync(window, cx)
                }
            }),
        ];
        if let Some(updates) = &updates {
            subscriptions.push(cx.observe(updates, |_, _, cx| cx.notify()))
        }
        window.on_next_frame(|window, _| window.refresh());
        let sliders = Channel::ALL.map(|channel| {
            let percent = snapshot.read(cx).mixer.personal[channel as usize].map_or(0, |l| l.percent);
            let slider = cx.new(|_| SliderState::new().default_value(f32::from(percent)));
            subscriptions.push(cx.subscribe(&slider, move |view, _, event, cx| {
                let SliderEvent::Change(value) = event;
                if !view.stream {
                    view.adjust(channel, Change::Volume(value.start().round() as u8));
                    cx.notify();
                }
            }));
            slider
        });
        Self {
            snapshot,
            settings,
            updates,
            notice,
            events,
            anchor,
            height: 0,
            focus,
            page: Page::Mixer,
            stream: false,
            picker: None,
            layout: None,
            sliders,
            _subscriptions: subscriptions,
        }
    }

    pub(crate) fn show_mixer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.page = Page::Mixer;
        self.picker = None;
        self.layout = None;
        self.stream = false;
        self.sync(window, cx);
    }

    pub(crate) fn popup_height(s: &AppSnapshot) -> i32 {
        if s.status == ConnectionStatus::Connected {
            180 + 52 * s.settings.layout.channels().count().max(1) as i32
        } else {
            217
        }
    }

    fn adjust(&self, channel: Channel, change: Change) {
        let _ = self.events.try_send(Event::Sonar(SonarAction::Adjust(channel, change)));
    }
    fn sync(&self, window: &mut Window, cx: &mut Context<Self>) {
        let mixer = self.snapshot.read(cx).mixer;
        let levels = if self.stream { mixer.stream } else { mixer.personal };
        for (slider, level) in self.sliders.iter().zip(levels) {
            if let Some(level) = level
                && slider.read(cx).value().start() != f32::from(level.percent)
            {
                slider.update(cx, |s, cx| s.set_value(f32::from(level.percent), window, cx));
            }
        }
        cx.notify()
    }
    fn header(&self, cx: &Context<Self>) -> Div {
        let bar = pair()
            .pb_3()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                row()
                    .child(icon("ghost"))
                    .child(div().font_semibold().child(if self.anchor.is_some() {
                        "Personal"
                    } else {
                        "Better Sonar"
                    })),
            );
        if self.anchor.is_some() {
            return bar.child(self.status(cx));
        }
        let mut tabs = row();
        for (label, page) in [("믹서", Page::Mixer), ("장치", Page::Devices), ("설정", Page::Settings)] {
            tabs = tabs.child(
                Button::new(label)
                    .ghost()
                    .label(label)
                    .when(self.page == page, |b| b.bg(cx.theme().accent))
                    .on_click(cx.listener(move |view, _, window, cx| {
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
                        view.sync(window, cx)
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
        if self.anchor.is_none() {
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
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let s = self.snapshot.read(cx);
        let mini = self.anchor.is_some();
        let notice = self.notice.read(cx).clone();
        if let Some(anchor) = self.anchor {
            let height = if self.layout.is_some() {
                440
            } else if self.picker.is_some() {
                360
            } else {
                Self::popup_height(s)
            } + if notice.is_some() { 72 } else { 0 };
            if height != self.height {
                self.height = height;
                windows::position_popup(window, cx, anchor, height);
            }
        }
        let mut body = column().gap_3().p_4().text_sm().text_color(cx.theme().foreground);
        if !mini || (self.layout.is_none() && self.picker.is_none()) {
            body = body.child(self.header(cx))
        }
        if let Some(message) = notice {
            body = body.child(
                pair()
                    .p_2()
                    .rounded_md()
                    .bg(cx.theme().group_box)
                    .child(div().flex_1().child(message))
                    .child(
                        Button::new("close-notice")
                            .ghost()
                            .icon(IconName::Close)
                            .on_click(cx.listener(|view, _, _, cx| {
                                view.notice.update(cx, |value, cx| {
                                    *value = None;
                                    cx.notify()
                                })
                            })),
                    ),
            )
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
            .id("main")
            .track_focus(&self.focus)
            .size_full()
            .overflow_y_scroll()
            .bg(cx.theme().background)
            .on_key_down(cx.listener(|view, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" {
                    if view.anchor.is_some() {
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
