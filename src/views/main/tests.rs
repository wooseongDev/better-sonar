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
            Some((PopupKind::Mixer, Rc::new(move |h, _, _| measured.set(h)))),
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

fn connected(cx: &mut TestAppContext) -> Entity<AppSnapshot> {
    use crate::features::{settings::AppSettings, sonar::AudioDevice};
    cx.new(|_| {
        let mut s = AppSnapshot::disconnected(
            ConnectionStatus::Connected,
            "",
            AppSettings {
                theme: ThemePreference::Light,
                ..Default::default()
            },
        );
        let device = |id: &str| AudioDevice {
            id: id.into(),
            name: format!("Audio {id}"),
            state: "active".into(),
            channels: 2,
        };
        s.devices = vec![
            device("a"),
            AudioDevice {
                state: "inactive".into(),
                ..device("offline")
            },
            device("b"),
        ];
        s.input_devices = vec![device("mic1"), device("mic2")];
        s.personal_device_id = Some("a".into());
        s.stream_device_id = Some("b".into());
        s.mic_device_id = Some("mic1".into());
        s
    })
}

#[gpui::test]
fn selects_active_devices_without_leaving_the_current_page(cx: &mut TestAppContext) {
    cx.update(gpui_component::init);
    let snapshot = connected(cx);
    let (events, rx) = async_channel::unbounded();
    let notice = cx.new(|_| None);
    let updates = cx.new(|_| Updates::new(windows::InstallerKind::Nsis).unwrap());
    let (view, cx) =
        cx.add_window_view(|w, cx| MainView::new(snapshot.clone(), Some(updates), notice, events, None, w, cx));
    cx.simulate_resize(size(px(520.), px(630.)));
    cx.run_until_parked();
    let personal = cx.debug_bounds("Personal 출력").unwrap();
    let mic = cx.debug_bounds("마이크 입력").unwrap();
    assert!(personal.right() < mic.left());
    cx.simulate_click(personal.center(), Default::default());
    cx.simulate_keystrokes("down");
    snapshot.update(cx, |_, cx| cx.notify());
    cx.run_until_parked();
    cx.simulate_keystrokes("enter");
    assert!(matches!(rx.try_recv(), Ok(Event::Sonar(SonarAction::Personal(id))) if id == "b"));
    snapshot.update(cx, |s, cx| {
        s.personal_device_id = Some("b".into());
        s.devices.swap(0, 2);
        s.devices[0].name = "Headphones (NVIDIA High Definition Audio) ".repeat(4);
        cx.notify();
    });
    cx.run_until_parked();
    assert_eq!(cx.debug_bounds("Personal 출력").unwrap(), personal);
    cx.simulate_click(personal.center(), Default::default());
    snapshot.update(cx, |s, cx| {
        s.devices[2].state = "inactive".into();
        cx.notify();
    });
    cx.run_until_parked();
    cx.simulate_keystrokes("down enter");
    assert!(rx.is_empty());
    cx.simulate_click(mic.center(), Default::default());
    cx.simulate_keystrokes("down enter");
    assert!(matches!(rx.try_recv(), Ok(Event::Sonar(SonarAction::Mic(id))) if id == "mic2"));
    let mixes = cx.debug_bounds("mixes").unwrap();
    cx.simulate_click(point(mixes.right() - px(36.), mixes.center().y), Default::default());
    assert!(cx.update(|_, cx| view.read(cx).stream));
    cx.simulate_keystrokes("left");
    assert!(!cx.update(|_, cx| view.read(cx).stream));
    let pages = cx.debug_bounds("pages").unwrap();
    cx.simulate_click(pages.center(), Default::default());
    assert!(cx.update(|_, cx| view.read(cx).page == Page::Devices));
    cx.simulate_keystrokes("right");
    assert!(cx.update(|_, cx| view.read(cx).page == Page::Settings));
    cx.simulate_keystrokes("left");
    snapshot.update(cx, |s, cx| {
        s.devices[2].state = "active".into();
        cx.notify();
    });
    cx.run_until_parked();
    let stream = cx.debug_bounds("Stream 출력").unwrap();
    cx.simulate_click(stream.center(), Default::default());
    cx.simulate_keystrokes("down enter");
    assert!(matches!(rx.try_recv(), Ok(Event::Sonar(SonarAction::Stream(id))) if id == "a"));
    assert!(rx.is_empty());
}

