use super::*;
use gpui_component::checkbox::Checkbox;

struct DragChannel(usize, Channel);
impl Render for DragChannel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .rounded_md()
            .bg(cx.theme().group_box)
            .p_2()
            .child(format!("{:?}", self.1))
    }
}

impl MainView {
    pub(super) fn edit(&self, cx: &Context<Self>) -> Button {
        Button::new("edit")
            .ghost()
            .icon(IconName::Settings2)
            .label("채널 편집")
            .on_click(cx.listener(|view, _, _, cx| {
                view.layout = Some(view.snapshot.read(cx).settings.layout);
                cx.notify()
            }))
    }
    pub(super) fn editor(&self, layout: Layout, cx: &Context<Self>) -> Div {
        let mut body = column()
            .child(row().child(self.back(cx)).child(title("미니 믹서 채널")))
            .child(hint(cx, "표시할 채널을 선택하고 순서를 바꾸세요.".into()));
        for (idx, channel) in layout.order.into_iter().enumerate() {
            let i = channel as usize;
            let item = row()
                .id(("edit-row", i))
                .h(px(50.))
                .border_b_1()
                .border_color(cx.theme().border)
                .child(
                    row()
                        .id(("drag", i))
                        .flex_1()
                        .cursor_move()
                        .child(icon("grip"))
                        .child(icon(format!("{channel:?}")))
                        .child(format!("{channel:?}"))
                        .on_drag(DragChannel(idx, channel), |drag, _, _, cx| {
                            cx.new(|_| DragChannel(drag.0, drag.1))
                        }),
                )
                .drag_over::<DragChannel>(|d, _, _, cx| d.bg(cx.theme().accent))
                .on_drop(cx.listener(move |view, drag: &DragChannel, _, cx| {
                    if let Some(draft) = &mut view.layout {
                        draft.move_to(drag.0, idx);
                        cx.notify()
                    }
                }))
                .children(
                    [(true, IconName::ChevronUp), (false, IconName::ChevronDown)].map(|(up, arrow)| {
                        Button::new((if up { "up" } else { "down" }, i))
                            .ghost()
                            .icon(arrow)
                            .disabled(if up { idx == 0 } else { idx == 5 })
                            .on_click(cx.listener(move |view, _, _, cx| {
                                if let Some(draft) = &mut view.layout {
                                    draft.move_to(idx, if up { idx - 1 } else { idx + 1 });
                                    cx.notify()
                                }
                            }))
                    }),
                )
                .child(
                    Checkbox::new(("visible", i))
                        .checked(layout.visible[i])
                        .on_click(cx.listener(move |view, value, _, cx| {
                            if let Some(draft) = &mut view.layout {
                                draft.visible[i] = *value;
                                cx.notify()
                            }
                        })),
                );
            body = body.child(item);
        }
        body.child(
            pair()
                .pt_3()
                .child(
                    Button::new("reset")
                        .ghost()
                        .label("기본값 복원")
                        .on_click(cx.listener(|view, _, _, cx| {
                            view.layout = Some(Layout::default());
                            cx.notify()
                        })),
                )
                .child(
                    Button::new("apply")
                        .primary()
                        .label("저장")
                        .on_click(cx.listener(move |view, _, _, cx| {
                            let _ = view.events.try_send(Event::SetLayout(layout));
                            view.layout = None;
                            cx.notify()
                        })),
                ),
        )
    }
}
