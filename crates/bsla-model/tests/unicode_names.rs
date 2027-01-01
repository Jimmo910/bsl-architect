#![forbid(unsafe_code)]
use bsla_core::{Settings, fs};

#[test]
fn metadata_handler_identifiers_use_unicode_17_in_both_parts() -> Result<(), Box<dyn std::error::Error>> {
    let temp = tempfile::tempdir()?;
    fs::write_text(
        temp.path().join("P/src/Configuration/Configuration.mdo"),
        "<Configuration uuid=\"config\"><name>Конфигурация</name><eventSubscriptions>EventSubscription.Событие</eventSubscriptions></Configuration>",
    )?;
    let file = temp.path().join("P/src/EventSubscriptions/Событие/Событие.mdo");
    for (handler, valid) in [
        ("CommonModule.Обмен.Ёж_1", true),
        ("CommonModule.Module.Method2", true),
        ("CommonModule.꟝.Метод", false),
        ("CommonModule.А꟝.Метод", false),
        ("CommonModule.Обмен.꟝", false),
        ("CommonModule.Обмен.А꟝", false),
    ] {
        fs::write_text(
            &file,
            &format!(
                "<EventSubscription uuid=\"event\"><name>Событие</name><handler>{handler}</handler></EventSubscription>"
            ),
        )?;
        let model = bsla_model::load(temp.path(), &Settings::default());
        if valid {
            assert_eq!(model.unparsed, []);
            assert_eq!(model.metadata_refs.len(), 1);
            assert_eq!(model.metadata_refs[0].handler, handler);
        } else {
            assert_eq!(model.metadata_refs, []);
            assert_eq!(model.unparsed.len(), 1);
            assert_eq!(model.unparsed[0].line, Some(1));
            assert_eq!(
                model.unparsed[0].reason,
                "invalid method reference: expected CommonModule.Module.Method"
            );
        }
    }
    Ok(())
}
