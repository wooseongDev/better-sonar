use std::sync::Arc;

use tokio::sync::{Mutex, RwLock};

use super::{
    AppSnapshot, ConnectionStatus,
    client::{SonarClient, SonarError},
    unix_millis,
};
use crate::features::settings::AppSettings;

pub(crate) struct AppRuntime {
    client: SonarClient,
    settings: RwLock<AppSettings>,
    snapshot: RwLock<AppSnapshot>,
    operation: Mutex<()>,
}

impl AppRuntime {
    pub fn new(initial_settings: AppSettings) -> Result<Arc<Self>, SonarError> {
        let snapshot = AppSnapshot::disconnected(
            ConnectionStatus::SonarStarting,
            "Sonar 연결을 확인하고 있습니다",
            initial_settings.clone(),
        );
        Ok(Arc::new(Self {
            client: SonarClient::new()?,
            settings: RwLock::new(initial_settings),
            snapshot: RwLock::new(snapshot),
            operation: Mutex::new(()),
        }))
    }

    pub async fn snapshot(&self) -> AppSnapshot {
        self.snapshot.read().await.clone()
    }

    pub async fn refresh(&self) -> AppSnapshot {
        let settings = self.settings.read().await.clone();
        let next = match self.client.state().await {
            Ok(state) => {
                let current_name = state
                    .devices
                    .iter()
                    .find(|device| device.id == state.personal_device_id)
                    .map(|device| device.name.clone());
                let mic_name = state
                    .input_devices
                    .iter()
                    .find(|device| device.id == state.mic_device_id)
                    .map(|device| device.name.clone());
                let message = if settings.has_missing_output(&state.devices) {
                    "Sonar for Streamers 연결됨. 저장된 장치 중 하나가 연결되어 있지 않습니다"
                } else {
                    "Sonar for Streamers에 연결되었습니다"
                };
                AppSnapshot {
                    mixer: state.mixer,
                    status: ConnectionStatus::Connected,
                    message: message.into(),
                    mode: Some(state.mode),
                    devices: state.devices,
                    input_devices: state.input_devices,
                    personal_device_id: Some(state.personal_device_id),
                    personal_device_name: current_name,
                    stream_device_id: Some(state.stream_device_id),
                    stream_device_name: state.stream_device_name,
                    mic_device_id: Some(state.mic_device_id),
                    mic_device_name: mic_name,
                    settings,
                    last_updated_at: unix_millis(),
                }
            }
            Err(error) => snapshot_from_error(error, settings),
        };
        *self.snapshot.write().await = next.clone();
        next
    }

    pub async fn adjust(&self, channel: super::Channel, change: super::Change) -> Result<super::Mixer, String> {
        let _guard = self.operation.lock().await;
        let result = self.client.adjust(channel, change).await.map_err(|e| e.to_string());
        if let Ok(mixer) = result {
            self.snapshot.write().await.mixer = mixer;
        }
        result
    }

    pub async fn set_output(&self, device_id: &str) -> Result<AppSnapshot, String> {
        let _guard = self.operation.lock().await;
        self.client
            .set_personal_output(device_id)
            .await
            .map_err(|error| error.to_string())?;
        let snapshot = self.refresh().await;
        if snapshot.personal_device_id.as_deref() != Some(device_id) {
            return Err("전환 후 Personal Mix 상태를 확인하지 못했습니다".into());
        }
        Ok(snapshot)
    }

    pub async fn set_stream_output(&self, device_id: &str) -> Result<AppSnapshot, String> {
        let _guard = self.operation.lock().await;
        self.client
            .set_stream_output(device_id)
            .await
            .map_err(|error| error.to_string())?;
        let snapshot = self.refresh().await;
        if snapshot.stream_device_id.as_deref() != Some(device_id) {
            return Err("전환 후 Stream Mix 상태를 확인하지 못했습니다".into());
        }
        Ok(snapshot)
    }

    pub async fn set_mic_input(&self, device_id: &str) -> Result<AppSnapshot, String> {
        let _guard = self.operation.lock().await;
        self.client
            .set_mic_input(device_id)
            .await
            .map_err(|error| error.to_string())?;
        let snapshot = self.refresh().await;
        if snapshot.mic_device_id.as_deref() != Some(device_id) {
            return Err("전환 후 마이크 입력 상태를 확인하지 못했습니다".into());
        }
        Ok(snapshot)
    }

    pub async fn toggle(&self) -> Result<AppSnapshot, String> {
        let current = self.refresh().await;
        if current.status != ConnectionStatus::Connected {
            return Err(current.message);
        }
        let settings = self.settings.read().await.clone();
        let headset = settings.headset_device_id.ok_or("빠른 전환에서 출력 1을 선택하세요")?;
        let speaker = settings.speaker_device_id.ok_or("빠른 전환에서 출력 2를 선택하세요")?;
        if headset == speaker {
            return Err("빠른 전환에는 서로 다른 장치를 선택하세요".into());
        }
        let target = if current.personal_device_id.as_deref() == Some(headset.as_str()) {
            speaker
        } else {
            headset
        };
        self.set_output(&target).await
    }

    pub async fn apply_settings(&self, value: AppSettings) -> AppSnapshot {
        *self.settings.write().await = value.clone();
        let mut snapshot = self.snapshot.write().await;
        snapshot.settings = value;
        snapshot.clone()
    }

    #[cfg(windows)]
    pub async fn control_personal_volume(&self, action: super::PersonalVolumeAction) -> Result<(), String> {
        let _guard = self.operation.lock().await;
        self.client
            .control_personal_volume(action)
            .await
            .map_err(|error| error.to_string())
    }
}

fn snapshot_from_error(error: SonarError, settings: AppSettings) -> AppSnapshot {
    let status = match &error {
        SonarError::GgNotRunning => ConnectionStatus::GgNotRunning,
        SonarError::SonarDisabled => ConnectionStatus::SonarDisabled,
        SonarError::SonarStarting => ConnectionStatus::SonarStarting,
        SonarError::WrongMode => ConnectionStatus::WrongMode,
        SonarError::ApiChanged(_) => ConnectionStatus::ApiChanged,
        SonarError::DeviceUnavailable | SonarError::Transport(_) | SonarError::Verification(_) => {
            ConnectionStatus::CommunicationError
        }
    };
    AppSnapshot::disconnected(status, error.to_string(), settings)
}

#[cfg(test)]
mod tests {
    use super::{AppSettings, ConnectionStatus, SonarError, snapshot_from_error};

    #[test]
    fn discovery_errors_keep_their_user_facing_status() {
        let cases = [
            (SonarError::GgNotRunning, ConnectionStatus::GgNotRunning),
            (SonarError::SonarDisabled, ConnectionStatus::SonarDisabled),
            (SonarError::SonarStarting, ConnectionStatus::SonarStarting),
            (SonarError::WrongMode, ConnectionStatus::WrongMode),
            (SonarError::ApiChanged("changed".into()), ConnectionStatus::ApiChanged),
            (SonarError::DeviceUnavailable, ConnectionStatus::CommunicationError),
            (
                SonarError::Verification("failed".into()),
                ConnectionStatus::CommunicationError,
            ),
        ];

        for (error, expected) in cases {
            assert_eq!(snapshot_from_error(error, AppSettings::default()).status, expected);
        }
    }
}
