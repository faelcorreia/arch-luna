//! Pure parse of `xrandr --query`: one line per output at column 0, with its status and, when it is on, its mode.
//! Fixtures in `display/fixtures/`: a single screen, two screens, and a hybrid laptop (outputs of a second GPU).

use crate::core::{DisplayOutput, DisplaySnapshot};

/// The outputs of the text. An output is connected only when xrandr says so (`unknown connection` is not).
pub fn outputs(text: &str) -> Result<DisplaySnapshot, String> {
    let mut outputs = Vec::new();
    for line in text.lines() {
        if line.starts_with(char::is_whitespace) || line.starts_with("Screen") {
            continue;
        }
        let mut words = line.split_whitespace();
        let (Some(name), Some(status)) = (words.next(), words.next()) else { continue };
        if !matches!(status, "connected" | "disconnected" | "unknown") {
            continue;
        }
        let mode = words.find_map(geometry).map(str::to_string);
        outputs.push(DisplayOutput { name: name.to_string(), connected: status == "connected", mode: mode.filter(|_| status == "connected") });
    }
    if outputs.is_empty() {
        return Err("xrandr listed no output".into());
    }
    Ok(DisplaySnapshot { outputs })
}

/// `1920x1080` from `1920x1080+0+0`; None for any other word.
fn geometry(word: &str) -> Option<&str> {
    let (mode, position) = word.split_once('+')?;
    if !position.contains('+') {
        return None;
    }
    let (w, h) = mode.split_once('x')?;
    (w.parse::<u32>().is_ok() && h.parse::<u32>().is_ok()).then_some(mode)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SINGLE: &str = include_str!("fixtures/single.txt");
    const DUAL: &str = include_str!("fixtures/dual.txt");
    const HYBRID: &str = include_str!("fixtures/hybrid.txt");

    /// (name, connected, mode) of each output.
    fn list(text: &str) -> Vec<(String, bool, Option<String>)> {
        outputs(text).unwrap().outputs.into_iter().map(|o| (o.name, o.connected, o.mode)).collect()
    }

    fn row(name: &str, connected: bool, mode: Option<&str>) -> (String, bool, Option<String>) {
        (name.to_string(), connected, mode.map(str::to_string))
    }

    #[test]
    fn single_screen() {
        assert_eq!(
            list(SINGLE),
            vec![
                row("eDP-1", true, Some("1920x1080")),
                row("HDMI-1", false, None),
                row("DP-1", false, None),
            ]
        );
    }

    #[test]
    fn dual_screens_with_the_second_one_on() {
        let connected: Vec<String> = outputs(DUAL).unwrap().connected().map(|o| o.name.clone()).collect();
        assert_eq!(connected, vec!["eDP-1", "HDMI-1"]);
        assert_eq!(list(DUAL)[1], row("HDMI-1", true, Some("1920x1080")));
    }

    #[test]
    fn hybrid_laptop_outputs_of_the_second_gpu() {
        // The unknown connection is not a screen; the DP outputs of the second GPU are.
        assert_eq!(
            list(HYBRID),
            vec![
                row("eDP-1-1", true, Some("1920x1080")),
                row("HDMI-1-0", false, None),
                row("DP-1-0", false, None),
                row("DP-1-1", true, Some("2560x1440")),
                row("DP-1-2", false, None),
            ]
        );
    }

    #[test]
    fn text_without_outputs_is_an_error() {
        assert!(outputs("Screen 0: minimum 8 x 8\n").is_err());
        assert!(outputs("").is_err());
    }

    #[test]
    fn geometry_needs_a_resolution_and_a_position() {
        assert_eq!(geometry("1920x1080+0+0"), Some("1920x1080"));
        assert_eq!(geometry("primary"), None);
        assert_eq!(geometry("1920x1080"), None);
        assert_eq!(geometry("(normal"), None);
    }
}
