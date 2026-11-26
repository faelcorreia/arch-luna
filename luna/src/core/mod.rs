//! Core: estado da UI, telas e intencoes. Puro: sem I/O, sem slint, sem Command, sem D-Bus.
//! Pedidos de efeito saem como `Request`; quem executa e o `main.rs` ligando os donos.

/// Intencao de entrada (ver ARCH.md, tabela da camada de entrada).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Up,
    Down,
    Left,
    Right,
    Accept,
    Back,
    TabPrev,
    TabNext,
    Menu,
}

impl Action {
    /// Codigo que o Slint manda (ordem fixa, igual ao comentario de `ui/app.slint`).
    pub fn from_code(code: i32) -> Option<Action> {
        Some(match code {
            0 => Action::Up,
            1 => Action::Down,
            2 => Action::Left,
            3 => Action::Right,
            4 => Action::Accept,
            5 => Action::Back,
            6 => Action::TabPrev,
            7 => Action::TabNext,
            8 => Action::Menu,
            _ => return None,
        })
    }
}

/// Abas da tela. A ordem e a do Slint (`aba`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Home,
    Settings,
    Power,
}

impl Tab {
    const ALL: [Tab; 3] = [Tab::Home, Tab::Settings, Tab::Power];

    pub fn index(self) -> i32 {
        Tab::ALL.iter().position(|t| *t == self).unwrap_or(0) as i32
    }

    /// Quantos itens focaveis a aba tem (Inicio ainda nao tem nenhum).
    fn items(self) -> usize {
        match self {
            Tab::Home => 0,
            Tab::Settings => 2,
            Tab::Power => 1,
        }
    }
}

/// Pedido ao dono de efeito. O core nunca executa; so pede.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    /// Preferencias mudaram: quem grava e `config.rs` (escrita atomica).
    SavePrefs { lang: String, text_scale: u32 },
    /// Intencao de desligar. Sem efeito ate o dono `effects/power.rs` existir.
    PowerOff,
}

/// Idiomas e escalas validos; `config.rs` ja filtra o que chega do disco.
const LANGS: [&str; 2] = ["pt_BR", "en"];
const SCALES: [u32; 3] = [100, 125, 150];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Core {
    tab: Tab,
    focus: usize,
    lang: String,
    text_scale: u32,
}

impl Core {
    pub fn new(lang: &str, text_scale: u32) -> Core {
        let lang = if LANGS.contains(&lang) { lang } else { LANGS[0] };
        let text_scale = if SCALES.contains(&text_scale) { text_scale } else { SCALES[0] };
        Core { tab: Tab::Home, focus: 0, lang: lang.to_string(), text_scale }
    }

    pub fn tab(&self) -> Tab {
        self.tab
    }

    pub fn focus(&self) -> usize {
        self.focus
    }

    pub fn lang(&self) -> &str {
        &self.lang
    }

    pub fn text_scale(&self) -> u32 {
        self.text_scale
    }

    /// Aplica uma acao e devolve os pedidos de efeito que ela gerou.
    pub fn apply(&mut self, action: Action) -> Vec<Request> {
        match action {
            Action::Up => self.focus = self.focus.saturating_sub(1),
            Action::Down => {
                let last = self.tab.items().saturating_sub(1);
                self.focus = (self.focus + 1).min(last);
            }
            Action::TabPrev => self.switch_tab(-1),
            Action::TabNext => self.switch_tab(1),
            Action::Back => self.switch_to(Tab::Home),
            Action::Left => return self.change_setting(-1),
            Action::Right => return self.change_setting(1),
            Action::Accept => return self.activate(),
            Action::Menu => {}
        }
        Vec::new()
    }

    fn switch_tab(&mut self, step: i32) {
        let n = Tab::ALL.len() as i32;
        let idx = (self.tab.index() + step).rem_euclid(n) as usize;
        self.switch_to(Tab::ALL[idx]);
    }

    fn switch_to(&mut self, tab: Tab) {
        self.tab = tab;
        self.focus = 0;
    }

