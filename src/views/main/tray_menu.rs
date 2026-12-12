use super::*;

impl MainView {
    pub(super) fn tray_menu(&self, cx: &Context<Self>) -> Div {
        let snapshot = self.snapshot.read(cx);
        let connected = snapshot.status == ConnectionStatus::Connected;
        let target = snapshot
            .toggle_target()
            .ok()
            .and_then(|id| snapshot.devices.iter().find(|d| d.id == id && d.state == "active"));
        let mut menu = column().gap_3();
        if connected {
            let toggle = Button::new("quick-switch")
                .debug_selector(|| "quick-switch".into())
                .icon(IconName::Replace)
                .label("빠른 전환")
                .disabled(target.is_none())
                .when_some(target, |button, device| button.tooltip(device.name.clone()))
                .on_click(cx.listener(|view, _, window, _| {
                    let _ = view.events.try_send(Event::Sonar(SonarAction::Toggle));
                    let _ = view.events.try_send(Event::Dismiss(window.window_handle().window_id()));
                }));
            menu = menu
                .child(
                    pair()
                        .child(
                            div()
                                .debug_selector(|| "switch-target".into())
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .child(
                                    target
                                        .map(|device| device.name.clone())
                                        .unwrap_or_else(|| "전환할 장치 없음".into()),
                                ),
                        )
                        .child(toggle),
                )
                .children(Device::ALL.map(|target| self.device(target, cx)));
        } else {
            menu = menu.child(hint(cx, snapshot.message.clone().into()));
        }
        menu.child(
            pair()
                .border_t_1()
                .border_color(cx.theme().border)
                .pt_3()
                .child(
                    Button::new("open")
                        .debug_selector(|| "open".into())
                        .ghost()
                        .icon(IconName::ExternalLink)
                        .label("Better Sonar 열기")
                        .on_click(cx.listener(|view, _, _, _| {
                            let _ = view.events.try_send(Event::Show);
                        })),
                )
                .child(
                    Button::new("quit")
                        .debug_selector(|| "quit".into())
                        .ghost()
                        .label("종료")
                        .text_color(cx.theme().danger)
                        .on_click(cx.listener(|view, _, _, _| {
                            let _ = view.events.try_send(Event::Quit);
                        })),
                ),
        )
    }
}
