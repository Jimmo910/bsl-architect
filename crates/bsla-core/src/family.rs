//! Module families use context suffixes for common modules and owners for other modules.
use crate::{Module, ModuleKind, name};

const SUFFIXES: &[&str] = &[
    "КлиентСервер",
    "ВызовСервера",
    "ПовтИсп",
    "Переопределяемый",
    "Клиент",
    "Сервер",
    "Глобальный",
    "ПолныеПрава",
    "Служебный",
    "ClientServer",
    "ServerCall",
    "Cached",
    "Overridable",
    "Client",
    "Server",
    "Global",
    "FullAccess",
    "Internal",
];

/// Strip repeated context suffixes while retaining spelling and a nonempty stem.
pub fn stem(value: &str) -> &str {
    let mut stem = value;
    loop {
        let suffix = SUFFIXES.iter().find(|suffix| {
            let count = stem.chars().count().saturating_sub(suffix.chars().count());
            stem.chars().count() >= suffix.chars().count()
                && name::eq(&stem.chars().skip(count).collect::<String>(), suffix)
        });
        let Some(suffix) = suffix else { return stem };
        let count = stem.chars().count() - suffix.chars().count();
        if count == 0 {
            return stem;
        }
        let end = stem
            .char_indices()
            .nth(count)
            .map_or(stem.len(), |(offset, _)| offset);
        stem = &stem[..end];
    }
}

/// Use the common module name stem or the owning object as the family.
pub fn of(module: &Module) -> &str {
    if module.kind == ModuleKind::CommonModule {
        stem(&module.name)
    } else {
        &module.owner
    }
}

/// Module stem for determining library membership.
///
/// Start with the family stem or the object name without its kind. Strip the
/// extension prefix case-insensitively only when a nonempty stem remains.
pub fn library_stem<'a>(module: &'a Module, prefix: Option<&str>) -> &'a str {
    let base = if module.kind == ModuleKind::CommonModule {
        stem(&module.name)
    } else {
        module
            .owner
            .split_once('.')
            .map_or(module.owner.as_str(), |(_, object)| object)
    };
    let Some(prefix) = prefix.filter(|prefix| !prefix.is_empty()) else {
        return base;
    };
    let count = prefix.chars().count();
    let Some((end, _)) = base.char_indices().nth(count) else {
        return base;
    };
    if name::eq(&base[..end], prefix) {
        &base[end..]
    } else {
        base
    }
}

/// Match the owner stem case-insensitively at the start of the member stem.
/// The next character in the original must be uppercase, "_" or absent.
fn extends_at_word_boundary(member: &str, owner: &str) -> bool {
    let wanted = name::fold(owner);
    let mut folded = String::new();
    let mut letters = member.chars();
    while folded.len() < wanted.len() {
        let Some(letter) = letters.next() else {
            return false;
        };
        folded.push_str(&name::fold(&letter.to_string()));
    }
    folded == wanted
        && letters
            .next()
            .is_none_or(|next| next == '_' || name::is_uppercase(next))
}

