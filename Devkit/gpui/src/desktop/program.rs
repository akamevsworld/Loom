mod input;
#[cfg(all(test, feature = "capture"))]
mod tests;

use super::{field, media::named_pictures::set_own, stage, window};
use loom_bridge::{CallKind, Opening, PageCall, View};
pub use loom_bridge::{Environment, FunctionKind, Input, NamedBinding, Snapshot, Trust};
pub use loom_render::text::{NamedPicture, PictureSource};
use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    rc::Rc,
};

const ROUNDS: usize = 8;
const MOST_CALLS: usize = 4096;
const SHORTEST: f64 = 0.001;

pub struct Document<'a> {
    pub bytes: &'a [u8],
    pub trust: Trust,
    pub is_dark: bool,
    pub state: &'a [(&'a str, Input<'a>)],
    pub functions: &'a [NamedBinding<'a, 'static>],
    pub environment: Environment<'static>,
    pub pictures: PictureSource,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Call(CallKind);

pub trait Program {
    fn event(&mut self, page: &Page, name: &str, args: &[Input<'_>]);
    fn call(&mut self, page: &Page, call: Call, name: &str, args: &[Input<'_>]);
}

type Work = Box<dyn FnOnce(&Page)>;

struct Timer {
    at: f64,
    order: u64,
    work: Work,
}

struct Running {
    id: u64,
    slots: Vec<String>,
    view: Cell<View>,
    ahead: Cell<f64>,
    is_open: Cell<bool>,
    is_told: Cell<bool>,
    is_changed: Cell<bool>,
    orders: Cell<u64>,
    timers: RefCell<Vec<Timer>>,
    calls: RefCell<VecDeque<PageCall>>,
    program: RefCell<Box<dyn Program>>,
    hands: input::Hands,
}

impl Drop for Running {
    fn drop(&mut self) {
        if self.is_open.get() {
            loom_bridge::loom_bridge_free(self.id);
        }
    }
}

thread_local! {
    static RUNNING: RefCell<Option<Page>> = const { RefCell::new(None) };
}

fn running() -> Option<Page> {
    RUNNING.with_borrow(Clone::clone)
}

struct Shown;

impl Drop for Shown {
    fn drop(&mut self) {
        RUNNING.take();
        set_own(None);
        field::reset();
    }
}

#[derive(Clone)]
pub struct Page(Rc<Running>);

impl Page {
    fn start(document: Document<'_>, size: [f32; 2], scale: f32, is_capturing: bool, program: Box<dyn Program>) -> Result<Self, String> {
        let Document { bytes, trust, is_dark, state, functions, environment, pictures } = document;
        super::text::ensure_system();
        stage::runtime_render::answer_pages();
        set_own(Some(pictures));
        let view = View { size: size.map(f64::from), scale: scale.into(), now: 0., is_dark, is_capturing };
        let (id, slots) = loom_bridge::open_page(Opening { bytes, trust, state, functions, environment, view })?;
        let page = Self(Rc::new(Running {
            id,
            slots,
            view: Cell::new(view),
            ahead: Cell::new(0.),
            is_open: Cell::new(true),
            is_told: Cell::new(false),
            is_changed: Cell::new(false),
            orders: Cell::new(0),
            timers: RefCell::default(),
            calls: RefCell::default(),
            program: RefCell::new(program),
            hands: input::Hands::default(),
        }));
        page.tick();
        page.command(&[Input::Text("projectChanges"), Input::List(&[])]);
        page.command(&[Input::Text("resume")]);
        Ok(page)
    }

    fn command(&self, command: &[Input<'_>]) -> bool {
        let is_done = self.0.is_open.get() && loom_bridge::command_page(self.0.id, command).is_some();
        self.collect();
        is_done
    }

    fn ask(&self, question: &[Input<'_>]) -> Option<Vec<u8>> {
        self.0.is_open.get().then(|| loom_bridge::ask_page(self.0.id, question))?
    }

    fn collect(&self) {
        self.0.calls.borrow_mut().extend(loom_bridge::page_calls(self.0.id));
    }

    fn send(&self, event: &[Input<'_>]) -> bool {
        self.command(&[Input::Text("send"), Input::Double(self.0.view.get().now), Input::List(event), Input::Bool(false)])
    }

    fn tick(&self) {
        self.send(&[Input::Int(2), Input::Int(0)]);
    }

    fn change(&self, event: &[Input<'_>]) -> bool {
        let is_done = self.send(event);
        self.changed();
        is_done
    }

    fn changed(&self) {
        self.0.is_changed.set(true);
        window::loom_host_redraw();
        window::loom_host_signal();
        self.tell();
    }

    fn tell(&self) {
        if self.0.is_told.replace(true) {
            return;
        }
        for _ in 0..MOST_CALLS {
            let next = self.0.calls.borrow_mut().pop_front();
            let Some(call) = next else { break };
            let mut program = self.0.program.borrow_mut();
            call.with(|args| match call.kind {
                CallKind::Event => program.event(self, &call.name, args),
                kind => program.call(self, Call(kind), &call.name, args),
            });
        }
        self.0.is_told.set(false);
    }

    pub fn answer(&self, call: Call, value: Result<Input<'_>, Input<'_>>) -> bool {
        match (call.0, value) {
            (CallKind::Source { slot, generation }, Ok(value)) => {
                self.change(&[Input::Int(4), Input::Int(slot.into()), Input::Int(generation as i64), value])
            }
            (CallKind::Async { request, branch }, value) => {
                let is_success = value.is_ok();
                let value = value.unwrap_or_else(|reason| reason);
                self.change(&[Input::Int(5), Input::Int(request as i64), Input::Int(branch.into()), Input::Bool(is_success), value])
            }
            _ => false,
        }
    }

    pub fn set(&self, slot: &str, value: Input<'_>) -> bool {
        let Some(at) = self.0.slots.iter().position(|name| name == slot) else { return false };
        self.change(&[Input::Int(0), Input::Int(at as i64), value])
    }

    pub fn handle(&self, name: &str, args: &[Input<'_>]) -> bool {
        self.read(|page| page.session.has_handler(name)) == Some(true) && self.change(&[Input::Int(1), Input::Text(name), Input::List(args)])
    }

    pub fn after(&self, seconds: f64, work: impl FnOnce(&Page) + 'static) {
        let order = self.0.orders.get();
        self.0.orders.set(order + 1);
        let at = self.0.view.get().now + if seconds > SHORTEST { seconds } else { SHORTEST };
        self.0.timers.borrow_mut().push(Timer { at, order, work: Box::new(work) });
        window::loom_host_wake(at - self.0.view.get().now);
        window::loom_host_signal();
    }

    #[cfg(feature = "capture")]
    pub fn input(&self, input: gpui::PlatformInput) {
        window::queue_input(input);
    }

    #[cfg(feature = "capture")]
    pub fn wait(&self, seconds: f64) {
        self.0.ahead.set(self.0.ahead.get() + seconds.max(0.));
        window::loom_host_redraw();
    }

    pub fn read<T>(&self, work: impl FnOnce(Snapshot<'_, 'static>) -> T) -> Option<T> {
        self.0.is_open.get().then(|| loom_bridge::with_page_snapshot(self.0.id, work))?
    }

    pub fn close(&self) {
        if self.0.is_open.replace(false) {
            loom_bridge::loom_bridge_free(self.0.id);
            self.0.timers.take();
            self.0.calls.take();
            window::loom_host_quit();
        }
    }

    fn move_clock(&self, now: f64) {
        let view = self.0.view.get();
        self.0.view.set(View { now: now.max(view.now), ..view });
    }

    fn run_timers(&self, now: f64) {
        loop {
            let work = {
                let mut timers = self.0.timers.borrow_mut();
                let soonest = (0..timers.len()).min_by(|&a, &b| {
                    let [a, b] = [a, b].map(|at| &timers[at]);
                    a.at.total_cmp(&b.at).then(a.order.cmp(&b.order))
                });
                let Some(at) = soonest.filter(|&at| timers[at].at <= now) else { break };
                timers.swap_remove(at)
            };
            self.move_clock(work.at);
            (work.work)(self);
        }
    }

    fn render(&self) {
        for _ in 0..ROUNDS {
            self.0.is_changed.set(false);
            let now = self.0.view.get().now;
            if self.deadline() <= now {
                self.tick();
            }
            self.0.view.get().with(|settings| self.command(&[Input::Text("render"), settings, Input::List(&[])]));
            self.tell();
            self.load_more();
            if !self.0.is_changed.get() {
                break;
            }
        }
    }

    fn deadline(&self) -> f64 {
        self.read(|page| page.session.next_deadline()).flatten().unwrap_or(f64::INFINITY)
    }

    fn load_more(&self) {
        let Some(wanted) = self.ask(&[Input::Text("loadMore")]) else { return };
        let mut wanted = input::Reader(&wanted);
        while let Some(id) = wanted.text() {
            self.change(&[Input::Int(1), Input::Text("loadMore"), Input::List(&[Input::Text(&id)])]);
        }
    }

    fn frame(&self, size: [f32; 2], scale: f32, time: f64) {
        let view = self.0.view.get();
        self.0.view.set(View { size: size.map(f64::from), scale: scale.into(), ..view });
        let now = if view.is_capturing { 0. } else { time } + self.0.ahead.get();
        self.run_timers(now);
        self.move_clock(now);
        self.render();
        self.follow();
        let Some(background) = self.read(|page| loom_render::runtime::packed(page.layout.theme.token("background"), 1.)) else { return };
        let now = self.0.view.get().now;
        window::loom_host_page_begin_at(now, false, false, 0, true, false);
        stage::loom_cursor(self.0.hands.cursor());
        window::loom_host_page_place(
            self.0.id, size[0], size[1], scale, 0., 0., 1., 1., false, background, c"".into(), 0., 0., 0, 0, 0, None,
        );
        let soonest = self.0.timers.borrow().iter().map(|timer| timer.at).fold(self.deadline(), f64::min);
        if !view.is_capturing {
            window::loom_host_wake((soonest - now).max(0.));
        }
        if self.0.is_changed.get() {
            window::loom_host_redraw();
        }
    }
}

extern "C" fn frame(width: f32, height: f32, scale: f32, time: f64) {
    if let Some(page) = running() {
        page.frame([width, height], scale, time);
    }
}

fn hooks() -> window::Hooks {
    window::Hooks { frame, input: Some(input::hooks()) }
}

pub fn open(document: Document<'_>, title: &str, size: [f32; 2], program: impl Program + 'static) -> Result<(), String> {
    let _shown = Shown;
    let page = Page::start(document, size, 1., false, Box::new(program))?;
    RUNNING.set(Some(page.clone()));
    page.tell();
    if window::run(title.to_owned(), size, hooks()) { Ok(()) } else { Err("the window did not open".into()) }
}

#[cfg(feature = "capture")]
pub fn picture(
    document: Document<'_>,
    size: [f32; 2],
    scale: f32,
    program: impl Program + 'static,
    mut step: impl FnMut(u32, &Page) -> bool,
) -> Result<image::RgbaImage, String> {
    let _shown = Shown;
    let page = Page::start(document, size, scale, true, Box::new(program))?;
    RUNNING.set(Some(page.clone()));
    page.tell();
    let image = window::capture(size, scale, hooks(), |index| page.0.is_open.get() && step(index, &page));
    image.map_err(|error| format!("{error:#}"))?.ok_or_else(|| "the picture is empty".into())
}
