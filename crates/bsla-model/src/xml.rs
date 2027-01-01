//! Stream relevant EDT fields without building a DOM.

use std::collections::BTreeMap;

use bsla_core::{UnparsedFile, fs, pos::LineIndex};
use quick_xml::{NsReader, events::Event, name::ResolveResult};

#[derive(Default, Debug)]
pub(crate) struct Definition {
    pub kind: String,
    pub uuid: String,
    pub fields: BTreeMap<String, String>,
    pub attributes: Vec<String>,
    pub context_names: Vec<String>,
    pub predefined_names: Vec<String>,
    pub children: Vec<(String, Definition)>,
    pub references: Vec<(String, String)>,
    pub handlers: Vec<(u32, String)>,
    pub content: Vec<(u32, String)>,
}

struct Frame {
    tag: String,
    significant: bool,
    uuid: String,
    belonging: Option<String>,
    text: String,
    line: u32,
}

fn collection_spec(tag: &str) -> Option<(&'static str, &'static str)> {
    Some(match tag {
        "accountingRegisters" => ("AccountingRegisters", "AccountingRegister"),
        "accumulationRegisters" => ("AccumulationRegisters", "AccumulationRegister"),
        "businessProcesses" => ("BusinessProcesses", "BusinessProcess"),
        "calculationRegisters" => ("CalculationRegisters", "CalculationRegister"),
        "catalogs" => ("Catalogs", "Catalog"),
        "chartsOfAccounts" => ("ChartsOfAccounts", "ChartOfAccounts"),
        "chartsOfCalculationTypes" => ("ChartsOfCalculationTypes", "ChartOfCalculationTypes"),
        "chartsOfCharacteristicTypes" => ("ChartsOfCharacteristicTypes", "ChartOfCharacteristicTypes"),
        "commandGroups" => ("CommandGroups", "CommandGroup"),
        "commonAttributes" => ("CommonAttributes", "CommonAttribute"),
        "commonCommands" => ("CommonCommands", "CommonCommand"),
        "commonForms" => ("CommonForms", "CommonForm"),
        "commonModules" => ("CommonModules", "CommonModule"),
        "commonPictures" => ("CommonPictures", "CommonPicture"),
        "commonTemplates" => ("CommonTemplates", "CommonTemplate"),
        "constants" => ("Constants", "Constant"),
        "dataProcessors" => ("DataProcessors", "DataProcessor"),
        "definedTypes" => ("DefinedTypes", "DefinedType"),
        "documentJournals" => ("DocumentJournals", "DocumentJournal"),
        "documents" => ("Documents", "Document"),
        "enums" => ("Enums", "Enum"),
        "eventSubscriptions" => ("EventSubscriptions", "EventSubscription"),
        "exchangePlans" => ("ExchangePlans", "ExchangePlan"),
        "externalDataSources" => ("ExternalDataSources", "ExternalDataSource"),
        "filterCriteria" => ("FilterCriteria", "FilterCriterion"),
        "functionalOptions" => ("FunctionalOptions", "FunctionalOption"),
        "functionalOptionsParameters" => ("FunctionalOptionsParameters", "FunctionalOptionsParameter"),
        "httpServices" => ("HTTPServices", "HTTPService"),
        "interfaces" => ("Interfaces", "Interface"),
        "integrationServices" => ("IntegrationServices", "IntegrationService"),
        "informationRegisters" => ("InformationRegisters", "InformationRegister"),
        "languages" => ("Languages", "Language"),
        "reports" => ("Reports", "Report"),
        "roles" => ("Roles", "Role"),
        "scheduledJobs" => ("ScheduledJobs", "ScheduledJob"),
        "sequences" => ("Sequences", "Sequence"),
        "sessionParameters" => ("SessionParameters", "SessionParameter"),
        "settingsStorages" => ("SettingsStorages", "SettingsStorage"),
        "styleItems" => ("StyleItems", "StyleItem"),
        "styles" => ("Styles", "Style"),
        "subsystems" => ("Subsystems", "Subsystem"),
        "tasks" => ("Tasks", "Task"),
        "webServices" => ("WebServices", "WebService"),
        "wsReferences" => ("WSReferences", "WSReference"),
        "xDTOPackages" => ("XDTOPackages", "XDTOPackage"),
        _ => return None,
    })
}