    /// Esquerda/direita mudam o valor do item focado em Ajustes (idioma e escala).
    fn change_setting(&mut self, step: i32) -> Vec<Request> {
        if self.tab != Tab::Settings {
            return Vec::new();
        }
        match self.focus {
            0 => self.toggle_lang(),
            1 => {
                let i = SCALES.iter().position(|s| *s == self.text_scale).unwrap_or(0) as i32;
                let n = SCALES.len() as i32;
                self.text_scale = SCALES[(i + step).rem_euclid(n) as usize];
            }
            _ => return Vec::new(),
        }
        self.save_request()
    }

    fn activate(&mut self) -> Vec<Request> {
        match (self.tab, self.focus) {
            (Tab::Settings, 0) => {
                self.toggle_lang();
                self.save_request()
            }
            (Tab::Settings, 1) => self.change_setting(1),
            (Tab::Power, 0) => vec![Request::PowerOff],
            _ => Vec::new(),
        }
    }

    fn toggle_lang(&mut self) {
        let next = if self.lang == LANGS[0] { LANGS[1] } else { LANGS[0] };
        self.lang = next.to_string();
    }

    fn save_request(&self) -> Vec<Request> {
        vec![Request::SavePrefs { lang: self.lang.clone(), text_scale: self.text_scale }]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comeca_em_inicio_com_valores_validos() {
        let c = Core::new("en", 150);
        assert_eq!(c.tab(), Tab::Home);
        assert_eq!((c.lang(), c.text_scale()), ("en", 150));
    }

    #[test]
    fn valores_invalidos_caem_no_padrao() {
        let c = Core::new("xx", 42);
        assert_eq!((c.lang(), c.text_scale()), ("pt_BR", 100));
    }

    #[test]
    fn abas_ciclam_e_zeram_o_foco() {
        let mut c = Core::new("pt_BR", 100);
        c.apply(Action::TabNext);
        assert_eq!(c.tab(), Tab::Settings);
        c.apply(Action::Down);
        assert_eq!(c.focus(), 1);
        c.apply(Action::TabPrev);
        assert_eq!((c.tab(), c.focus()), (Tab::Home, 0));
        c.apply(Action::TabPrev);
        assert_eq!(c.tab(), Tab::Power);
    }

    #[test]
    fn foco_fica_dentro_da_aba() {
        let mut c = Core::new("pt_BR", 100);
        c.apply(Action::Down);
        assert_eq!(c.focus(), 0, "Inicio nao tem item focavel");
        c.apply(Action::TabNext);
        for _ in 0..5 {
            c.apply(Action::Down);
        }
        assert_eq!(c.focus(), 1);
        c.apply(Action::Up);
        c.apply(Action::Up);
        assert_eq!(c.focus(), 0);
    }

    #[test]
    fn aceitar_idioma_troca_e_pede_gravacao() {
        let mut c = Core::new("pt_BR", 100);
        c.apply(Action::TabNext);
        let reqs = c.apply(Action::Accept);
        assert_eq!(c.lang(), "en");
        assert_eq!(reqs, vec![Request::SavePrefs { lang: "en".into(), text_scale: 100 }]);
    }

    #[test]
    fn escala_cicla_com_direita_e_esquerda() {
        let mut c = Core::new("pt_BR", 100);
        c.apply(Action::TabNext);
        c.apply(Action::Down);
        c.apply(Action::Right);
        assert_eq!(c.text_scale(), 125);
        c.apply(Action::Right);
        c.apply(Action::Right);
        assert_eq!(c.text_scale(), 100);
        c.apply(Action::Left);
        assert_eq!(c.text_scale(), 150);
    }

    #[test]
    fn desligar_so_emite_intencao() {
        let mut c = Core::new("pt_BR", 100);
        c.apply(Action::TabNext);
        c.apply(Action::TabNext);
        assert!(c.apply(Action::Accept) == vec![Request::PowerOff]);
    }

    #[test]
    fn voltar_leva_ao_inicio() {
        let mut c = Core::new("pt_BR", 100);
        c.apply(Action::TabNext);
        c.apply(Action::Down);
        c.apply(Action::Back);
        assert_eq!((c.tab(), c.focus()), (Tab::Home, 0));
    }

    #[test]
    fn codigos_do_slint_mapeiam_para_acoes() {
        assert_eq!(Action::from_code(4), Some(Action::Accept));
        assert_eq!(Action::from_code(8), Some(Action::Menu));
        assert_eq!(Action::from_code(9), None);
    }
}
