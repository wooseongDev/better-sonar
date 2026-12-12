use super::*;
use crate::features::sonar::AudioDevice;
use gpui::{Focusable, SharedString};
use gpui_component::select::{Select, SelectEvent, SelectItem, SelectState};
use gpui_component::tooltip::Tooltip;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Device {
    Personal,
    Stream,
    Mic,
}
impl Device {
    pub const ALL: [Self; 3] = [Self::Personal, Self::Stream, Self::Mic];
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

impl SelectItem for AudioDevice {
    type Value = String;

    fn title(&self) -> SharedString {
        self.name.clone().into()
    }

    fn value(&self) -> &String {
        &self.id
    }

    fn render(&self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let name = self.title();
        div()
            .id("device-name")
            .debug_selector(|| format!("device-{}", self.id))
            .w_full()
            .truncate()
            .child(name.clone())
            .tooltip(move |window, cx| Tooltip::new(name.clone()).max_w(px(300.)).build(window, cx))
    }
}

pub(super) struct DeviceSelect {
    target: Device,
    items: Vec<AudioDevice>,
    pub state: Entity<SelectState<Vec<AudioDevice>>>,
    trigger: FocusHandle,
}

impl DeviceSelect {
    pub fn new(
        target: Device,
        snapshot: &Entity<AppSnapshot>,
        window: &mut Window,
        cx: &mut Context<MainView>,
    ) -> Self {
        let state = cx.new(|cx| SelectState::new(Vec::new(), None, window, cx));
        let trigger = state.focus_handle(cx);
        let mut this = Self {
            target,
            items: Vec::new(),
            state,
            trigger,
        };
        this.sync(snapshot, window, cx);
        this
    }

    pub fn sync(&mut self, snapshot: &Entity<AppSnapshot>, window: &mut Window, cx: &mut Context<MainView>) {
        let s = snapshot.read(cx);
        let devices = if self.target == Device::Mic {
            &s.input_devices
        } else {
            &s.devices
        };
        let active = devices.iter().filter(|device| device.state == "active");
        let changed = !active.clone().eq(&self.items);
        if changed {
            self.items = active.cloned().collect();
        }
        let (current, _) = self.target.current(s);
        let selected = self.items.iter().find(|item| Some(item.id.as_str()) == current);
        if !changed && self.state.read(cx).selected_value() == selected.map(|item| &item.id) {
            return;
        }
        self.state.update(cx, |state, cx| {
            if changed {
                state.set_items(self.items.clone(), window, cx);
            }
            if let Some(device) = selected {
                state.set_selected_value(&device.id, window, cx);
            } else {
                state.set_selected_index(None, window, cx);
            }
            cx.notify();
        });
    }

    pub fn menu_height(&self, cx: &App) -> gpui::Rems {
        // Select moves focus to its list while open and caps the list at 20 rem.
        if self.state.focus_handle(cx) == self.trigger {
            return gpui::rems(0.);
        }
        gpui::rems((self.items.len() as f32 * 2.).min(20.) + 2.)
    }
}

pub(super) fn confirm(
    view: &mut MainView,
    target: Device,
    event: &SelectEvent<Vec<AudioDevice>>,
    window: &Window,
    cx: &mut Context<MainView>,
) {
    let SelectEvent::Confirm(Some(id)) = event else { return };
    let snapshot = view.snapshot.read(cx);
    if target.current(snapshot).0 != Some(id) && view.devices[target as usize].items.iter().any(|item| &item.id == id) {
        let action = match target {
            Device::Personal => SonarAction::Personal(id.clone()),
            Device::Stream => SonarAction::Stream(id.clone()),
            Device::Mic => SonarAction::Mic(id.clone()),
        };
        let _ = view.events.try_send(Event::Sonar(action));
    }
    if view.is_tray_menu() {
        let _ = view.events.try_send(Event::Dismiss(window.window_handle().window_id()));
    }
    cx.notify();
}

impl MainView {
    pub(super) fn device(&self, target: Device, cx: &Context<Self>) -> Div {
        let device = &self.devices[target as usize];
        let empty = device.items.is_empty();
        let placeholder = if empty {
            "사용 가능한 장치가 없습니다"
        } else {
            target.current(self.snapshot.read(cx)).1.unwrap_or("장치 선택")
        };
        column()
            .flex_1()
            .gap_1()
            .when(self.popup.is_none() || self.is_tray_menu(), |d| {
                d.child(hint(cx, target.label().into()))
            })
            .child(
                div()
                    .relative()
                    .debug_selector(|| target.label().into())
                    .w_full()
                    .h(px(36.))
                    .child(
                        Select::new(&device.state)
                            .placeholder(placeholder.to_owned())
                            .disabled(empty)
                            .h_full()
                            .pl(px(38.)),
                    )
                    .child(
                        div()
                            .absolute()
                            .top(px(9.))
                            .left(px(11.))
                            .text_color(cx.theme().muted_foreground)
                            .child(icon(match target {
                                Device::Personal => "head",
                                Device::Stream => "speaker",
                                Device::Mic => "Mic",
                            })),
                    ),
            )
    }
}
