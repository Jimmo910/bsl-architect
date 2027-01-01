//! Read subsystem metadata in Designer XML format.
use crate::xml::Definition;
use bsla_core::{UnparsedFile, pos::LineIndex};
use quick_xml::{NsReader, events::Event, name::ResolveResult};

pub(crate) fn parse(text: &str, file: &str) -> Result<Definition, UnparsedFile> {
    let mut reader = NsReader::from_str(text);
    reader.config_mut().check_comments = true;
    let lines = LineIndex::new(text);
    let mut stack: Vec<(String, String, u32)> = Vec::new();
    let mut result = Definition::default();
    let mut roots = 0;
    let mut subsystems = 0;
    let failure = |reason: &str, offset: u64| UnparsedFile {
        file: file.into(),
        line: lines.position(offset as usize).map(|p| p.0),
        reason: reason.into(),
    };
    loop {
        let offset = reader.buffer_position();
        let (namespace, event) = reader
            .read_resolved_event()
            .map_err(|_| failure("invalid subsystem XML", offset))?;
        let empty = matches!(event, Event::Empty(_));
        match event {
            Event::Start(start) | Event::Empty(start) => {
                if stack.is_empty() {
                    roots += 1;
                }
                let local = start.local_name();
                let valid_namespace = match namespace {
                    ResolveResult::Unbound => true,
                    ResolveResult::Bound(ns) => {
                        ns.as_ref() == b"http://v8.1c.ru/8.3/MDClasses"
                            || (local.as_ref() == b"Item"
                                && ns.as_ref() == b"http://v8.1c.ru/8.3/xcf/readable")
                    }
                    ResolveResult::Unknown(_) => false,
                };
                // An empty tag preserves nesting while skipping an entire unrelated branch.
                let tag = if valid_namespace && stack.iter().all(|frame| !frame.0.is_empty()) {
                    String::from_utf8_lossy(local.as_ref()).into_owned()
                } else {
                    String::new()
                };
                if stack.len() == 1 && stack[0].0 == "MetaDataObject" && tag == "Subsystem" {
                    subsystems += 1;
                    result.kind = tag.clone();
                    for attr in start.attributes() {
                        let attr = attr.map_err(|_| failure("invalid subsystem attribute", offset))?;
                        if attr.key.as_ref() == b"uuid" {
                            result.uuid = attr
                                .normalized_value(quick_xml::XmlVersion::Implicit1_0)
                                .map_err(|_| failure("invalid subsystem UUID", offset))?
                                .into_owned();
                        }
                    }
                }
                stack.push((
                    tag,
                    String::new(),
                    lines.position(offset as usize).map_or(1, |p| p.0),
                ));
                if empty {
                    finish(&mut stack, &mut result);
                }
            }
            Event::End(_) => finish(&mut stack, &mut result),
            Event::Text(value) => {
                let value = value
                    .decode()
                    .map_err(|_| failure("invalid subsystem text", offset))?;
                let value =
                    quick_xml::escape::unescape(&value).map_err(|_| failure("invalid XML entity", offset))?;
                if let Some(frame) = stack.last_mut() {
                    frame.1.push_str(&value);
                } else if !value.trim().is_empty() {
                    return Err(failure("text outside the XML root element", offset));
                }
            }
            Event::CData(value) => {
                let value = value
                    .decode()
                    .map_err(|_| failure("invalid subsystem text", offset))?;
                if let Some(frame) = stack.last_mut() {
                    frame.1.push_str(&value);
                }
            }
            Event::GeneralRef(value) => {
                let reference = format!("&{};", String::from_utf8_lossy(value.as_ref()));
                let value = quick_xml::escape::unescape(&reference)
                    .map_err(|_| failure("unknown XML entity", offset))?;
                if let Some(frame) = stack.last_mut() {
                    frame.1.push_str(&value);
                }
            }
            Event::DocType(_) => return Err(failure("DTDs are not supported in metadata", offset)),
            Event::Eof => break,
            _ => {}
        }
    }
    if roots != 1
        || subsystems != 1
        || !stack.is_empty()
        || result.kind != "Subsystem"
        || result.uuid.is_empty()
        || result.fields.get("name").is_none_or(String::is_empty)
    {
        return Err(failure(
            "missing subsystem name or UUID, or malformed XML",
            reader.buffer_position(),
        ));
    }
    Ok(result)
}