pub(crate) fn collection(tag: &str) -> Option<&'static str> {
    collection_spec(tag).map(|(directory, _)| directory)
}

pub(crate) fn collection_kind(tag: &str) -> Option<&'static str> {
    collection_spec(tag).map(|(_, kind)| kind)
}

fn edt_namespace(namespace: ResolveResult<'_>) -> bool {
    match namespace {
        ResolveResult::Unbound => true,
        ResolveResult::Bound(namespace) => matches!(
            namespace.as_ref(),
            b"http://g5.1c.ru/v8/dt/metadata/mdclass" | b"http://g5.1c.ru/v8/dt/form"
        ),
        ResolveResult::Unknown(_) => false,
    }
}

pub(crate) fn parse(text: &str, file: &str) -> Result<Definition, UnparsedFile> {
    let mut reader = NsReader::from_str(text);
    reader.config_mut().check_comments = true;
    let lines = LineIndex::new(text);
    let mut frames: Vec<Frame> = Vec::new();
    let mut result = Definition::default();
    let mut roots = 0;
    let mut failure = None;
    loop {
        let offset = reader.buffer_position() as usize;
        let line = lines.position(offset).map_or(1, |position| position.0);
        let (namespace, event) = match reader.read_resolved_event() {
            Ok(event) => event,
            Err(_) => {
                failure = Some("invalid XML".to_string());
                break;
            }
        };
        let empty = matches!(&event, Event::Empty(_));
        match event {
            Event::Start(start) | Event::Empty(start) => {
                let tag = String::from_utf8_lossy(start.local_name().as_ref()).into_owned();
                let significant =
                    edt_namespace(namespace) && frames.last().is_none_or(|parent| parent.significant);
                let mut frame = Frame {
                    significant,
                    tag,
                    uuid: String::new(),
                    belonging: None,
                    text: String::new(),
                    line,
                };
                for attribute in start.attributes() {
                    let Ok(attribute) = attribute else {
                        failure = Some("invalid XML attribute".into());
                        break;
                    };
                    let Ok(value) = attribute.normalized_value(quick_xml::XmlVersion::Implicit1_0) else {
                        failure = Some("invalid XML attribute value".into());
                        break;
                    };
                    let (namespace, key) = reader.resolver().resolve_attribute(attribute.key);
                    if !significant || !edt_namespace(namespace) {
                        continue;
                    }
                    match key.as_ref() {
                        b"uuid" => frame.uuid = value.into_owned(),
                        b"objectBelonging" => frame.belonging = Some(value.into_owned()),
                        _ => {}
                    }
                }
                if frames.is_empty() {
                    roots += 1;
                    if significant {
                        result.kind.clone_from(&frame.tag);
                    }
                    result.uuid.clone_from(&frame.uuid);
                    if let Some(value) = &frame.belonging {
                        result.fields.insert("objectBelonging".into(), value.clone());
                    }
                }
                frames.push(frame);
                if empty {
                    finish(&mut frames, &mut result);
                }
            }
            Event::End(_) => finish(&mut frames, &mut result),
            Event::Text(value) => match value.decode() {
                Ok(value) => {
                    if let Some(frame) = frames.last_mut() {
                        frame.text.push_str(&value);
                    } else if !value.trim().is_empty() {
                        failure = Some("text outside the XML root element".into());
                    }
                }
                Err(_) => failure = Some("invalid XML text".into()),
            },
            Event::CData(value) => match value.decode() {
                Ok(value) => {
                    if let Some(frame) = frames.last_mut() {
                        frame.text.push_str(&value);
                    }
                }
                Err(_) => failure = Some("invalid CDATA text".into()),
            },
            Event::GeneralRef(value) => {
                let reference = format!("&{};", String::from_utf8_lossy(value.as_ref()));
                match quick_xml::escape::unescape(&reference) {
                    Ok(value) => {
                        if let Some(frame) = frames.last_mut() {
                            frame.text.push_str(&value);
                        }
                    }
                    Err(_) => failure = Some("unknown XML entity".into()),
                }
            }
            Event::DocType(_) => failure = Some("DTDs are not supported in metadata".into()),
            Event::Eof => break,
            _ => {}
        }
        if failure.is_some() {
            break;
        }
    }
    if failure.is_none() && (roots != 1 || !frames.is_empty()) {
        failure = Some("missing or unclosed XML root element".into());
    }
    if failure.is_none()
        && result.kind != "Form"
        && (result.uuid.is_empty() || result.fields.get("name").is_none_or(|name| name.is_empty()))
    {
        failure = Some("missing object name or UUID".into());
    }
    if failure.is_none()
        && result.kind == "CommonModule"
        && result
            .fields
            .get("returnValuesReuse")
            .is_some_and(|value| !matches!(value.as_str(), "DontUse" | "DuringRequest" | "DuringSession"))
    {
        failure = Some("invalid returnValuesReuse value".into());
    }
    match failure {
        Some(reason) => Err(UnparsedFile {
            file: file.into(),
            line: lines
                .position(reader.buffer_position() as usize)
                .map(|position| position.0),
            reason,
        }),
        None => Ok(result),
    }
}

