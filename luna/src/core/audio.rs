//! Audio in the core: the Audio screen (Settings row 6): the outputs, the HDMI profile, volume (0 to 150%), mute,
//! "Test sound", and "Back to HDMI" (shown while the output is Bluetooth and an HDMI output exists). Pure: the owner
//! `adapters/audio.rs` does the I/O. The screen is `ui/screens/audio.slint`. Tests in `core/audio/tests.rs`.

use super::types::{Action, AudioSnapshot, Event, Focus, Request, SinkKind};
use super::Core;

/// Volume limits and step, in percent.
pub const VOLUME_MAX: u32 = 150;
pub const VOLUME_STEP: u32 = 10;
/// The Settings row of this screen.
pub(super) const SETTINGS_ROW: usize = 6;

/// One row of the Audio screen, in order: the outputs, the HDMI profile (when a card has one), volume, mute, the
/// test sound, and "Back to HDMI".
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Row {
    /// Index into the snapshot's sinks. Accept makes it the output (and the preference).
    Sink(usize),
    /// Accept goes on to the next HDMI profile.
    Profile,
    /// Left and right change the volume by `VOLUME_STEP`.
    Volume,
    Mute,
    Test,
    BackToHdmi,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AudioState {
    snapshot: AudioSnapshot,
    open: bool,
    focus: usize,
    /// The output the user chose ("" none). The owner keeps it as the default output.
    sink_pref: String,
    /// The last request failed (the screen says so); the next success clears it.
    failed: bool,
}

impl AudioState {
    pub fn snapshot(&self) -> &AudioSnapshot {
        &self.snapshot
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn focus(&self) -> usize {
        self.focus
    }

    pub fn failed(&self) -> bool {
        self.failed
    }

    pub fn sink_pref(&self) -> &str {
        &self.sink_pref
    }

    pub fn rows(&self) -> Vec<Row> {
        let mut rows: Vec<Row> = (0..self.snapshot.sinks.len()).map(Row::Sink).collect();
        if !self.snapshot.profiles.is_empty() {
            rows.push(Row::Profile);
        }
        rows.extend([Row::Volume, Row::Mute, Row::Test]);
        let bluetooth_out = self.snapshot.default_sink().is_some_and(|s| s.kind == SinkKind::Bluetooth);
        if bluetooth_out && self.snapshot.hdmi().is_some() {
            rows.push(Row::BackToHdmi);
        }
        rows
    }
}

impl Core {
    pub fn audio(&self) -> &AudioState {
        &self.audio
    }

    pub(super) fn audio_open(&self) -> bool {
        self.audio.open
    }

    /// Closes the Audio screen without moving the focus (the overlay does it when it closes or the stream ends).
    pub(super) fn close_audio(&mut self) {
        self.audio.open = false;
    }

    /// The preference of the output, read at start (`config.rs`).
    pub(super) fn set_sink_pref(&mut self, name: &str) {
        self.audio.sink_pref = name.to_string();
    }

    /// Settings row 6: opens the Audio screen and asks for a fresh read.
    pub(super) fn open_audio(&mut self) -> Vec<Request> {
        self.audio.open = true;
        self.audio.focus = 0;
        self.audio.failed = false;
        vec![Request::AudioRefresh]
    }

    pub(super) fn apply_audio_screen(&mut self, action: Action) -> Vec<Request> {
        let rows = self.audio.rows();
        match action {
            Action::Back => {
                self.audio.open = false;
                self.focus = Focus::Item(SETTINGS_ROW);
                Vec::new()
            }
            Action::Up => {
                self.audio.focus = self.audio.focus.saturating_sub(1);
                Vec::new()
            }
            Action::Down => {
                self.audio.focus = (self.audio.focus + 1).min(rows.len().saturating_sub(1));
                Vec::new()
            }
            Action::Left => self.audio_volume(&rows, -1),
            Action::Right => self.audio_volume(&rows, 1),
            Action::Accept => self.audio_accept(&rows),
            _ => Vec::new(),
        }
    }

    fn audio_volume(&mut self, rows: &[Row], dir: i64) -> Vec<Request> {
        if rows.get(self.audio.focus) != Some(&Row::Volume) {
            return Vec::new();
        }
        let next = self.audio.snapshot.volume as i64 + dir * VOLUME_STEP as i64;
        let volume = next.clamp(0, VOLUME_MAX as i64) as u32;
        self.audio.snapshot.volume = volume;
        vec![Request::AudioSetVolume(volume)]
    }

    fn audio_accept(&mut self, rows: &[Row]) -> Vec<Request> {
        let Some(row) = rows.get(self.audio.focus).cloned() else { return Vec::new() };
        match row {
            Row::Sink(i) => match self.audio.snapshot.sinks.get(i).map(|s| s.name.clone()) {
                Some(name) => self.choose_sink(name),
                None => Vec::new(),
            },
            Row::Profile => self.next_profile(),
            Row::Volume => Vec::new(),
            Row::Mute => {
                let muted = !self.audio.snapshot.muted;
                self.audio.snapshot.muted = muted;
                vec![Request::AudioSetMute(muted)]
            }
            Row::Test => vec![Request::AudioTestSound],
            Row::BackToHdmi => match self.audio.snapshot.hdmi().map(|s| s.name.clone()) {
                Some(name) => self.choose_sink(name),
                None => Vec::new(),
            },
        }
    }

    /// A chosen output is the preference (saved with the others) and the default now (the owner plays the sound).
    fn choose_sink(&mut self, name: String) -> Vec<Request> {
        self.audio.sink_pref = name.clone();
        let mut requests = self.save_request();
        requests.push(Request::AudioSetSink { name });
        requests
    }

    /// The next HDMI profile after the active one (the first one when none is active).
    fn next_profile(&self) -> Vec<Request> {
        let profiles = &self.audio.snapshot.profiles;
        if profiles.is_empty() {
            return Vec::new();
        }
        let next = profiles.iter().position(|p| p.active).map_or(0, |i| (i + 1) % profiles.len());
        let p = &profiles[next];
        vec![Request::AudioSetProfile { card: p.card.clone(), profile: p.profile.clone() }]
    }

    pub(super) fn apply_audio_event(&mut self, event: Event) -> Vec<Request> {
        match event {
            Event::Audio(snapshot) => {
                self.audio.snapshot = snapshot;
                let n = self.audio.rows().len();
                self.audio.focus = self.audio.focus.min(n.saturating_sub(1));
            }
            Event::AudioResult { ok } => self.audio.failed = !ok,
            _ => {}
        }
        Vec::new()
    }
}

#[cfg(test)]
mod tests;
