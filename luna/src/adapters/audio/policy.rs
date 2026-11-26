//! The policy of the outputs, pure: from a fresh read, the steps the owner runs. The rules are moon-audio's (an HDMI
//! profile for a card with no profile on; a new sink unmuted at 100%; a new HDMI output becomes the default) plus the
//! user's choice (the chosen output is the default whenever it is there, and it beats the HDMI rule) and Bluetooth (a
//! headset that connected by request becomes the output until it goes away, and the chosen output waits meanwhile).
//! Tests in `audio/policy/tests.rs`.

use crate::core::{AudioSnapshot, SinkKind};
use std::collections::BTreeSet;
use std::time::Instant;

/// The default output, for volume and mute (PulseAudio's alias; it follows the default as it changes).
pub const DEFAULT_SINK: &str = "@DEFAULT_SINK@";

/// One change the owner makes with `pactl`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    SetDefault(String),
    /// Mute or unmute a sink (`DEFAULT_SINK` for the default one).
    Mute { sink: String, muted: bool },
    /// Volume of a sink, in percent (`DEFAULT_SINK` for the default one).
    Volume { sink: String, percent: u32 },
    SetProfile { card: String, profile: String },
}

/// What the policy remembers between reads.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Memory {
    /// The sinks of the last read; `None` before the first one, when every sink is new.
    seen: Option<BTreeSet<String>>,
    /// A Bluetooth output asked for: the address as it appears in the sink name, and when to give up.
    prefer: Option<(String, Instant)>,
    /// The Bluetooth output that is the default because it was asked for.
    on_bt: Option<String>,
}

impl Memory {
    /// A Bluetooth output connected: it becomes the default once its sink shows up (until `until`).
    pub fn prefer_bluetooth(&mut self, address: &str, until: Instant) {
        self.prefer = Some((address.replace(':', "_"), until));
    }

    /// The user chose an output, or went back to HDMI: no Bluetooth override is left.
    pub fn forget_override(&mut self) {
        self.prefer = None;
        self.on_bt = None;
    }
}

/// The steps for this read. `pref` is the chosen output ("" none). `Memory` is updated for the next read.
pub fn plan(read: &AudioSnapshot, pref: &str, mem: &mut Memory, now: Instant) -> Vec<Step> {
    let mut steps = Vec::new();
    // A card with no profile on gets its HDMI profile (its first one).
    let mut carded: BTreeSet<&str> = BTreeSet::new();
    for p in read.profiles.iter().filter(|p| p.off) {
        if carded.insert(p.card.as_str()) {
            steps.push(Step::SetProfile { card: p.card.clone(), profile: p.profile.clone() });
        }
    }
    bluetooth(read, mem, now, &mut steps);
    // Sinks that were not there at the last read are new: unmuted at 100%; an HDMI one may become the default.
    let before = mem.seen.take();
    let first = before.is_none();
    let before = before.unwrap_or_default();
    let mut seen = BTreeSet::new();
    for s in &read.sinks {
        seen.insert(s.name.clone());
        if first || !before.contains(&s.name) {
            steps.push(Step::Mute { sink: s.name.clone(), muted: false });
            steps.push(Step::Volume { sink: s.name.clone(), percent: 100 });
            let free = pref.is_empty() && mem.on_bt.is_none() && mem.prefer.is_none();
            if s.kind == SinkKind::Hdmi && free {
                steps.push(Step::SetDefault(s.name.clone()));
            }
        }
    }
    mem.seen = Some(seen);
    // The chosen output is the default whenever it is there, unless a Bluetooth output took the place.
    let chosen_here = read.sink(pref).is_some();
    if !pref.is_empty() && chosen_here && mem.on_bt.is_none() && mem.prefer.is_none() && read.default.as_deref() != Some(pref) {
        steps.push(Step::SetDefault(pref.to_string()));
    }
    steps
}

/// The Bluetooth override: the asked output becomes the default when it shows up; it is given up after its deadline
/// and when it goes away.
fn bluetooth(read: &AudioSnapshot, mem: &mut Memory, now: Instant, steps: &mut Vec<Step>) {
    if let Some((mac, until)) = mem.prefer.clone() {
        let found = read.sinks.iter().find(|s| s.kind == SinkKind::Bluetooth && s.name.contains(&mac));
        match found {
            Some(s) => {
                mem.prefer = None;
                mem.on_bt = Some(s.name.clone());
                if read.default.as_deref() != Some(s.name.as_str()) {
                    steps.push(Step::SetDefault(s.name.clone()));
                }
            }
            None if now >= until => mem.prefer = None,
            None => {}
        }
    }
    if mem.on_bt.as_ref().is_some_and(|name| read.sink(name).is_none()) {
        mem.on_bt = None;
    }
}

#[cfg(test)]
mod tests;
