//! Ponte de desenho: unica que importa slint. Desenha o estado do core e traduz eventos de tela
//! em intencoes. Nao faz I/O de sistema nem regra de negocio.

use crate::core::{Action, Core, Request};
use std::cell::RefCell;
use std::rc::Rc;

slint::include_modules!();

/// Roda a janela ate fechar. `renderer` e `auto|femtovg|software` (`auto` deixa o Slint escolher).
pub fn run(core: Core, renderer: &str, sink: impl FnMut(Request) + 'static) -> Result<(), slint::PlatformError> {
    if renderer != "auto" {
        slint::BackendSelector::new().renderer_name(renderer.to_string()).select()?;
    }
    let window = MainWindow::new()?;
    window.window().set_fullscreen(true);

    let core = Rc::new(RefCell::new(core));
    let sink = Rc::new(RefCell::new(sink));
    let applied_lang = Rc::new(RefCell::new(String::new()));

    draw(&window, &core.borrow(), &applied_lang);

    let weak = window.as_weak();
    {
        let core = core.clone();
        let sink = sink.clone();
        let applied_lang = applied_lang.clone();
        window.on_acao(move |code| {
            let Some(action) = Action::from_code(code) else { return };
            // O emprestimo do core termina aqui; o sink pode voltar a ler o estado.
            let requests = core.borrow_mut().apply(action);
            for req in requests {
                (sink.borrow_mut())(req);
            }
            if let Some(w) = weak.upgrade() {
                draw(&w, &core.borrow(), &applied_lang);
            }
        });
    }

    window.run()
}

/// Espelha o estado do core nas propriedades do Slint. Troca o idioma ao vivo quando muda.
fn draw(w: &MainWindow, core: &Core, applied_lang: &RefCell<String>) {
    w.set_aba(core.tab().index());
    w.set_foco(core.focus() as i32);
    w.set_idioma(core.lang().into());
    w.set_escala_pct(core.text_scale() as i32);
    w.global::<Theme>().set_escala(core.text_scale() as f32 / 100.0);
    if *applied_lang.borrow() != core.lang() {
        if let Err(e) = slint::select_bundled_translation(core.lang()) {
            eprintln!("luna: idioma {}: {e}", core.lang());
        }
        *applied_lang.borrow_mut() = core.lang().to_string();
    }
}