#[gpui::test]
fn mini_device_menu_closes_before_the_popup(cx: &mut TestAppContext) {
    cx.update(gpui_component::init);
    let snapshot = connected(cx);
    snapshot.update(cx, |s, _| {
        s.settings.layout.visible = [true, false, false, false, false, false];
        for i in 0..12 {
            let mut device = s.devices[0].clone();
            device.id = format!("extra-{i}");
            s.devices.push(device);
        }
    });
    let (events, rx) = async_channel::unbounded();
    let notice = cx.new(|_| None);
    let (_, cx) = cx.add_window_view(|w, cx| {
        MainView::new(
            snapshot.clone(),
            None,
            notice,
            events,
            Some((PopupKind::Mixer, Rc::new(|_, _, _| {}))),
            w,
            cx,
        )
    });
    cx.simulate_resize(size(px(364.), px(240.)));
    cx.run_until_parked();
    let initial = cx.debug_bounds("main-body").unwrap().size.height;
    let device = cx.debug_bounds("Personal 출력").unwrap();
    assert!(device.size.height >= px(32.));
    cx.simulate_click(device.center(), Default::default());
    assert!(cx.debug_bounds("main-body").unwrap().size.height > initial);
    cx.simulate_keystrokes("escape");
    assert!(rx.is_empty());
    assert_eq!(cx.debug_bounds("main-body").unwrap().size.height, initial);
    cx.simulate_keystrokes("enter");
    let expanded = cx.debug_bounds("main-body").unwrap().size.height;
    assert!(expanded > initial);
    cx.simulate_resize(size(px(364.), expanded));
    cx.run_until_parked();
    let item = cx.debug_bounds("device-b").unwrap();
    assert!(item.top() >= px(0.) && item.bottom() <= expanded);
    cx.simulate_click(item.center(), Default::default());
    assert!(matches!(rx.try_recv(), Ok(Event::Sonar(SonarAction::Personal(id))) if id == "b"));
    assert_eq!(cx.debug_bounds("main-body").unwrap().size.height, initial);
    cx.simulate_keystrokes("escape");
    assert!(matches!(rx.try_recv(), Ok(Event::Dismiss(_))));
}

#[gpui::test]
fn tray_menu_keeps_device_selection_during_refresh_and_dispatches_actions(cx: &mut TestAppContext) {
    cx.update(gpui_component::init);
    let snapshot = connected(cx);
    let (events, rx) = async_channel::unbounded();
    let notice = cx.new(|_| None);
    let (_, cx) = cx.add_window_view(|w, cx| {
        MainView::new(
            snapshot.clone(),
            None,
            notice,
            events,
            Some((PopupKind::Menu, Rc::new(|_, _, _| {}))),
            w,
            cx,
        )
    });
    cx.simulate_resize(size(px(364.), px(460.)));
    cx.run_until_parked();
    let toggle = cx.debug_bounds("quick-switch").unwrap();
    cx.simulate_click(toggle.center(), Default::default());
    assert!(rx.is_empty());
    snapshot.update(cx, |s, cx| {
        s.settings.headset_device_id = Some("a".into());
        s.settings.speaker_device_id = Some("b".into());
        s.devices[2].name = "NVIDIA High Definition Audio ".repeat(4);
        cx.notify();
    });
    cx.run_until_parked();
    let toggle = cx.debug_bounds("quick-switch").unwrap();
    let target = cx.debug_bounds("switch-target").unwrap();
    assert!(target.size.width > px(0.) && target.right() < toggle.left());
    assert!(toggle.right() <= px(364.));
    cx.simulate_click(toggle.center(), Default::default());
    assert!(matches!(rx.try_recv(), Ok(Event::Sonar(SonarAction::Toggle))));
    assert!(matches!(rx.try_recv(), Ok(Event::Dismiss(_))));
    let output = cx.debug_bounds("Personal 출력").unwrap();
    let stream = cx.debug_bounds("Stream 출력").unwrap();
    let mic = cx.debug_bounds("마이크 입력").unwrap();
    assert!(output.bottom() < stream.top() && stream.bottom() < mic.top());
    cx.simulate_click(stream.center(), Default::default());
    cx.simulate_keystrokes("up");
    snapshot.update(cx, |s, cx| {
        s.last_updated_at += 1;
        cx.notify();
    });
    cx.run_until_parked();
    cx.simulate_keystrokes("enter");
    assert!(matches!(rx.try_recv(), Ok(Event::Sonar(SonarAction::Stream(id))) if id == "a"));
    assert!(matches!(rx.try_recv(), Ok(Event::Dismiss(_))));
    snapshot.update(cx, |s, cx| {
        s.status = ConnectionStatus::CommunicationError;
        s.message = "연결 실패".into();
        cx.notify();
    });
    cx.run_until_parked();
    let open = cx.debug_bounds("open").unwrap();
    let quit = cx.debug_bounds("quit").unwrap();
    cx.simulate_click(open.center(), Default::default());
    assert!(matches!(rx.try_recv(), Ok(Event::Show)));
    cx.simulate_click(quit.center(), Default::default());
    assert!(matches!(rx.try_recv(), Ok(Event::Quit)));
    assert!(rx.is_empty());
}
