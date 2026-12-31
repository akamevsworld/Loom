use super::{
    drive::theme, menus, mocks::Mocks, nearby, prepare, registry, screen_check::Named,
    surroundings::{Called, environment}, values::lasting_inputs, viewport::LayoutHost,
};
use crate::{
    Value,
    driver::{loading::Loaded, options::Options},
    files::runtime_trust,
};
use loom_runtime::{environment::Environment, host::{NamedBinding, PictureSource, TextStyles}, model::Trust, session::Input};
use std::{collections::BTreeMap, rc::Rc, sync::Arc};

pub struct Live {
    pub bytes: &'static [u8],
    pub trust: Trust,
    pub is_dark: bool,
    pub is_right_to_left: bool,
    pub state: Vec<(&'static str, Input<'static>)>,
    pub update: Vec<(&'static str, Input<'static>)>,
    pub functions: Vec<NamedBinding<'static, 'static>>,
    pub environment: Environment<'static>,
    pub pictures: PictureSource,
    pub fonts: Option<TextStyles>,
    pub scripts: &'static BTreeMap<String, Value>,
    pub menu: Rc<dyn Fn() -> Result<Environment<'static>, String>>,
}

fn lasting<T>(value: T) -> &'static T {
    Box::leak(Box::new(value))
}

impl Loaded {
    pub fn open(self, options: &Options, host: &dyn LayoutHost) -> Result<Live, String> {
        let Self { file, setup, mut scenario, document, .. } = self;
        let name = options.theme_name(scenario.theme.as_deref());
        let themes = options.theme.clone().or_else(|| nearby(&file, "theme/themes.json"));
        let theme = themes.map_or_else(|| name.to_owned(), |path| format!("{}:{name}", path.display()));
        let (palette, theme) = theme::load(&theme, &mut scenario)?;
        let named = Rc::new(Named::beside(&file, options.media.as_deref(), options.icons.as_deref())?);
        let (env, scenario) = (lasting(setup.env), lasting(scenario));
        let libraries = lasting(registry(&file, env)?);
        let page = lasting(prepare(document, libraries, env, Default::default())?);
        let is_dark = scenario.theme.as_deref() == Some("dark");
        let mut values = scenario.state.values().chain(scenario.update.values()).collect::<Vec<_>>();
        let called = Called::new(page, scenario, &mut values, true, false);
        let inputs = lasting_inputs(&values)?;
        let functions = page.host_functions.as_ref();
        let scripts = called.scripts(inputs).filter(|(name, _)| !name.starts_with("audio.") || scenario.libraries.contains_key(*name));
        let mocks = Mocks::new(scripts, None, host.text_queries(), host.image_dimensions(), is_dark, functions).live();
        let strings = scenario.strings.iter().filter_map(|(key, text)| Some((key.as_str(), text.as_str()?)));
        let strings = strings.collect::<Vec<_>>();
        let counted = Arc::new(strings.iter().map(|&(key, text)| (key.into(), text.into())).collect());
        let symbols = host.symbols().map(|draws| lasting(move |name: &str| draws(name, is_dark)) as &(dyn Fn(&str) -> bool + Sync));
        let names = scenario.state.keys().chain(scenario.update.keys()).map(String::as_str);
        let mut state = names.zip(inputs.iter().copied()).collect::<Vec<_>>();
        let update = state.split_off(scenario.state.len());
        Ok(Live {
            bytes: &page.bytes,
            trust: runtime_trust(page.trust),
            is_dark,
            is_right_to_left: scenario.direction.as_deref() == Some("rtl"),
            state,
            update,
            functions: called.bindings(),
            environment: environment(page, &strings, Some(&counted), lasting(mocks), symbols, Some(&palette))?,
            pictures: Rc::new(move |name| named.find(name)),
            fonts: theme.and_then(|theme| theme.fonts),
            scripts: &scenario.libraries,
            menu: Rc::new(move || menus::environment(&palette)),
        })
    }
}
