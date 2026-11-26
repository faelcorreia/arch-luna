//! Audio data the owner sends (`adapters/audio.rs`) and the Audio screen shows. Plain data; no I/O.

/// What a sink is, from its name: an HDMI output, a Bluetooth device, or anything else.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SinkKind {
    Hdmi,
    Bluetooth,
    Other,
}

/// An output (PulseAudio sink). `name` is the key the owner sets and the preference stores.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sink {
    pub name: String,
    pub description: String,
    pub kind: SinkKind,
}

/// An HDMI profile of a sound card that is available. `active`: this is the card's profile now. `off`: the card
/// has no profile on (the owner turns an HDMI profile on for it, as moon-audio did).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HdmiProfile {
    pub card: String,
    pub profile: String,
    pub description: String,
    pub active: bool,
    pub off: bool,
}

/// A fresh read of the audio: the sinks, the default one with its volume (percent) and mute, and the HDMI profiles.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AudioSnapshot {
    pub sinks: Vec<Sink>,
    pub default: Option<String>,
    pub volume: u32,
    pub muted: bool,
    pub profiles: Vec<HdmiProfile>,
}

impl AudioSnapshot {
    pub fn sink(&self, name: &str) -> Option<&Sink> {
        self.sinks.iter().find(|s| s.name == name)
    }

    /// The default output, if it is one of the sinks.
    pub fn default_sink(&self) -> Option<&Sink> {
        self.default.as_deref().and_then(|n| self.sink(n))
    }

    /// The first HDMI output, the target of "Back to HDMI".
    pub fn hdmi(&self) -> Option<&Sink> {
        self.sinks.iter().find(|s| s.kind == SinkKind::Hdmi)
    }
}
