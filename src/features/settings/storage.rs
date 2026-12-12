use std::{
    fs,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::features::sonar::{AudioDevice, Channel};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Layout {
    pub order: [Channel; 6],
    pub visible: [bool; 6],
}

impl Default for Layout {
    fn default() -> Self {
        Self {
            order: Channel::ALL,
            visible: [true, true, true, true, false, false],
        }
    }
}

impl Layout {
    fn deserialize_or_default<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = serde_json::Value::deserialize(deserializer)?;
        Ok(serde_json::from_value::<Self>(raw)
            .ok()
            .filter(|layout| Channel::ALL.iter().all(|channel| layout.order.contains(channel)))
            .unwrap_or_default())
    }

    pub fn channels(self) -> impl Iterator<Item = Channel> {
        self.order.into_iter().filter(move |c| self.visible[*c as usize])
    }
    pub fn move_to(&mut self, from: usize, to: usize) {
        if from < to {
            self.order[from..=to].rotate_left(1)
        } else {
            self.order[to..=from].rotate_right(1)
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ThemePreference {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AppSettings {
    pub headset_device_id: Option<String>,
    pub speaker_device_id: Option<String>,
    pub shortcut: String,
    pub autostart: bool,
    #[serde(default = "default_media_keys_enabled")]
    pub media_keys_enabled: bool,
    #[serde(default)]
    pub theme: ThemePreference,
    #[serde(default, deserialize_with = "Layout::deserialize_or_default")]
    pub layout: Layout,
}

const fn default_media_keys_enabled() -> bool {
    true
}

impl AppSettings {
    pub(crate) fn has_missing_output(&self, devices: &[AudioDevice]) -> bool {
        [&self.headset_device_id, &self.speaker_device_id]
            .into_iter()
            .flatten()
            .any(|id| {
                !devices
                    .iter()
                    .any(|device| &device.id == id && device.state == "active")
            })
    }
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            headset_device_id: None,
            speaker_device_id: None,
            shortcut: "Ctrl+Alt+F9".into(),
            autostart: false,
            media_keys_enabled: true,
            layout: Layout::default(),
            theme: ThemePreference::System,
        }
    }
}

pub(crate) fn settings_path(installed: bool) -> Result<PathBuf> {
    let appdata = std::env::var_os("APPDATA").context("Windows 사용자 설정 폴더를 찾을 수 없습니다")?;
    let folder = if installed {
        "dev.wooseong.better-sonar"
    } else {
        "dev.wooseong.better-sonar.dev"
    };
    Ok(PathBuf::from(appdata).join(folder).join("settings.json"))
}

pub(crate) fn load(path: &Path) -> AppSettings {
    fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

pub(crate) fn save(path: &Path, settings: &AppSettings) -> Result<()> {
    let parent = path.parent().context("설정 폴더가 없습니다")?;
    fs::create_dir_all(parent).context("설정 폴더를 만들 수 없습니다")?;
    let mut file = tempfile::NamedTempFile::new_in(parent)?;
    serde_json::to_writer_pretty(file.as_file_mut(), settings)?;
    file.persist(path).context("설정 파일을 저장할 수 없습니다")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use tempfile::tempdir;

    use super::{AppSettings, Layout, ThemePreference, load, save};

    #[test]
    fn settings_round_trip_preserves_device_ids_shortcut_and_autostart() {
        let directory = tempdir().unwrap();
        let path = directory.path().join("nested/settings.json");
        let expected = AppSettings {
            headset_device_id: Some("headset-id".into()),
            speaker_device_id: Some("speaker-id".into()),
            shortcut: "Ctrl+Shift+F10".into(),
            autostart: true,
            media_keys_enabled: false,
            layout: Layout::default(),
            theme: ThemePreference::Dark,
        };

        save(&path, &AppSettings::default()).unwrap();
        save(&path, &expected).unwrap();

        assert_eq!(load(&path), expected);
    }

    #[test]
    fn duplicate_channels_reset_only_the_layout() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let mut settings = AppSettings {
            shortcut: "Ctrl+Shift+F8".into(),
            ..Default::default()
        };
        settings.layout.order[0] = super::Channel::Game;
        save(&path, &settings).unwrap();
        let loaded = load(&path);
        assert_eq!(loaded.layout, Layout::default());
        assert_eq!(loaded.shortcut, "Ctrl+Shift+F8");
    }

    #[test]
    fn hidden_channels_keep_their_order_after_restart() {
        use super::Channel::*;
        let dir = tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let mut settings = AppSettings::default();
        settings.layout.move_to(5, 0);
        settings.layout.visible[Master as usize] = false;
        settings.layout.visible[Mic as usize] = true;
        save(&path, &settings).unwrap();
        let mut layout = load(&path).layout;
        assert_eq!(layout.channels().collect::<Vec<_>>(), [Mic, Game, Chat, Media]);
        layout.visible[Master as usize] = true;
        assert_eq!(layout.channels().collect::<Vec<_>>(), [Mic, Master, Game, Chat, Media]);
        layout.visible.fill(false);
        assert_eq!(layout.channels().count(), 0);
    }

    #[test]
    fn missing_or_invalid_settings_fall_back_to_defaults() {
        let directory = tempdir().unwrap();
        let missing = directory.path().join("missing.json");
        assert_eq!(load(&missing), AppSettings::default());

        let invalid = directory.path().join("invalid.json");
        std::fs::write(&invalid, b"not json").unwrap();
        assert_eq!(load(&invalid), AppSettings::default());
    }

    #[test]
    fn legacy_settings_enable_media_keys_and_follow_system_theme_by_default() {
        let directory = tempdir().unwrap();
        let path = directory.path().join("settings.json");
        std::fs::write(
            &path,
            r#"{
                "headsetDeviceId": null,
                "speakerDeviceId": null,
                "shortcut": "Ctrl+Shift+F8",
                "autostart": false
            }"#,
        )
        .unwrap();

        let settings = load(&path);
        assert_eq!(settings.layout, Layout::default());
        assert!(settings.media_keys_enabled);
        assert_eq!(settings.shortcut, "Ctrl+Shift+F8");
        assert_eq!(settings.theme, ThemePreference::System);
    }
}
