use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Channel {
    Master,
    Game,
    Chat,
    Media,
    Aux,
    Mic,
}

impl Channel {
    pub const ALL: [Self; 6] = [Self::Master, Self::Game, Self::Chat, Self::Media, Self::Aux, Self::Mic];
    pub fn key(self) -> &'static str {
        match self {
            Self::Master => "master",
            Self::Game => "game",
            Self::Chat => "chatRender",
            Self::Media => "media",
            Self::Aux => "aux",
            Self::Mic => "chatCapture",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Level {
    pub percent: u8,
    pub muted: bool,
}

impl Level {
    fn parse(data: &Value) -> Option<Self> {
        let volume = data["volume"].as_f64()?;
        if !(0.0..=1.0).contains(&volume) {
            return None;
        }
        Some(Self {
            percent: (volume * 100.).round() as u8,
            muted: data["muted"].as_bool()?,
        })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Mixer {
    pub personal: [Option<Level>; 6],
    pub stream: [Option<Level>; 6],
}
impl Mixer {
    pub fn parse(data: &Value) -> Self {
        let mix = |key: &str| {
            Channel::ALL.map(|channel| {
                let source = if channel == Channel::Master {
                    &data["masters"]
                } else {
                    &data["devices"][channel.key()]
                };
                Level::parse(&source["stream"][key])
            })
        };
        Self {
            personal: mix("monitoring"),
            stream: mix("streaming"),
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Change {
    Volume(u8),
    Mute(bool),
}
impl Change {
    pub fn apply(self, level: &mut Level) {
        match self {
            Self::Volume(n) => level.percent = n,
            Self::Mute(m) => level.muted = m,
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn malformed_levels_are_isolated_and_chat_is_distinct_from_mic() {
        let mixer = Mixer::parse(&serde_json::json!({"devices":{
            "game":{"stream":{"monitoring":{"volume":1.1,"muted":false}}},
            "chatRender":{"stream":{"monitoring":{"volume":0.7,"muted":false}}},
            "chatCapture":{"stream":{"streaming":{"volume":0.45,"muted":true}}}
        }}));
        assert_eq!(mixer.personal[Channel::Game as usize], None);
        assert_eq!(
            mixer.personal[Channel::Chat as usize],
            Some(Level {
                percent: 70,
                muted: false
            })
        );
        assert_eq!(
            mixer.stream[Channel::Mic as usize],
            Some(Level {
                percent: 45,
                muted: true
            })
        );
        assert_eq!(mixer.personal[Channel::Mic as usize], None);
    }
}
