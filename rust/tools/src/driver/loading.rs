use super::options::Options;
use crate::{
    arguments::{Arguments, Configured},
    files, runner,
    scenario::{Scenario, Scenarios},
};
use loom_compiler::{Document, Value};
use std::path::{Path, PathBuf};

pub(super) fn setup(parsed: &Arguments<'_>, file: &Path) -> Result<Configured, String> {
    let mut setup = super::prelude::desktop(parsed)?;
    match parsed.values.get("--strings") {
        Some(path) => setup.env.strings = runner::strings::load(path.as_ref())?,
        None => runner::strings::load_nearby(file, &mut setup.env)?,
    }
    Ok(setup)
}

pub struct Loaded {
    pub file: PathBuf,
    pub setup: Configured,
    pub scenario: Scenario,
    pub document: Document,
    pub title: String,
    pub size: [f64; 2],
}

impl Options {
    pub fn load(&mut self) -> Result<Loaded, String> {
        self.follow_folder()?;
        let screen = self.screen.as_ref().ok_or(super::options::USAGE)?;
        let file = screen.canonicalize().map_err(|error| format!("{}: {error}", screen.display()))?;
        let nearby = || ["prelude/prelude.loom", "prelude.loom"].iter().find_map(|name| runner::nearby(&file, name));
        let prelude = self.prelude.clone().or_else(nearby).map(|path| path.display().to_string());
        let strings = self.strings.as_ref().map(|path| path.display().to_string());
        let given = [("--prelude", &prelude), ("--strings", &strings)];
        let values = given.into_iter().filter_map(|(name, path)| Some((name, path.as_deref()?))).collect();
        let setup = setup(&Arguments { values, ..Arguments::default() }, &file)?;
        let scenario = self.scenario()?;
        let bytes = files::bytes(&file, 1 << 20, false).map_err(|error| format!("{}: {error}", file.display()))?;
        let source = files::module_text(bytes).map_err(|_| format!("{}: expected UTF-8", file.display()))?;
        let libraries = runner::registry(&file, &setup.env)?;
        let document = runner::compiled_with_observer(&file, &source, &setup.env, &libraries, false, &|_| {}).map_err(|error| {
            let own = file.to_string_lossy();
            let place = error.file.as_deref().unwrap_or(&own);
            format!("{place}:{}:{}: {}", error.line, error.column, error.message)
        })?.document;
        let own_title = Some(&*document.title).filter(|title| !title.is_empty()).map(str::to_owned);
        let stem = || file.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let title = self.title.clone().or(own_title).unwrap_or_else(stem);
        let size = self.size.unwrap_or_else(|| self.usual_size(&scenario, &document));
        Ok(Loaded { file, setup, scenario, document, title, size })
    }

    fn scenario(&self) -> Result<Scenario, String> {
        let Some(mock) = &self.mock else {
            return match &self.scenario {
                Some(name) => Err(format!("no mock file for scenario {name}")),
                None => Ok(Scenario::default()),
            };
        };
        let all = Scenarios::of_file(mock)?;
        let name = self.scenario.as_deref().unwrap_or("default");
        let unknown = |_| {
            let names = all.names().collect::<Vec<_>>().join(", ");
            format!("no scenario {name} in {}; available: {names}", mock.file_name().unwrap_or_default().to_string_lossy())
        };
        all.resolve(name).cloned().map_err(unknown)
    }

    fn usual_size(&self, scenario: &Scenario, document: &Document) -> [f64; 2] {
        let of_page = |name: &str| {
            let side = document.meta.get(name).filter(|_| self.is_fixture).and_then(Value::as_double);
            side.filter(|side| (1.0..=2048.).contains(side))
        };
        let width = if self.is_fixture { 400. } else { 420. };
        [("width", scenario.width, width), ("height", scenario.height, 700.)]
            .map(|(name, chosen, usual)| chosen.or_else(|| of_page(name)).unwrap_or(usual))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn a_screen_opens_with_its_mock_title_and_size() {
        let folder = std::env::temp_dir().join(format!("loom-loading-{}", std::process::id()));
        fs::create_dir_all(folder.join("prelude")).unwrap();
        let write = |name: &str, text: &str| fs::write(folder.join(name), text).unwrap();
        write("prelude/prelude.loom", "component Card(name) { Text(name) }\n");
        write("Localizable.strings", "\"Greeting\" = \"Hello\";");
        write("card.loom", "meta width = 120\nmeta height = 80\nstate name = \"\"\nCard(name)");
        write("card.mock.json", r#"{"state":{"name":"Ann"},"scenarios":{"tall":{"height":900}}}"#);
        write("alone.loom", "Text(\"Hi\")");
        let load = |args: &[&str]| {
            let screen = folder.join(args[0]).display().to_string();
            let args = [screen.as_str()].iter().chain(&args[1..]).map(|arg| arg.to_string()).collect::<Vec<_>>();
            Options::parse(&args)?.load()
        };
        let card = load(&["card.loom"]).unwrap();
        assert_eq!((card.title.as_str(), card.size), ("card", [420., 700.]));
        assert_eq!(card.scenario.state["name"], Value::string("Ann"));
        assert_eq!(card.setup.env.strings["Greeting"], "Hello");
        assert_eq!(load(&["card.loom", "--fixture"]).unwrap().size, [120., 80.]);
        assert_eq!(load(&["alone.loom", "--fixture"]).unwrap().size, [400., 700.]);
        assert_eq!(load(&["card.loom", "--fixture", "--scenario", "tall"]).unwrap().size, [120., 900.]);
        assert_eq!(load(&["card.loom", "--size", "30x40"]).unwrap().size, [30., 40.]);
        let refused = |args: &[&str]| load(args).err().unwrap();
        assert_eq!(refused(&["card.loom", "--scenario", "wide"]), "no scenario wide in card.mock.json; available: default, tall");
        assert_eq!(refused(&["alone.loom", "--scenario", "wide"]), "no mock file for scenario wide");
        write("broken.loom", "Text(\"Hi\")\nNobody()");
        let broken = folder.join("broken.loom").canonicalize().unwrap();
        assert_eq!(refused(&["broken.loom"]), format!("{}:2:1: unknown view Nobody", broken.display()));
        assert!(refused(&["absent.loom"]).contains("absent.loom: "));
        fs::remove_dir_all(&folder).unwrap();
    }
}
