use anyhow::Result;
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

use crate::features::sonar::{AppSnapshot, ConnectionStatus};

pub struct Tray {
    icon: TrayIcon,
    tooltip: String,
    appearance: IconAppearance,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct IconAppearance {
    light_taskbar: bool,
    using_speaker: bool,
}

impl IconAppearance {
    fn new(light_taskbar: bool, snapshot: Option<&AppSnapshot>) -> Self {
        let using_speaker = snapshot.is_some_and(|snapshot| {
            snapshot.status == ConnectionStatus::Connected
                && snapshot.settings.speaker_device_id.is_some()
                && snapshot.personal_device_id == snapshot.settings.speaker_device_id
        });
        Self {
            light_taskbar,
            using_speaker,
        }
    }

    fn png(self) -> &'static [u8] {
        match (self.using_speaker, self.light_taskbar) {
            (false, true) => include_bytes!("../../assets/tray-light.png"),
            (false, false) => include_bytes!("../../assets/tray-dark.png"),
            (true, true) => include_bytes!("../../assets/tray-speaker-light.png"),
            (true, false) => include_bytes!("../../assets/tray-speaker-dark.png"),
        }
    }

    fn icon(self) -> Result<Icon> {
        let rgba = image::load_from_memory(self.png())?.into_rgba8();
        let (width, height) = rgba.dimensions();
        Ok(Icon::from_rgba(rgba.into_raw(), width, height)?)
    }
}

impl Tray {
    pub fn new() -> Result<Self> {
        let appearance = IconAppearance::new(crate::windows::taskbar_uses_light_theme(), None);
        let icon = TrayIconBuilder::new()
            .with_tooltip("Better Sonar")
            .with_icon(appearance.icon()?)
            .build()?;
        Ok(Self {
            icon,
            tooltip: "Better Sonar".into(),
            appearance,
        })
    }

    pub fn update(&mut self, snapshot: &AppSnapshot) -> Result<()> {
        let appearance = IconAppearance::new(crate::windows::taskbar_uses_light_theme(), Some(snapshot));
        if self.appearance != appearance {
            self.icon.set_icon(Some(appearance.icon()?))?;
            self.appearance = appearance;
        }

        let tooltip = match &snapshot.personal_device_name {
            Some(name) => format!("Better Sonar · 현재: {name}"),
            None => format!("Better Sonar · {}", snapshot.message),
        };
        if self.tooltip != tooltip {
            self.icon.set_tooltip(Some(&tooltip))?;
            self.tooltip = tooltip;
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use crate::features::settings::AppSettings;

    use super::{AppSnapshot, ConnectionStatus, IconAppearance};
    use crate::features::sonar::AudioDevice;

    fn snapshot() -> AppSnapshot {
        AppSnapshot {
            mixer: Default::default(),
            status: ConnectionStatus::Connected,
            message: "연결됨".into(),
            mode: Some("stream".into()),
            devices: vec![AudioDevice {
                id: "speaker".into(),
                name: "Speakers".into(),
                state: "active".into(),
                channels: 2,
            }],
            input_devices: vec![AudioDevice {
                id: "microphone".into(),
                name: "Microphone".into(),
                state: "active".into(),
                channels: 1,
            }],
            personal_device_id: Some("speaker".into()),
            personal_device_name: Some("Speakers".into()),
            stream_device_id: Some("speaker".into()),
            stream_device_name: Some("Speakers".into()),
            mic_device_id: Some("microphone".into()),
            mic_device_name: Some("Microphone".into()),
            settings: AppSettings::default(),
            last_updated_at: 1,
        }
    }

    #[test]
    fn only_the_connected_personal_speaker_uses_the_bare_ghost() {
        for (light_taskbar, original, speaker) in [
            (
                true,
                include_bytes!("../../assets/tray-light.png").as_slice(),
                include_bytes!("../../assets/tray-speaker-light.png").as_slice(),
            ),
            (
                false,
                include_bytes!("../../assets/tray-dark.png").as_slice(),
                include_bytes!("../../assets/tray-speaker-dark.png").as_slice(),
            ),
        ] {
            let mut snapshot = snapshot();
            let png = |snapshot: &AppSnapshot| IconAppearance::new(light_taskbar, Some(snapshot)).png();

            assert_ne!(speaker, original);
            assert_eq!(IconAppearance::new(light_taskbar, None).png(), original);
            assert_eq!(png(&snapshot), original);

            snapshot.settings.speaker_device_id = Some("speaker".into());
            snapshot.settings.headset_device_id = Some("headset".into());
            assert_eq!(png(&snapshot), speaker);

            snapshot.status = ConnectionStatus::GgNotRunning;
            assert_eq!(png(&snapshot), original);

            snapshot.status = ConnectionStatus::Connected;
            for id in [Some("headset"), Some("other"), None] {
                snapshot.personal_device_id = id.map(str::to_owned);
                assert_eq!(png(&snapshot), original);
            }

            snapshot.settings.speaker_device_id = None;
            assert_eq!(png(&snapshot), original);
        }
    }
}
