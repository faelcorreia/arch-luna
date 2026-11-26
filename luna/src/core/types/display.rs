//! Display data: the mode (a preference applied at start) and the outputs `xrandr --query` reports. Plain data.

/// The screen mode. `Auto` is what `moon-display auto` does at boot (mirror when there are two screens).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum DisplayMode {
    #[default]
    Auto,
    Mirror,
    Extend,
    /// Only this output (its xrandr name, e.g. `HDMI-1`).
    Only(String),
}

impl DisplayMode {
    /// From the preference: `auto`, `mirror`, `extend`, or `only` with the output. Anything else is `Auto`.
    pub fn from_pref(mode: &str, output: &str) -> DisplayMode {
        match mode {
            "mirror" => DisplayMode::Mirror,
            "extend" => DisplayMode::Extend,
            "only" if !output.is_empty() => DisplayMode::Only(output.to_string()),
            _ => DisplayMode::Auto,
        }
    }

    /// The preference pair (mode, output) that `from_pref` reads back.
    pub fn to_pref(&self) -> (String, String) {
        match self {
            DisplayMode::Auto => ("auto".into(), String::new()),
            DisplayMode::Mirror => ("mirror".into(), String::new()),
            DisplayMode::Extend => ("extend".into(), String::new()),
            DisplayMode::Only(o) => ("only".into(), o.clone()),
        }
    }
}

/// An output of the machine. `mode` is the resolution in use, when the output is on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Output {
    pub name: String,
    pub connected: bool,
    pub mode: Option<String>,
}

/// A fresh read of the outputs (`xrandr --query`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DisplaySnapshot {
    pub outputs: Vec<Output>,
}

impl DisplaySnapshot {
    /// The outputs with a screen plugged in.
    pub fn connected(&self) -> impl Iterator<Item = &Output> {
        self.outputs.iter().filter(|o| o.connected)
    }
}
