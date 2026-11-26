//! Config: le `/etc/luna/config.toml` (ou `LUNA_CONFIG`) e `~/.config/luna/prefs.toml`.
//! Recebe e devolve valores crus; nao importa core nem efeitos.

use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

pub const SYSTEM_CONFIG_DEFAULT: &str = "/etc/luna/config.toml";
pub const RENDERERS: [&str; 3] = ["auto", "femtovg", "software"];
pub const LANGS: [&str; 2] = ["pt_BR", "en"];
pub const SCALES: [u32; 3] = [100, 125, 150];

/// `/etc/luna/config.toml`: instalado pelo build da ISO, so leitura em runtime.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default)]
pub struct SystemConfig {
    pub moonlight_bin: String,
    pub renderer: String,
    /// How long Select+Start must be held to open the overlay (ms).
    pub overlay_hold_ms: u64,
}

impl Default for SystemConfig {
    fn default() -> Self {
        SystemConfig { moonlight_bin: "moonlight".into(), renderer: "auto".into(), overlay_hold_ms: 2000 }
    }
}

/// `~/.config/luna/prefs.toml`: preferencias do Luna, escritas pelo proprio Luna.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    pub lang: String,
    pub text_scale: u32,
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs { lang: LANGS[0].into(), text_scale: SCALES[0] }
    }
}

/// `LUNA_CONFIG` vence; sem ele, o caminho da ISO.
pub fn system_config_path(luna_config_env: Option<&str>) -> PathBuf {
    match luna_config_env {
        Some(p) if !p.is_empty() => PathBuf::from(p),
        _ => PathBuf::from(SYSTEM_CONFIG_DEFAULT),
    }
}

/// `$HOME/.config/luna/prefs.toml`; sem HOME nao ha onde gravar, e devolve `None`.
pub fn prefs_path(home: Option<&str>) -> Option<PathBuf> {
    match home {
        Some(h) if !h.is_empty() => Some(Path::new(h).join(".config/luna/prefs.toml")),
        _ => None,
    }
}

/// Arquivo ausente vale o padrao. Renderer desconhecido e erro (a ponte cai no `auto`).
pub fn load_system(path: &Path) -> Result<SystemConfig, String> {
    let text = match fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(SystemConfig::default()),
        Err(e) => return Err(format!("{}: {e}", path.display())),
    };
    let cfg: SystemConfig = toml::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    if !RENDERERS.contains(&cfg.renderer.as_str()) {
        return Err(format!("renderer desconhecido: {}", cfg.renderer));
    }
    if cfg.overlay_hold_ms == 0 {
        return Err("overlay_hold_ms must be greater than zero".into());
    }
    Ok(cfg)
}

/// Arquivo ausente ou ilegivel vale o padrao; valores fora da lista viram o padrao.
pub fn load_prefs(path: &Path) -> Prefs {
    let parsed: Prefs = match fs::read_to_string(path) {
        Ok(t) => toml::from_str(&t).unwrap_or_default(),
        Err(_) => return Prefs::default(),
    };
    Prefs {
        lang: if LANGS.contains(&parsed.lang.as_str()) { parsed.lang } else { LANGS[0].into() },
        text_scale: if SCALES.contains(&parsed.text_scale) { parsed.text_scale } else { SCALES[0] },
    }
}

/// Escrita atomica: `.tmp`, sync, depois rename por cima do arquivo.
pub fn save_prefs(path: &Path, prefs: &Prefs) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let text = toml::to_string(prefs).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    let tmp = path.with_extension("toml.tmp");
    {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(text.as_bytes())?;
        f.sync_all()?;
    }
    fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp_dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("luna-config-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn caminho_de_config_respeita_luna_config() {
        assert_eq!(system_config_path(None), PathBuf::from("/etc/luna/config.toml"));
        assert_eq!(system_config_path(Some("")), PathBuf::from("/etc/luna/config.toml"));
        assert_eq!(system_config_path(Some("/x/c.toml")), PathBuf::from("/x/c.toml"));
    }

    #[test]
    fn caminho_de_prefs_sai_do_home() {
        assert_eq!(prefs_path(Some("/home/u")), Some(PathBuf::from("/home/u/.config/luna/prefs.toml")));
        assert_eq!(prefs_path(None), None);
    }

    #[test]
    fn sistema_ausente_vale_padrao() {
        let d = tmp_dir("sys-ausente");
        assert_eq!(load_system(&d.join("nao.toml")).unwrap(), SystemConfig::default());
    }

    #[test]
    fn sistema_le_renderer_e_rejeita_desconhecido() {
        let d = tmp_dir("sys-renderer");
        let ok = d.join("ok.toml");
        fs::write(&ok, "renderer = \"software\"\nmoonlight_bin = \"/usr/bin/moonlight\"\n").unwrap();
        let cfg = load_system(&ok).unwrap();
        assert_eq!((cfg.renderer.as_str(), cfg.moonlight_bin.as_str()), ("software", "/usr/bin/moonlight"));
        let ruim = d.join("ruim.toml");
        fs::write(&ruim, "renderer = \"vulkan\"\n").unwrap();
        assert!(load_system(&ruim).is_err());
    }

    #[test]
    fn system_reads_overlay_hold_and_rejects_zero() {
        let d = tmp_dir("sys-overlay");
        assert_eq!(load_system(&d.join("nao.toml")).unwrap().overlay_hold_ms, 2000);
        let ok = d.join("ok.toml");
        fs::write(&ok, "overlay_hold_ms = 1500\n").unwrap();
        assert_eq!(load_system(&ok).unwrap().overlay_hold_ms, 1500);
        let zero = d.join("zero.toml");
        fs::write(&zero, "overlay_hold_ms = 0\n").unwrap();
        assert!(load_system(&zero).is_err());
    }

    #[test]
    fn prefs_ausentes_ou_invalidas_viram_padrao() {
        let d = tmp_dir("prefs-invalidas");
        assert_eq!(load_prefs(&d.join("nao.toml")), Prefs::default());
        let p = d.join("prefs.toml");
        fs::write(&p, "lang = \"xx\"\ntext_scale = 300\n").unwrap();
        assert_eq!(load_prefs(&p), Prefs::default());
        fs::write(&p, "lang = \"en\"\ntext_scale = 125\n").unwrap();
        assert_eq!(load_prefs(&p), Prefs { lang: "en".into(), text_scale: 125 });
    }

    #[test]
    fn prefs_gravam_atomicamente_e_voltam_iguais() {
        let d = tmp_dir("prefs-roundtrip");
        let p = d.join("luna").join("prefs.toml");
        let prefs = Prefs { lang: "en".into(), text_scale: 150 };
        save_prefs(&p, &prefs).unwrap();
        assert_eq!(load_prefs(&p), prefs);
        assert!(!p.with_extension("toml.tmp").exists(), "o .tmp some depois do rename");
    }
}
