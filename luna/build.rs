use slint_build::{CompilerConfiguration, DefaultTranslationContext};

fn main() {
    // Textos em ui/*.slint saem sem contexto de componente: o .po casa pela msgid (texto em ingles).
    let config = CompilerConfiguration::new()
        .with_bundled_translations("i18n")
        .with_default_translation_context(DefaultTranslationContext::None);
    slint_build::compile_with_config("ui/app.slint", config).expect("compilar ui/app.slint");
}
