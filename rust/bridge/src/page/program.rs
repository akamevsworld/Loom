use super::{
    host::Asker,
    input::packet,
    library::{self, Library},
    *,
};
use loom_runtime::{
    binary::{DecodeProfile, StateSlot, read_state_table},
    display::HostWallpaper,
    environment::Environment,
    layout::page::ImageItem,
    page::LoopPause,
    host::Effect,
    session::OpenError,
};
use std::sync::OnceLock;

type PagePictures = fn(ImageItem<'_>, &Session<'_>) -> Size;
type PageIcons = fn(&str) -> Option<Size>;

static PICTURES: OnceLock<(PagePictures, PageIcons)> = OnceLock::new();

pub fn set_page_pictures(pictures: PagePictures, icons: PageIcons) {
    let _ = PICTURES.set((pictures, icons));
}

pub(super) fn pictures() -> Option<PagePictures> {
    PICTURES.get().map(|hooks| hooks.0)
}

pub(super) fn icons() -> Option<PageIcons> {
    PICTURES.get().map(|hooks| hooks.1)
}

pub(super) enum Asked<'a> {
    Packet(&'a [u8]),
    Tree(Input<'a>),
}

impl Asked<'_> {
    pub(super) fn read<T>(self, work: impl FnOnce(Input<'_>) -> Option<T>) -> Option<T> {
        match self {
            Self::Packet(bytes) => packet(bytes, work),
            Self::Tree(root) => work(root),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    pub size: [f64; 2],
    pub scale: f64,
    pub now: f64,
    pub is_dark: bool,
    pub is_capturing: bool,
}

impl View {
    pub fn with<T>(&self, work: impl FnOnce(Input<'_>) -> T) -> T {
        const LOOKS_AHEAD: i64 = 16;
        const APP_ACTIVE: i64 = 512;
        const RENDERS_FRAMES: i64 = 4096;
        const CAPTURES: i64 = 1 << 18;
        const DRAWS_EFFECTS: i64 = 1 << 22;
        const SHOWN: i64 = LOOKS_AHEAD | APP_ACTIVE | RENDERS_FRAMES | DRAWS_EFFECTS;
        let flags = SHOWN | i64::from(self.is_dark) | if self.is_capturing { CAPTURES } else { 0 };
        let [width, height] = self.size.map(Input::Double);
        work(Input::List(&[
            width,
            height,
            Input::Double(self.now),
            Input::Double(1.),
            Input::Double(self.scale),
            Input::Int(flags),
            Input::Null,
            Input::Int(1),
            Input::Null,
            Input::Null,
            Input::List(&[]),
            Input::List(&[Input::Double(8.), Input::Bool(false), Input::Bool(true)]),
            Input::Null,
        ]))
    }
}

pub struct Opening<'a> {
    pub bytes: &'a [u8],
    pub trust: Trust,
    pub state: &'a [(&'a str, Input<'a>)],
    pub functions: &'a [NamedBinding<'a, 'static>],
    pub environment: Environment<'static>,
    pub view: View,
}

extern "C" fn unanswered(_: u64, _: u32, _: u64, _: usize) {}

fn slots(bytes: &[u8], trust: Trust) -> Result<Vec<String>, String> {
    let profile = if trust == Trust::App { DecodeProfile::Bundled } else { DecodeProfile::Standard };
    let table = read_state_table(bytes, profile).map_err(|error| format!("{error:?}"))?;
    let name = |slot: &StateSlot| table.constants.string(slot.name).unwrap_or_default().to_owned();
    Ok(table.slots.iter().map(name).collect())
}

fn place(slots: &[String], name: &str) -> Result<SlotId, String> {
    let at = slots.iter().position(|slot| slot == name).ok_or_else(|| format!("unknown state {name}"))?;
    Ok(SlotId(at.try_into().map_err(|_| "too many states")?))
}

pub fn open_page(opening: Opening<'_>) -> Result<(u64, Vec<String>), String> {
    let Opening { bytes, trust, state, functions, environment, view } = opening;
    let slots = slots(bytes, trust)?;
    let initial = state.iter().map(|&(name, value)| Ok((place(&slots, name)?, value))).collect::<Result<Vec<_>, String>>()?;
    let surface = view.with(surface).ok_or("the size of the page is wrong")?;
    let asker = Asker::new(0, unanswered);
    let library = std::sync::Arc::new(Library::hosted(asker, true).with_sound(trust).with_drawn_texts(true).with_own_pictures());
    let mut metrics = Measurements {
        hosted: Some(Hosted { library: Some(library.clone()), ..Hosted::new(asker, true) }),
        ..Default::default()
    };
    let page = Page::prepare_hosted(
        bytes, trust, &initial, None, functions, environment, surface, None, Vec::new(),
        (HostWallpaper::Plain, 0), false, true, false, LoopPause::FollowWindow, &mut metrics,
    );
    let mut page = page.map_err(|error| match error {
        OpenError::Runtime(loom_runtime::values::Error::Limit(limit)) => limit.to_owned(),
        error => format!("{error:?}"),
    })?;
    if metrics.missing {
        return Err("a text or a picture was not measured".into());
    }
    page.set_hosts_text();
    let mut live = LivePage::boxed(page, surface, metrics, library);
    live.calls = Some(Vec::new());
    hear(&mut live);
    Ok((keep(|_: &PageHandle| 0, || Some(Mutex::new(Some(live)))).id, slots))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CallKind {
    Event,
    Action,
    Source { slot: u32, generation: u64 },
    Async { request: u64, branch: u8 },
}

pub struct PageCall {
    pub kind: CallKind,
    pub name: String,
    arguments: Vec<u8>,
}

impl PageCall {
    pub fn with<T>(&self, work: impl FnOnce(&[Input<'_>]) -> T) -> Option<T> {
        packet(&self.arguments, |arguments| Some(work(list(arguments)?)))
    }
}

pub(super) fn hear(live: &mut LivePage) {
    let Some(calls) = &mut live.calls else { return };
    let session = live.page.session();
    let (values, document) = (session.values(), session.document());
    let function = |id: u32| document.constants.string(*document.functions.get(id as usize)?);
    calls.extend(session.effects().iter().filter_map(|effect| {
        let (kind, name, args) = match effect {
            Effect::Emit { name, args, .. } => (CallKind::Event, values.string(*name).ok()?, args),
            Effect::Action { function: id, args, .. } => (CallKind::Action, function(*id)?, args),
            Effect::Subscribe { slot, function: id, args, generation, .. } => {
                (CallKind::Source { slot: slot.0.into(), generation: *generation }, function(*id)?, args)
            }
            Effect::Await { request, branch, function: id, args, .. } => {
                (CallKind::Async { request: *request, branch: *branch }, function(*id)?, args)
            }
            _ => return None,
        };
        let mut arguments = frame::Writer(b"LPI1\x06".to_vec());
        arguments.args(values, args)?;
        Some(PageCall { kind, name: name.to_owned(), arguments: arguments.0 })
    }));
}

pub fn page_calls(id: u64) -> Vec<PageCall> {
    let taken = || find::<PageHandle>(id)?.try_lock().ok()?.as_mut()?.calls.as_mut().map(std::mem::take);
    taken().unwrap_or_default()
}

fn told(answer: LoomBridgeAnswer) -> Option<Vec<u8>> {
    if answer.state != crate::DONE || answer.id == 0 {
        return None;
    }
    let bytes = find::<Vec<u8>>(answer.id).map(|bytes| bytes.to_vec());
    crate::loom_bridge_free(answer.id);
    bytes
}

pub fn command_page(id: u64, command: &[Input<'_>]) -> Option<Vec<u8>> {
    let handle = find::<PageHandle>(id)?;
    told(state::command(id, &handle, Asked::Tree(Input::List(command))))
}

pub fn input_page(id: u64, input: &[Input<'_>]) -> Option<Vec<u8>> {
    told(interaction::receive(id, Asked::Tree(Input::List(input))))
}

pub fn ask_page(id: u64, question: &[Input<'_>]) -> Option<Vec<u8>> {
    told(reply(id, |guard, reason| queries::answer(id, guard.as_mut()?, question, reason)))
}

impl Hosted {
    pub(super) fn has_own_pictures(&self) -> bool {
        self.library.as_ref().is_some_and(|library: &std::sync::Arc<library::Library>| library.has_own_pictures())
    }
}
