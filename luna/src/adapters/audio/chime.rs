//! The short test sound (`audio/chime.wav`, generated for this project, 0.3 s). It plays on the default output with
//! `pw-play`, or with `paplay` when PipeWire's player is not installed. Each run has a time limit.

use crate::adapters::timed::{self, RunError};
use std::time::Duration;

/// The WAV the binary carries (22.05 kHz, 16-bit mono).
pub const WAV: &[u8] = include_bytes!("chime.wav");
const LIMIT: Duration = Duration::from_secs(5);

/// Plays the chime and returns when it has (or after the limit). An error names what failed.
pub fn play() -> Result<(), String> {
    let path = std::env::temp_dir().join(format!("luna-chime-{}.wav", std::process::id()));
    std::fs::write(&path, WAV).map_err(|e| format!("chime: {e}"))?;
    let file = path.to_string_lossy().to_string();
    let result = match timed::status("pw-play", &[&file], LIMIT) {
        Err(RunError::NotFound) => timed::status("paplay", &[&file], LIMIT),
        other => other,
    };
    let _ = std::fs::remove_file(&path);
    result.map_err(|e| match e {
        RunError::NotFound => "neither pw-play nor paplay is installed".into(),
        RunError::Failed(m) => m,
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_chime_is_small_and_a_wave_file() {
        assert!(super::WAV.len() < 50 * 1024, "{} bytes", super::WAV.len());
        assert_eq!(&super::WAV[0..4], b"RIFF");
        assert_eq!(&super::WAV[8..12], b"WAVE");
    }
}
