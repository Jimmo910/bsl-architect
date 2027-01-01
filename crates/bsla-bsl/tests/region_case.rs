#![forbid(unsafe_code)]

use bsla_bsl::{lex, parse_module};
use bsla_core::Visibility;

#[test]
fn mixed_case_directives_preserve_canonical_region_names_and_close_the_stack() {
    // Recognize each opening and closing directive regardless of case. Canonical names isolate directive
    // handling.
    for (opens, closes, region) in [
        (
            ["#Область", "#ОБЛАСТЬ", "#область", "#оБлАсТь"],
            ["#КонецОбласти", "#КОНЕЦОБЛАСТИ", "#конецобласти", "#кОнЕцОбЛаСтИ"],
            "ПрограммныйИнтерфейс",
        ),
        (
            ["#Region", "#REGION", "#region", "#rEgIoN"],
            ["#EndRegion", "#ENDREGION", "#endregion", "#eNdReGiOn"],
            "Public",
        ),
    ] {
        for open in opens {
            for close in closes {
                let text = format!(
                    "{open} {region} // хвост\nПроцедура Внутри() Экспорт\nКонецПроцедуры\n{close}\nПроцедура Снаружи()\nКонецПроцедуры"
                );
                let lexed = lex(&text);
                assert_eq!(lexed.errors, [], "{text}");
                let syntax = parse_module(&text, &lexed);
                assert_eq!(syntax.errors, [], "{text}");
                assert_eq!(syntax.methods.len(), 2);
                assert_eq!(syntax.methods[0].regions, [region], "{text}");
                assert_eq!(syntax.methods[0].visibility, Visibility::Public, "{text}");
                assert_eq!(syntax.methods[1].regions, Vec::<String>::new(), "{text}");
                assert_eq!(syntax.methods[1].visibility, Visibility::None, "{text}");
            }
        }
    }
}

#[test]
fn mixed_case_standard_names_use_fold_with_canonical_directives() {
    // Compare all six standard region names with name::fold. Canonical directives isolate name handling.
    for (region, visibility) in [
        ("pUbLiC", Visibility::Public),
        ("iNtErNaL", Visibility::Internal),
        ("pRiVaTe", Visibility::Private),
        ("пРоГрАмМнЫйИнТеРфЕйС", Visibility::Public),
        ("сЛуЖеБнЫйПрОгРаМмНыЙиНтЕрФеЙс", Visibility::Internal),
        ("сЛуЖеБнЫеПрОцЕдУрЫиФуНкЦиИ", Visibility::Private),
        ("Обработчики", Visibility::Other),
    ] {
        let text = format!("#Область {region}\nПроцедура Метод()\nКонецПроцедуры\n#КонецОбласти");
        let lexed = lex(&text);
        assert_eq!(lexed.errors, [], "{text}");
        let syntax = parse_module(&text, &lexed);
        assert_eq!(syntax.errors, [], "{text}");
        assert_eq!(syntax.methods.len(), 1);
        assert_eq!(syntax.methods[0].regions, [region], "{text}");
        assert_eq!(syntax.methods[0].visibility, visibility, "{text}");
    }
}
