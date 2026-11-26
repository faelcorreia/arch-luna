//! Test fake of the audio server (test only): the sinks, the default output with its volume and mute, the HDMI
//! profiles, and the steps it was asked for. `DEFAULT_SINK` acts on the default output, as PulseAudio does.

use super::policy::{Step, DEFAULT_SINK};
use super::Pulse;
use crate::core::AudioSnapshot;

pub struct Fake {
    pub snap: AudioSnapshot,
    pub applied: Vec<Step>,
    pub chimes: usize,
    pub fail_read: bool,
    pub fail_apply: bool,
    pub fail_chime: bool,
}

impl Fake {
    pub fn new(snap: AudioSnapshot) -> Fake {
        Fake { snap, applied: Vec::new(), chimes: 0, fail_read: false, fail_apply: false, fail_chime: false }
    }
}

impl Fake {
    /// The alias, or the name of the default output (as PulseAudio resolves them).
    fn is_default(&self, sink: &str) -> bool {
        sink == DEFAULT_SINK || self.snap.default.as_deref() == Some(sink)
    }
}

impl Pulse for Fake {
    fn read(&mut self) -> Result<AudioSnapshot, String> {
        if self.fail_read {
            return Err("no server".into());
        }
        Ok(self.snap.clone())
    }

    fn apply(&mut self, step: &Step) -> Result<(), String> {
        self.applied.push(step.clone());
        if self.fail_apply {
            return Err("refused".into());
        }
        match step {
            Step::SetDefault(name) => self.snap.default = Some(name.clone()),
            Step::Mute { sink, muted } if self.is_default(sink) => self.snap.muted = *muted,
            Step::Volume { sink, percent } if self.is_default(sink) => self.snap.volume = *percent,
            Step::Mute { .. } | Step::Volume { .. } => {}
            Step::SetProfile { card, profile } => {
                for p in self.snap.profiles.iter_mut().filter(|p| &p.card == card) {
                    p.active = &p.profile == profile;
                    p.off = false;
                }
            }
        }
        Ok(())
    }

    fn chime(&mut self) -> Result<(), String> {
        self.chimes += 1;
        if self.fail_chime {
            Err("no player".into())
        } else {
            Ok(())
        }
    }
}
