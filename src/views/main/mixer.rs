use super::*;
use gpui_component::slider::Slider;

impl MainView {
    fn channel(&self, channel: Channel, cx: &Context<Self>) -> Div {
        let t = cx.theme();
        let i = channel as usize;
        let mixer = self.snapshot.read(cx).mixer;
        let level = if self.stream {
            mixer.stream[i]
        } else {
            mixer.personal[i]
        };
        let mini = self.anchor.is_some();
        let mut line = row()
            .h(px(if mini { 52. } else { 56. }))
            .border_b_1()
            .border_color(t.border)
            .child(
                row()
                    .w(px(if mini { 112. } else { 138. }))
                    .child(icon(format!("{channel:?}")).text_color(if channel == Channel::Master {
                        t.slider_bar
                    } else {
                        t.muted_foreground
                    }))
                    .child(
                        column()
                            .child(format!("{channel:?}"))
                            .when(channel == Channel::Mic, |d| {
                                d.child(div().text_xs().text_color(t.muted_foreground).child(if self.stream {
                                    "방송 마이크"
                                } else {
                                    "내 목소리 듣기"
                                }))
                            }),
                    ),
            );
        let Some(level) = level else {
            return line.child(hint(cx, "확인 불가".into()));
        };
        let color = if level.muted { t.muted_foreground } else { t.slider_bar };
        let mute = level.muted;
        let slider = Slider::new(&self.sliders[i])
            .disabled(self.stream)
            .bg(color)
            .text_color(color);
        line = line
            .child(
                div()
                    .id(("track", i))
                    .flex_1()
                    .min_w_0()
                    .focusable()
                    .tab_index(i as isize)
                    .on_key_down(cx.listener(move |view, event: &KeyDownEvent, _, _| {
                        if view.stream {
                            return;
                        }
                        let next = match event.keystroke.key.as_str() {
                            "left" | "down" => level.percent.saturating_sub(1),
                            "right" | "up" => (level.percent + 1).min(100),
                            _ => return,
                        };
                        view.adjust(channel, Change::Volume(next));
                    }))
                    .child(slider),
            )
            .child(
                div()
                    .text_right()
                    .text_sm()
                    .w(px(40.))
                    .child(format!("{}%", level.percent)),
            )
            .child(
                Button::new(("mute", i))
                    .ghost()
                    .icon(icon(if mute { "mute" } else { "vol" }).text_color(if mute {
                        t.danger
                    } else {
                        t.foreground
                    }))
                    .when(mute, |b| b.bg(t.danger.alpha(0.12)))
                    .disabled(self.stream)
                    .tooltip(if mute { "음소거 해제" } else { "음소거" })
                    .on_click(cx.listener(move |view, _, _, _| view.adjust(channel, Change::Mute(!mute)))),
            );
        line
    }
    pub(super) fn mixer(&self, cx: &Context<Self>) -> Div {
        let s = self.snapshot.read(cx);
        let mini = self.anchor.is_some();
        let mut body = column().gap_2();
        if s.status != ConnectionStatus::Connected {
            body = body.child(hint(cx, s.message.clone().into())).child(hint(
                cx,
                match s.status {
                    ConnectionStatus::GgNotRunning => "SteelSeries GG를 실행하세요.",
                    ConnectionStatus::WrongMode => "GG에서 Sonar for Streamers를 켜세요.",
                    ConnectionStatus::SonarDisabled => "GG 설정에서 Sonar를 켜세요.",
                    _ => "자동으로 다시 연결합니다.",
                }
                .into(),
            ));
        } else {
            if mini {
                body = body.child(self.device(Device::Personal, cx))
            } else {
                let tabs = row().children([(false, "Personal"), (true, "Stream")].map(|(st, label)| {
                    Button::new(label)
                        .ghost()
                        .label(label)
                        .when(self.stream == st, |b| b.bg(cx.theme().accent))
                        .on_click(cx.listener(move |view, _, window, cx| {
                            view.stream = st;
                            view.sync(window, cx)
                        }))
                }));
                body = body.child(
                    pair()
                        .child(title(if self.stream {
                            "방송에 나가는 소리"
                        } else {
                            "내가 듣는 소리"
                        }))
                        .child(tabs),
                );
                body = if self.stream {
                    body.child(hint(
                        cx,
                        "조회 전용  /  미디어 키는 Personal Master에 적용됩니다.".into(),
                    ))
                } else {
                    body.child(
                        row()
                            .child(self.device(Device::Personal, cx))
                            .child(self.device(Device::Mic, cx)),
                    )
                };
            }
            let channels = if mini {
                s.settings.layout.channels().collect::<Vec<_>>()
            } else {
                Channel::ALL.to_vec()
            };
            if channels.is_empty() {
                body = body.child(hint(cx, "표시할 채널을 선택하세요.".into()))
            }
            body = body.child(column().children(channels.into_iter().map(|ch| self.channel(ch, cx))));
        }
        if mini {
            body = body.child(
                pair().pt_1().child(self.edit(cx)).child(
                    Button::new("full")
                        .icon(IconName::ExternalLink)
                        .label("전체 믹서")
                        .on_click(cx.listener(|view, _, _, _| {
                            let _ = view.events.try_send(Event::Show);
                        })),
                ),
            )
        }
        body
    }
}
