pub(crate) struct Assets;

impl gpui::AssetSource for Assets {
    fn load(&self, path: &str) -> gpui::Result<Option<std::borrow::Cow<'static, [u8]>>> {
        if path == "ghost" {
            return Ok(Some(std::borrow::Cow::Borrowed(include_bytes!("../assets/tray.svg"))));
        }
        let d = match path {
            "Master" => "M3 10v4m4-9v14m5-17v20m5-16v12m4-8v4",
            "Game" => "M7 6h10q3 0 4 5l1 6q0 4-4 1l-3-3H9l-3 3q-4 3-4-1l1-6q1-5 4-5M6 11h4m-2-2v4m7-2h.2m2.8-2h.2",
            "Chat" => "M21 11a9 8 0 0 1-9 8q-2 0-4-1l-5 2 1-5a9 8 0 1 1 17-4M8 11h.1m4 0h.1m4 0h.1",
            "Media" => {
                "M9 18V5l12-2v13M9 18a3 2.5 0 1 1-6 0 3 2.5 0 1 1 6 0m12-2a3 2.5 0 1 1-6 0 3 2.5 0 1 1 6 0M9 9l12-2"
            }
            "Aux" => "M4 5v14M12 8v8M20 3v18",
            "Mic" => "M9 6a3 3 0 1 1 6 0v6a3 3 0 0 1-6 0zM5 11a7 7 0 1 0 14 0m-7 7v4",
            "vol" => "M3 9h4l5-4v14l-5-4H3zM16 9q3 3 0 6m3-9q6 6 0 12",
            "mute" => "M3 9h4l5-4v14l-5-4H3zM16 10l5 5m0-5-5 5",
            "head" => "M3 15v-3a9 9 0 0 1 18 0v3M3 14h4v6H5q-2 0-2-2zM21 14h-4v6h2q2 0 2-2z",
            "grip" => "M9 6h.1M15 6h.1M9 12h.1M15 12h.1M9 18h.1M15 18h.1",
            "speaker" => "M5 3h14v18H5zM9 15a3 3 0 1 1 6 0 3 3 0 1 1-6 0M12 7h.1",
            _ => return gpui_component_assets::Assets.load(path),
        };
        Ok(Some(format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="{d}"/></svg>"#).into_bytes().into()))
    }
    fn list(&self, path: &str) -> gpui::Result<Vec<gpui::SharedString>> {
        gpui_component_assets::Assets.list(path)
    }
}
