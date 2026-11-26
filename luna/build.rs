use slint_build::{CompilerConfiguration, DefaultTranslationContext};

fn main() {
    // Texts in ui/*.slint come out without component context: the .po matches by msgid (English text).
    let config = CompilerConfiguration::new()
        .with_bundled_translations("i18n")
        .with_default_translation_context(DefaultTranslationContext::None);
    slint_build::compile_with_config("ui/app.slint", config).expect("compilar ui/app.slint");
}