/// Check whether `member` belongs to the library of overridable module `owner`.
///
/// Accept the same family or an owner stem ending at a word boundary in `member`.
/// Use each project's `name_prefix` regardless of ownership or role.
pub fn library_member(
    member: &Module,
    owner: &Module,
    member_prefix: Option<&str>,
    owner_prefix: Option<&str>,
) -> bool {
    name::eq(of(member), of(owner))
        || extends_at_word_boundary(
            library_stem(member, member_prefix),
            library_stem(owner, owner_prefix),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_suffix_repeats_case_insensitively_without_emptying_name() {
        // Keep expected suffixes independent of the implementation table.
        for suffix in [
            "КлиентСервер",
            "ВызовСервера",
            "ПовтИсп",
            "Переопределяемый",
            "Клиент",
            "Сервер",
            "Глобальный",
            "ПолныеПрава",
            "Служебный",
            "ClientServer",
            "ServerCall",
            "Cached",
            "Overridable",
            "Client",
            "Server",
            "Global",
            "FullAccess",
            "Internal",
        ] {
            assert_eq!(stem(&format!("Основа{suffix}")), "Основа");
            assert_eq!(stem(&format!("Основа{}", suffix.to_uppercase())), "Основа");
            assert_eq!(stem(suffix), suffix);
        }
        for (input, expected) in [
            ("ХСлужебныйКлиент", "Х"),
            ("ХКлиентПовтИсп", "Х"),
            ("XInternalClientCached", "X"),
            ("СерверКлиент", "Сервер"),
            ("ClientServer", "ClientServer"),
            ("ПадьЛуг_Заплаты", "ПадьЛуг_Заплаты"),
            ("", ""),
        ] {
            assert_eq!(stem(input), expected);
        }
    }

    #[test]
    fn non_common_modules_share_owner_even_with_context_suffix() {
        for kind in [
            ModuleKind::ManagerModule,
            ModuleKind::ObjectModule,
            ModuleKind::FormModule,
        ] {
            assert_eq!(
                of(&Module {
                    kind,
                    owner: "Document.ЗаказКлиент".into(),
                    name: "ФормаСервер".into(),
                    ..Default::default()
                }),
                "Document.ЗаказКлиент"
            );
        }
        assert_eq!(
            of(&Module {
                kind: ModuleKind::CommonModule,
                name: "XClientServer".into(),
                ..Default::default()
            }),
            "X"
        );
    }

    fn common(name: &str) -> Module {
        Module {
            kind: ModuleKind::CommonModule,
            name: name.into(),
            ..Default::default()
        }
    }

    fn owned(kind: ModuleKind, owner: &str) -> Module {
        Module {
            kind,
            owner: owner.into(),
            ..Default::default()
        }
    }

    #[test]
    fn library_stem_drops_project_prefix_only_from_longer_base() {
        // Use the family stem or the owner suffix after the first dot.
        // Strip the project prefix case-insensitively and keep a nonempty stem.
        for (module, prefix, expected) in [
            (
                common("ПадьЛуг_ЛотКлиентПереопределяемый"),
                Some("ПадьЛуг_"),
                "Лот",
            ),
            (common("ПАДЬЛУГ_ЛотСписок"), Some("ПадьЛуг_"), "ЛотСписок"),
            (common("ПадьЛуг_"), Some("ПадьЛуг_"), "ПадьЛуг_"),
            (common("Обмен"), Some("Обмен"), "Обмен"),
            (common("Обмен"), Some(""), "Обмен"),
            (common("ПадьЛуг_Обмен"), None, "ПадьЛуг_Обмен"),
            (common("ОбменСервер"), Some("ПадьЛуг_"), "Обмен"),
            (
                owned(ModuleKind::FormModule, "DataProcessor.ПадьЛуг_Лот"),
                Some("ПадьЛуг_"),
                "Лот",
            ),
            (
                owned(ModuleKind::ManagerModule, "Document.ЗаказКлиент"),
                None,
                "ЗаказКлиент",
            ),
            (
                owned(ModuleKind::ObjectModule, "Configuration"),
                None,
                "Configuration",
            ),
        ] {
            assert_eq!(library_stem(&module, prefix), expected, "{module:?}");
        }
    }

    #[test]
    fn library_member_follows_family_or_word_boundary_of_stem() {
        let overridable = common("ПадьЛуг_ПечораПереопределяемый");
        let prefix = Some("ПадьЛуг_");
        for (member, expected) in [
            // Same family.
            (common("ПадьЛуг_ПечораКлиент"), true),
            // An uppercase letter continues the owner stem.
            (
                owned(
                    ModuleKind::ManagerModule,
                    "DataProcessor.ПадьЛуг_ПечораПробныйДокументик",
                ),
                true,
            ),
            (common("ПадьЛуг_ПечораЯрлыковИНаклеекНаСервере"), true),
            (common("ПадьЛуг_Печора_Часть"), true),
            (common("ПАДЬЛУГ_ПЕЧОРА"), true),
            // Compare prefixes case-insensitively across families.
            (common("ПадьЛуг_ПЕЧОРАЯрлычков"), true),
            (common("ПадьЛуг_печораЯрлычков"), true),
            (common("ПадьЛуг_ПЕЧОРАный"), false),
            // Lowercase letters, digits and unrelated prefixes do not qualify.
            (common("ПадьЛуг_Печорный"), false),
            (common("ПадьЛуг_Печора2"), false),
            (common("ПадьЛуг_ОтПечоры"), false),
            (common("ПадьЛуг_Пе"), false),
            (common("Печора"), true),
        ] {
            assert_eq!(
                library_member(&member, &overridable, prefix, prefix),
                expected,
                "{member:?}"
            );
        }
        let latin = common("OrderOverridable");
        assert!(library_member(&common("OrderPrint"), &latin, None, None));
        assert!(!library_member(&common("Orders"), &latin, None, None));
        // Each module uses its own project prefix.
        assert!(library_member(&common("Печора"), &overridable, None, prefix));
        assert!(!library_member(&common("Печора"), &overridable, None, None));
    }
}
