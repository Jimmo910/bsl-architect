#![forbid(unsafe_code)]
use bsla_core::{Settings, fs};

#[test]
fn lexer_keeps_unicode_17_at_both_identifier_boundaries() {
    let source = "꟝ А꟝ Ёж_1 Method2";
    let lexed = bsla_bsl::lex(source);
    assert_eq!(
        lexed
            .tokens
            .iter()
            .filter(|token| token.kind == bsla_bsl::TokenKind::Ident)
            .map(|token| token.text(source))
            .collect::<Vec<_>>(),
        ["А", "Ёж_1", "Method2"]
    );
    assert_eq!(
        lexed
            .errors
            .iter()
            .map(|error| (error.line, error.col, error.message.as_str()))
            .collect::<Vec<_>>(),
        [(1, 0, "Unknown BSL character"), (1, 3, "Unknown BSL character")]
    );
}

#[test]
fn unicode_17_identifiers_survive_model_and_extraction_without_new_letters()
-> Result<(), Box<dyn std::error::Error>> {
    let temp = tempfile::tempdir()?;
    fs::write_text(
        temp.path().join("P/src/Configuration/Configuration.mdo"),
        "<Configuration uuid=\"config\"><name>Конфигурация</name><commonModules>CommonModule.Обмен</commonModules></Configuration>",
    )?;
    let directory = temp.path().join("P/src/CommonModules/Обмен");
    fs::write_text(
        directory.join("Обмен.mdo"),
        "<CommonModule uuid=\"module\"><name>Обмен</name></CommonModule>",
    )?;
    for (source, names, errors) in [
        (
            "Процедура ꟝()\nКонецПроцедуры",
            vec![],
            vec!["Expected a method name", "Method end without a declaration"],
        ),
        (
            "Procedure ꟝()\nEndProcedure",
            vec![],
            vec!["Expected a method name", "Method end without a declaration"],
        ),
        (
            "#Область ꟝\nПроцедура Ёж_1()\nКонецПроцедуры\n#КонецОбласти",
            vec!["Ёж_1"],
            vec!["Expected a region name"],
        ),
        (
            "#Область А꟝\nПроцедура Ёж_1()\nКонецПроцедуры\n#КонецОбласти",
            vec!["Ёж_1"],
            vec![],
        ),
        (
            "#Область Public\nProcedure Method_1() Export\nEndProcedure\n#EndRegion",
            vec!["Method_1"],
            vec![],
        ),
    ] {
        fs::write_text(directory.join("Module.bsl"), source)?;
        let model = bsla_model::load(temp.path(), &Settings::default());
        assert_eq!(model.unparsed, []);
        let own = bsla_bsl::extract(temp.path(), &model, &Settings::default());
        assert_eq!(own.modules.len(), 1);
        assert_eq!(
            own.modules[0]
                .methods
                .iter()
                .map(|m| m.name.as_str())
                .collect::<Vec<_>>(),
            names
        );
        let lexed = bsla_bsl::lex(source);
        let syntax = bsla_bsl::parse_module(source, &lexed);
        assert_eq!(
            syntax
                .errors
                .iter()
                .map(|e| e.message.as_str())
                .collect::<Vec<_>>(),
            errors
        );
        if source.starts_with("#Область А꟝") {
            // The region name ends before the first invalid character.
            assert_eq!(own.modules[0].methods[0].regions, ["А"]);
        }
        if source.starts_with("#Область ꟝") {
            assert_eq!(own.modules[0].methods[0].regions, Vec::<String>::new());
        }
        assert_eq!(own.unparsed.is_empty(), errors.is_empty());
    }
    Ok(())
}
