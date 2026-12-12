use std::{cell::Cell, rc::Rc};

use gpui::{Bounds, Empty, MouseButton, Pixels, relative};

use super::*;

const RADIUS: f32 = 8.;

#[derive(IntoElement)]
pub(super) struct VolumeSlider {
    pub channel: Channel,
    pub percent: u8,
    pub muted: bool,
    pub read_only: bool,
    pub events: Sender<Event>,
}

struct DragVolume(Channel);

fn percent_at(track: Bounds<Pixels>, x: Pixels) -> u8 {
    let ratio = (x - track.left()) / track.size.width;
    (ratio.clamp(0., 1.) * 100.).round() as u8
}

impl RenderOnce for VolumeSlider {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self {
            channel,
            percent,
            muted,
            read_only,
            events,
        } = self;
        let color = if muted {
            cx.theme().muted_foreground
        } else {
            cx.theme().slider_bar
        };
        let ratio = relative(f32::from(percent) / 100.);
        let track = div()
            .debug_selector(|| "volume-track".into())
            .relative()
            .w_full()
            .h(px(6.))
            .rounded_full()
            .bg(color.opacity(0.2))
            .child(div().h_full().w(ratio).rounded_full().bg(color))
            .when(!read_only, |track| {
                track.child(
                    div()
                        .debug_selector(|| "volume-thumb".into())
                        .absolute()
                        .left(ratio)
                        .ml(px(-RADIUS))
                        .top(px(3. - RADIUS))
                        .size(px(2. * RADIUS))
                        .rounded_full()
                        .bg(color)
                        .group_hover("volume", |style| style.shadow_md()),
                )
            });
        let bounds = Rc::new(Cell::new(Bounds::default()));
        let measured = bounds.clone();
        let set = move |next| {
            if next != percent {
                let _ = events.try_send(Event::Sonar(SonarAction::Adjust(channel, Change::Volume(next))));
            }
        };
        let key_set = set.clone();
        let slide = move |x| {
            let track: Bounds<Pixels> = bounds.get();
            if track.size.width > px(0.) {
                set(percent_at(track, x));
            }
        };
        let click = slide.clone();
        div()
            .group("volume")
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .px(px(RADIUS))
            .h(px(28.))
            .child(track)
            .on_children_prepainted(move |children, _, _| measured.set(children[0]))
            .id(("volume", channel as usize))
            .when(!read_only, |slider| {
                slider
                    .cursor_pointer()
                    .focusable()
                    .tab_index(channel as isize)
                    .rounded_md()
                    .focus(|style| style.bg(color.opacity(0.1)))
                    .on_mouse_down(MouseButton::Left, move |event, _, _| click(event.position.x))
                    .on_drag(DragVolume(channel), |_, _, _, cx| cx.new(|_| Empty))
                    .on_drag_move(move |event: &gpui::DragMoveEvent<DragVolume>, _, cx| {
                        if event.drag(cx).0 == channel {
                            slide(event.event.position.x);
                        }
                    })
                    .on_key_down(move |event, _, cx| {
                        let next = match event.keystroke.key.as_str() {
                            "left" | "down" => percent.saturating_sub(1),
                            "right" | "up" => (percent + 1).min(100),
                            _ => return,
                        };
                        key_set(next);
                        cx.stop_propagation();
                    })
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{TestAppContext, point, size};

    struct TestMixer {
        events: Sender<Event>,
        percent: u8,
        read_only: bool,
    }

    impl Render for TestMixer {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().flex().w_full().child(VolumeSlider {
                channel: Channel::Master,
                percent: self.percent,
                muted: false,
                read_only: self.read_only,
                events: self.events.clone(),
            })
        }
    }

    #[gpui::test]
    fn slider_uses_current_track_after_resize(cx: &mut TestAppContext) {
        cx.update(gpui_component::theme::init);
        let (events, rx) = async_channel::unbounded();
        let (view, cx) = cx.add_window_view(|_, _| TestMixer {
            events,
            percent: 100,
            read_only: false,
        });
        for width in [140., 124.] {
            cx.simulate_resize(size(px(width), px(52.)));
            cx.run_until_parked();
            let track = cx.debug_bounds("volume-track").unwrap();
            let thumb = cx.debug_bounds("volume-thumb").unwrap();
            assert_eq!(track.right(), px(width - 8.));
            assert_eq!(thumb.center().x, track.right());
            assert_eq!(thumb.right(), px(width));
        }
        let center = point(px(62.), px(14.));
        cx.simulate_click(center, Default::default());
        assert!(matches!(
            rx.try_recv(),
            Ok(Event::Sonar(SonarAction::Adjust(Channel::Master, Change::Volume(50))))
        ));
        view.update(cx, |view, cx| {
            view.percent = 50;
            cx.notify();
        });
        cx.run_until_parked();
        assert_eq!(cx.debug_bounds("volume-thumb").unwrap().center(), center);
        cx.simulate_keystrokes("left");
        assert!(matches!(
            rx.try_recv(),
            Ok(Event::Sonar(SonarAction::Adjust(Channel::Master, Change::Volume(49))))
        ));
        cx.simulate_mouse_down(center, MouseButton::Left, Default::default());
        for x in [40., 4.] {
            cx.simulate_mouse_move(point(px(x), px(14.)), MouseButton::Left, Default::default());
        }
        cx.simulate_mouse_up(point(px(4.), px(14.)), MouseButton::Left, Default::default());
        assert!(matches!(
            std::iter::from_fn(|| rx.try_recv().ok()).last(),
            Some(Event::Sonar(SonarAction::Adjust(Channel::Master, Change::Volume(0))))
        ));

        view.update(cx, |view, cx| {
            view.read_only = true;
            cx.notify();
        });
        cx.run_until_parked();
        cx.simulate_click(point(px(8.), px(14.)), Default::default());
        cx.simulate_keystrokes("right");
        assert!(rx.is_empty());
    }
}
