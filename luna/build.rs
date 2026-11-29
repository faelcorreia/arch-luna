use slint_build::{CompilerConfiguration, DefaultTranslationContext};

fn main() {
    // Texts in ui/*.slint come out without component context: the .po matches by msgid (English text).
    let config = CompilerConfiguration::new()
        .with_bundled_translations("i18n")
        .with_default_translation_context(DefaultTranslationContext::None);
    // The stream hint is its own window (ui/hint.slint, item 53): compiled to OUT_DIR/hint.rs, included by
    // ui_bridge/mod.rs. app.slint is compiled last, so `slint::include_modules!` keeps reading its file.
    slint_build::compile_with_config("ui/hint.slint", config.clone()).expect("compilar ui/hint.slint");
    slint_build::compile_with_config("ui/app.slint", config).expect("compilar ui/app.slint");
}
