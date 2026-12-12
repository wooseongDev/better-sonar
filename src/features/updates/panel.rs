use async_channel::Sender;
use gpui::{App, Div, div, prelude::*};
use gpui_component::{
    ActiveTheme, Disableable, Sizable, StyledExt,
    button::{Button, ButtonVariants},
    progress::Progress,
    spinner::Spinner,
};

use crate::{
    app::Event,
    views::{hint, panel, title},
};

use super::{UpdateEvent, Updates};

pub(crate) fn update_panel(model: &Updates, events: &Sender<Event>, cx: &App) -> Div {
    let check = events.clone();
    let mut updates = panel(cx)
        .child(title("업데이트"))
        .child(hint(cx, format!("현재 버전 {}", env!("CARGO_PKG_VERSION")).into()))
        .child(
            Button::new("check-update")
                .label(if model.checking_update {
                    "확인 중…"
                } else {
                    "업데이트 확인"
                })
                .loading(model.checking_update)
                .disabled(model.checking_update || model.installing)
                .on_click(move |_, _, _| {
                    let _ = check.try_send(Event::Update(UpdateEvent::Check { manual: true }));
                }),
        );
    if let Some(update) = &model.update {
        updates = updates.child(div().font_semibold().child(format!("새 버전 {}", update.version)));
        if let Some(notes) = &update.notes {
            updates = updates.child(hint(cx, notes.clone().into()));
        }
    }
    if model.installing {
        updates = updates.child(download_progress(model.downloaded, model.total, cx));
    } else if let Some(update) = &model.update {
        let version = update.version.clone();
        let install = events.clone();
        updates = updates.child(
            Button::new("install")
                .primary()
                .label("다운로드 및 설치")
                .disabled(model.checking_update)
                .on_click(move |_, _, _| {
                    let _ = install.try_send(Event::Update(UpdateEvent::Install(version.clone())));
                }),
        );
    }
    updates
}

fn download_progress(downloaded: u64, total: Option<u64>, cx: &App) -> Div {
    let Some(total) = total.filter(|&size| size > 0) else {
        let label = if downloaded == 0 {
            "다운로드 준비 중…".to_owned()
        } else {
            format!("다운로드 중 {} KiB", downloaded / 1024)
        };
        return div()
            .debug_selector(|| "download-pending".into())
            .flex()
            .items_center()
            .gap_2()
            .child(Spinner::new().small().color(cx.theme().primary))
            .child(hint(cx, label.into()));
    };
    let percent = u128::from(downloaded.min(total)) * 100 / u128::from(total);
    div()
        .debug_selector(|| format!("download-{percent}"))
        .flex()
        .flex_col()
        .gap_2()
        .child(
            div()
                .flex()
                .justify_between()
                .text_sm()
                .child(if downloaded >= total {
                    "다운로드 완료"
                } else {
                    "다운로드 중"
                })
                .child(format!("{percent}%")),
        )
        .child(Progress::new().bg(cx.theme().primary).value(percent as f32))
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{Context, Render, TestAppContext, Window, px, size};

    impl Render for Updates {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let (events, _) = async_channel::unbounded();
            update_panel(self, &events, cx)
        }
    }

    #[gpui::test]
    fn download_progress_handles_unknown_size_and_completion(cx: &mut TestAppContext) {
        cx.update(gpui_component::theme::init);
        let (model, cx) = cx.add_window_view(|_, _| Updates::new(crate::windows::InstallerKind::Nsis).unwrap());
        cx.simulate_resize(size(px(480.), px(360.)));
        for (downloaded, total, selector) in [
            (0, None, "download-pending"),
            (1024, Some(0), "download-pending"),
            (29, Some(100), "download-29"),
            (100, Some(100), "download-100"),
        ] {
            model.update(cx, |model, cx| {
                model.installing = true;
                model.downloaded = downloaded;
                model.total = total;
                cx.notify();
            });
            cx.run_until_parked();
            let bounds = cx.debug_bounds(selector).unwrap();
            assert!(bounds.size.width > px(0.) && bounds.bottom() <= px(360.));
        }
    }
}
