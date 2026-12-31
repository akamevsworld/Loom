//! The Loom compiler as the `Compiler` of the screen resolver: compile errors, the library access check
//! and the state names of a document.

use super::{
    compile_cache::{Failure, Modules},
    module_overrides::Compiler,
};
use loom_compiler::{Document, Options, Prelude, Trust, libraries::Libraries};
use super::checks::{LibraryCheck, ScreenContract, Sensitivity, sensitive_functions};
use std::collections::BTreeMap;

/// `LoomCompilation.document` over `loom_compiler::compile`, with the standard libraries.
pub struct LoomCompiler {
    pub libraries: Libraries,
    /// The functions a screen change may not call (the compiler keeps no such mark).
    pub sensitive: BTreeMap<String, Sensitivity>,
}

impl LoomCompiler {
    pub fn refusing_sensitive(mut libraries: Libraries) -> Self {
        let sensitive = sensitive_functions(&libraries);
        for mut library in libraries.all().cloned().collect::<Vec<_>>() {
            for function in &mut library.functions {
                function.refusal = sensitive.get(&function.name).map(|kind| kind.refusal(&function.name));
            }
            libraries.declare(library);
        }
        Self { libraries, sensitive }
    }
}

impl Default for LoomCompiler {
    fn default() -> Self {
        Self {
            libraries: Libraries::standard(),
            sensitive: BTreeMap::new(),
        }
    }
}

impl Compiler for LoomCompiler {
    type Doc = Document;

    fn compile(
        &self,
        source: &str,
        prelude: Option<&str>,
        trust: Trust,
        _refuses_sensitive: bool,
        modules: Option<Modules>,
        source_id: Option<&str>,
    ) -> Result<Document, Failure> {
        let fail = |message: String| Failure {
            message,
            transient: false,
        };
        let prelude = match prelude {
            Some(text) => Some(Prelude::parse(text).map_err(|e| fail(e.to_string()))?),
            None => None,
        };
        let options = Options {
            trust,
            prelude: prelude.as_ref(),
            libraries: &self.libraries,
            resolver: modules,
            source_id,
            lints: false,
            pixels: false,
        };
        loom_compiler::compile(source, &options)
            .map(|compiled| compiled.document)
            .map_err(|e| fail(e.to_string()))
    }

    fn violation(&self, doc: &Document, trust: Trust, refuses_sensitive: bool) -> Option<String> {
        LibraryCheck {
            libraries: &self.libraries,
            sensitive: &self.sensitive,
            refuses_sensitive,
        }
        .violation(doc, trust)
    }

    fn accepts(&self, bundled: &Document, candidate: &Document) -> bool {
        ScreenContract::new(bundled).accepts(&ScreenContract::new(candidate))
    }

    fn keep_identity(&self, mut candidate: Document, bundled: &Document) -> Document {
        candidate.meta = bundled.meta.clone();
        candidate.title = bundled.title.clone();
        candidate
    }

    fn state_names(&self, doc: &Document) -> Vec<String> {
        doc.state.iter().map(|slot| slot.name.to_string()).collect()
    }

    fn is_sensitive(&self, doc: &Document) -> bool {
        doc.meta.get("sensitive").is_some_and(|value| value.is_truthy())
    }

    fn libraries(&self, _refuses_sensitive: bool) -> BTreeMap<String, String> {
        self.libraries
            .all()
            .map(|library| {
                let functions: Vec<String> =
                    library.functions.iter().map(|f| f.signature()).collect();
                (library.name.clone(), functions.join(";"))
            })
            .collect()
    }
}
