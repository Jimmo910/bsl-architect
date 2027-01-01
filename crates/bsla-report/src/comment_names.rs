use bsla_core::label::LabelContext;
use bsla_core::{ModuleKey, ProjectRole, Report};

pub(super) struct Names<'a> {
    report: &'a Report,
    labels: LabelContext,
}

impl<'a> Names<'a> {
    pub(super) fn new(report: &'a Report) -> Self {
        Self {
            report,
            labels: LabelContext::new(&report.head, report.base.as_ref()),
        }
    }

    pub(super) fn is_test(&self, key: &ModuleKey) -> bool {
        if let Some(module) = std::iter::once(&self.report.head)
            .chain(self.report.base.iter())
            .flat_map(|s| &s.modules)
            .find(|m| &m.key == key)
        {
            return module.role == ProjectRole::Test;
        }
        let project = key.0.split_once(':').map_or("", |(p, _)| p);
        std::iter::once(&self.report.head)
            .chain(self.report.base.iter())
            .flat_map(|s| &s.projects)
            .any(|p| p.name == project && p.role == ProjectRole::Test)
    }

    pub(super) fn label(&self, key: &ModuleKey) -> String {
        self.labels.module(key)
    }

    pub(super) fn code(&self, key: &ModuleKey) -> String {
        super::code(&self.label(key))
    }
}
