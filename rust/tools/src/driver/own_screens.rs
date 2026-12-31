use super::loading::Loaded;
use crate::overrides::{Compiler, LoomCompiler, Origin, ScreenResolver};
use loom_compiler::{Trust, libraries::Libraries};
use std::{path::Path, rc::Rc};

impl Loaded {
    pub(super) fn take_changes(&mut self, folder: &Path, source: &str, libraries: &Libraries) {
        let id = self.file.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let prelude = self.setup.prelude.as_ref().map(|(_, text)| text.as_str());
        let compiler = LoomCompiler { libraries: libraries.clone(), ..LoomCompiler::default() };
        let mut resolver = ScreenResolver::new(Some(folder.to_owned()), prelude, None, false, compiler);
        resolver.grants_app_access = true;
        let (own, file) = (id.clone(), self.file.clone());
        resolver.baseline_source = Some(Rc::new(move |asked| (asked == own).then(|| file.clone())));
        if let Some(reason) = resolver.components_problem() {
            self.warnings.push(format!("components.loom is not used: {reason}"));
        }
        let (document, origin) = if resolver.folder.override_path(&id).is_some() {
            self.warnings.extend(resolver.change_refusal(&id, Some(&self.document)));
            resolver.resolve(&id, &self.document)
        } else if let Some(components) = resolver.user_components().filter(|_| resolver.change_refusal(&id, Some(&self.document)).is_none()) {
            let modules = resolver.baseline_modules(&id, Some(&self.file));
            resolver.checked(&folder.join("components.loom"), &self.document, || {
                let compiled = resolver.compiler.compile(source, Some(&components), Trust::App, true, modules.as_deref().map(|modules| modules as _), self.file.to_str());
                compiled.map_err(|failure| failure.message)
            })
        } else {
            return;
        };
        if let Origin::RejectedOverride(path, reason) = origin {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            self.warnings.push(format!("{id}: {name} is not used: {reason}"));
        }
        self.document = document;
    }
}