fn finish(frames: &mut Vec<Frame>, result: &mut Definition) {
    let Some(frame) = frames.pop() else { return };
    if !frame.significant {
        return;
    }
    let text = frame.text.trim().to_string();
    if frames.len() == 1 {
        if result.kind == "Subsystem" && frame.tag == "content" {
            result.content.push((frame.line, text.clone()));
        }
        if collection(&frame.tag).is_some() && frame.uuid.is_empty() {
            if !text.is_empty() {
                result.references.push((frame.tag.clone(), text.clone()));
            }
        } else {
            result.fields.insert(frame.tag.clone(), text.clone());
        }
    }
    let depth = frames.len();
    if frame.tag == "name" {
        if frames.iter().any(|f| f.tag == "predefined") && frames.last().is_some_and(|f| f.tag == "items") {
            result.predefined_names.push(text.clone());
        }
        if depth == 2
            && frames.last().is_some_and(|f| {
                matches!(
                    f.tag.as_str(),
                    "attributes"
                        | "tabularSections"
                        | "standardAttributes"
                        | "dimensions"
                        | "resources"
                        | "accountingFlags"
                        | "extDimensionAccountingFlags"
                )
            })
        {
            result.context_names.push(text.clone());
        }
    }
    let in_tabular_section = depth == 3 && frames[1].tag == "tabularSections";
    if let Some(parent) = frames.last_mut() {
        if matches!(
            parent.tag.as_str(),
            "attributes" | "tabularSections" | "standardAttributes"
        ) && frame.tag == "name"
            && (depth == 2 || (in_tabular_section && parent.tag == "attributes"))
        {
            result.attributes.push(text.clone());
        }
        if depth == 2 && frame.tag == "name" {
            // Move the embedded object's name into its own frame.
            parent.text = text.clone();
        }
        if depth == 2 && frame.tag == "objectBelonging" {
            parent.belonging = Some(text.clone());
        }
    }
    if frames.len() == 1
        && (matches!(frame.tag.as_str(), "forms" | "commands")
            || (!frame.uuid.is_empty() && collection(&frame.tag).is_some()))
    {
        let mut child = Definition {
            uuid: frame.uuid,
            ..Definition::default()
        };
        child.fields.insert("name".into(), text.clone());
        if let Some(belonging) = frame.belonging {
            child.fields.insert("objectBelonging".into(), belonging);
        }
        result.children.push((frame.tag.clone(), child));
    }
    if matches!(frame.tag.as_str(), "handler" | "methodName" | "procedureName") && frames.len() == 1 {
        result.handlers.push((frame.line, text));
    }
}

pub(crate) fn is_configurator_xml(path: &std::path::Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("xml"))
}

pub(crate) fn read(root: &std::path::Path, path: &std::path::Path) -> Result<Definition, UnparsedFile> {
    let file = fs::rel_path(root, path);
    let text = fs::read_text(path).map_err(|_| UnparsedFile {
        file: file.clone(),
        line: None,
        reason: "could not read metadata as UTF-8".into(),
    })?;
    if is_configurator_xml(path) {
        crate::subsystem_xml::parse(&text, &file)
    } else {
        parse(&text, &file)
    }
}
