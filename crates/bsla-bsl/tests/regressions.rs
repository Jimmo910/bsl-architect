#![forbid(unsafe_code)]

use bsla_bsl::{lex, parse_module};
use bsla_core::Visibility;

#[test]
fn declaration_addresses_keep_multiline_header_and_compilation_branch_numbers() {
    // Branch indices start at zero. The key is the physical line of the closing directive.
    let text = "#Если Сервер Тогда\nПроцедура Метод(\n Знач Параметр = Истина) Экспорт\nКонецПроцедуры\n#Иначе\nПроцедура Метод()\nКонецПроцедуры\n#КонецЕсли";
    let syntax = parse_module(text, &lex(text));
    assert_eq!(syntax.errors, []);
    assert_eq!(syntax.methods.len(), 2);
    assert_eq!(
        (syntax.methods[0].name_line, syntax.methods[0].header_end_line),
        (2, 3)
    );
    assert_eq!(
        (syntax.methods[1].name_line, syntax.methods[1].header_end_line),
        (6, 6)
    );
    assert_eq!(syntax.methods[0].compilation_branches, [(8, 0)].into());
    assert_eq!(syntax.methods[1].compilation_branches, [(8, 1)].into());
    let plain = "Процедура Метод()\nКонецПроцедуры";
    assert_eq!(
        parse_module(plain, &lex(plain)).methods[0].compilation_branches,
        Default::default()
    );
}

#[test]
fn mixed_case_region_directives_and_standard_names_keep_outermost_visibility() {
    // Directive and name case leave the stack unchanged. The first standard region takes precedence.
    for open in ["#Region", "#REGION", "#region"] {
        for close in ["#EndRegion", "#ENDREGION", "#endregion", "#eNdReGiOn"] {
            for (region, expected) in [
                ("pUbLiC", Visibility::Public),
                ("iNtErNaL", Visibility::Internal),
                ("pRiVaTe", Visibility::Private),
                ("пРоГрАмМнЫйИнТеРфЕйС", Visibility::Public),
                ("сЛуЖеБнЫйПрОгРаМмНыЙиНтЕрФеЙс", Visibility::Internal),
                ("сЛуЖеБнЫеПрОцЕдУрЫиФуНкЦиИ", Visibility::Private),
                ("Обработчики", Visibility::Other),
            ] {
                let nested = if expected == Visibility::Other {
                    "Вложенная"
                } else {
                    "Private"
                };
                let text = format!(
                    "{open} {region} // хвост\n{open} {nested}\nProcedure First() Export\nEndProcedure\n{close}\n{close}\nProcedure Outside()\nEndProcedure"
                );
                let lexed = lex(&text);
                assert_eq!(lexed.errors, [], "{text}");
                let syntax = parse_module(&text, &lexed);
                assert_eq!(syntax.errors, [], "{text}");
                assert_eq!(syntax.methods.len(), 2);
                assert_eq!(syntax.methods[0].regions, [region, nested]);
                assert_eq!(syntax.methods[0].visibility, expected, "{text}");
                assert_eq!(syntax.methods[1].regions, Vec::<String>::new());
                assert_eq!(syntax.methods[1].visibility, Visibility::None);
            }
        }
    }
}