fn finish(stack: &mut Vec<(String, String, u32)>, result: &mut Definition) {
    let Some((tag, text, line)) = stack.pop() else {
        return;
    };
    let text = text.trim();
    let path: Vec<_> = stack.iter().map(|f| f.0.as_str()).collect();
    if path == ["MetaDataObject", "Subsystem", "Properties"] {
        let field = match tag.as_str() {
            "Name" => Some("name"),
            "IncludeInCommandInterface" => Some("includeInCommandInterface"),
            "ObjectBelonging" => Some("objectBelonging"),
            _ => None,
        };
        if let Some(field) = field {
            result.fields.insert(field.into(), text.into());
        }
    } else if path == ["MetaDataObject", "Subsystem", "Properties", "Content"]
        && tag == "Item"
        && !text.is_empty()
    {
        result.content.push((line, text.into()));
    } else if path == ["MetaDataObject", "Subsystem", "ChildObjects"]
        && tag == "Subsystem"
        && !text.is_empty()
    {
        result.references.push((
            "subsystems".into(),
            if text.starts_with("Subsystem.") {
                text.into()
            } else {
                format!("Subsystem.{text}")
            },
        ));
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    #[test]
    fn invalid_xml_missing_uuid_and_empty_name_are_input_errors() {
        for source in [
            "<MetaDataObject><Subsystem>",
            "<MetaDataObject><Subsystem><Properties><Name>Лист</Name></Properties></Subsystem></MetaDataObject>",
            "<MetaDataObject><Subsystem uuid=\"1\"><Properties><Name/></Properties></Subsystem></MetaDataObject>",
        ] {
            let error = parse(source, "Подсистема.xml").unwrap_err();
            assert_eq!(error.file, "Подсистема.xml");
            assert!(
                error.reason.contains("XML") || error.reason.contains("UUID"),
                "{}",
                error.reason
            );
        }
    }

    #[test]
    fn foreign_namespaces_do_not_override_metadata_or_content() {
        let source = r#"<md:MetaDataObject xmlns:md="http://v8.1c.ru/8.3/MDClasses" xmlns:ext="urn:foreign" xmlns:xr="http://v8.1c.ru/8.3/xcf/readable"><md:Subsystem uuid="real"><md:Properties><md:Name>Обмен</md:Name><ext:Name>Другое</ext:Name><md:Content><xr:Item>CommonModule.Первый</xr:Item><ext:Item>CommonModule.Чужой</ext:Item></md:Content><ext:Content><md:Item>CommonModule.ТожеЧужой</md:Item></ext:Content></md:Properties><md:ChildObjects><ext:Subsystem>Чужая</ext:Subsystem></md:ChildObjects></md:Subsystem></md:MetaDataObject>"#;
        let value = parse(source, "Обмен.xml").unwrap();
        assert_eq!(value.fields["name"], "Обмен");
        assert_eq!(value.content, [(1, "CommonModule.Первый".into())]);
        assert_eq!(value.references, []);
    }

    #[test]
    fn content_and_child_subsystems_preserve_metadata_uuid() {
        let source = r#"<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses"><Subsystem uuid="same-uuid"><Properties><Name>Лист&amp;Обмен</Name><ObjectBelonging>Adopted</ObjectBelonging><Content><Item>CommonModule.Первый</Item></Content></Properties><ChildObjects><Subsystem>Subsystem.Дочерняя</Subsystem></ChildObjects></Subsystem></MetaDataObject>"#;
        let value = parse(source, "Подсистема.xml").unwrap();
        assert_eq!(value.uuid, "same-uuid");
        assert_eq!(value.fields["name"], "Лист&Обмен");
        assert_eq!(value.fields["objectBelonging"], "Adopted");
        assert_eq!(value.content, [(1, "CommonModule.Первый".into())]);
        assert_eq!(
            value.references,
            [("subsystems".into(), "Subsystem.Дочерняя".into())]
        );
    }
}
