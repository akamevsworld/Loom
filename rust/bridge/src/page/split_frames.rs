use super::{motion, stage::Stage};
use crate::{
    scroll::ControlRect,
    split::{
        self, LoomSplitAct, LoomSplitAsk, LoomSplitDocked, LoomSplitHost, LoomSplitInsets, LoomSplitPlan,
        LoomSplitRequest,
    },
};
use loom_runtime::{model::Frame, session::Input};

const SPLIT: &str = include_str!("../../../compiler/plans/SplitLayout.loom");
const LIVE: LoomSplitInsets = LoomSplitInsets { top: 0., leading: 0., bottom: 0., trailing: 0., is_live: true };

struct Window {
    id: u64,
    stage: Stage,
    owner: Stage,
    dock: Stage,
    has_owner: bool,
    now: f64,
}

impl Drop for Window {
    fn drop(&mut self) {
        crate::free(self.id);
    }
}

impl Window {
    fn open(now: f64) -> Self {
        let mut window = Self {
            id: split::new().id,
            stage: Stage::open(SPLIT),
            owner: Stage::open(SPLIT),
            dock: Stage::open(SPLIT),
            has_owner: false,
            now,
        };
        window.stage.size = [1000., 300.];
        for (index, min) in [300., 0.].into_iter().enumerate() {
            window.tell(LoomSplitAsk { kind: 1, pane: index as u64 + 1, index, min, max: min, ..Default::default() });
        }
        window.lay_out();
        window
    }

    fn tell(&self, ask: LoomSplitAsk) -> (LoomSplitPlan, Vec<u32>) {
        let host = LoomSplitHost {
            now: self.now,
            has_owner: self.has_owner,
            owner_page: self.owner.id,
            dock_page: self.dock.id,
            ..split::tests::host(false)
        };
        let plan = split::tell(self.id, self.stage.id, host, ask, Some(&[LIVE; 2]));
        let mut acts = vec![LoomSplitAct::default(); plan.act_count];
        assert!(split::take_acts(self.id, Some(&mut acts)));
        (plan, acts.iter().map(|act| act.kind).collect())
    }

    fn lay_out(&self) {
        self.tell(LoomSplitAsk { kind: 9, ..Default::default() });
    }

    fn slide_the_list_to(&self, width: f64) {
        self.tell(LoomSplitAsk { kind: 7, animated: true, ..Default::default() });
        self.tell(LoomSplitAsk { kind: 3, pane: 1, sizes: true, min: width, max: width, ..Default::default() });
        self.lay_out();
        self.tell(LoomSplitAsk { kind: 8, ..Default::default() });
    }

    fn list(&self) -> Frame {
        frame(&self.stage, "pane:1")
    }

    fn lay_out_all(&self) -> Vec<u32> {
        self.settle(LoomSplitAsk { kind: 9, ..Default::default() })
    }

    fn settle(&self, ask: LoomSplitAsk) -> Vec<u32> {
        let (_, mut acts) = self.tell(ask);
        if acts.contains(&18) {
            let frame = ControlRect { width: 1000., height: 300., ..Default::default() };
            acts.extend(self.tell(LoomSplitAsk { kind: 10, frame, ..Default::default() }).1);
        }
        acts
    }

    fn show(&self, pane: u64) -> Vec<u32> {
        let request = LoomSplitRequest { width: 200., content_minimum: 300., animated: true, ..Default::default() };
        let docked = LoomSplitDocked { has_current: true, sees_current: true, ..Default::default() };
        self.tell(LoomSplitAsk { kind: 14, pane, request, docked, ..Default::default() });
        self.lay_out_all()
    }

    fn draw_all(&mut self) {
        let time = self.stage.time + 0.01;
        for stage in [&mut self.stage, &mut self.owner, &mut self.dock] {
            stage.draw(time, &[]);
        }
    }

    fn slide_all(&mut self, arrives: bool) -> (Vec<[Option<Frame>; 3]>, usize) {
        let (mut shown, mut arrivals, mut wakes) = (Vec::new(), 0, 0);
        while [&self.stage, &self.owner, &self.dock].into_iter().any(turns) {
            assert!(shown.len() < 1000, "the slide ends");
            std::thread::sleep(std::time::Duration::from_millis(5));
            self.draw_all();
            wakes += self.steps();
            let acts = if self.steps() > 0 { self.settle(LoomSplitAsk::default()) } else { Vec::new() };
            let app = [2, 3, 5, 11, 15, 16];
            arrivals += usize::from(!acts.iter().all(|kind| app.contains(kind)));
            assert!(arrivals <= usize::from(arrives), "nothing is placed by the host: {acts:?}");
            if acts.contains(&2) {
                self.lay_out_all();
            }
            let place = |stage: &Stage, name| {
                stage.page(|live| live.page.inspected_frame(live.page.named_instance(name)?).ok())
            };
            let page = if self.has_owner { &self.owner } else { &self.stage };
            let other = if self.has_owner { &self.stage } else { &self.owner };
            assert_eq!(place(other, "trailing"), None);
            shown.push([place(page, "trailing"), place(&self.dock, "pane:8"), place(&self.dock, "pane:9")]);
        }
        (shown, wakes)
    }

    fn steps(&self) -> usize {
        self.stage.page(|live| live.page.session().effects().len())
    }

    fn moves(&self) -> bool {
        turns(&self.stage)
    }
}

fn turns(stage: &Stage) -> bool {
    let answer = motion(stage.id);
    let is_moving = crate::find::<Vec<u8>>(answer.id).unwrap()[0] & 1 != 0;
    assert!(crate::free(answer.id));
    is_moving
}

fn frame(stage: &Stage, name: &str) -> Frame {
    let element = stage.element(name);
    stage.page(|live| live.page.snapshot().unwrap().layout.layout.tree.n(element).frame)
}

#[test]
fn the_page_places_the_panes_and_rests() {
    let mut window = Window::open(f64::NAN);
    assert_eq!(window.stage.draw(0., &[]), None);
    assert_eq!((window.list(), window.steps()), (Frame { x: 0., y: 0., width: 300., height: 300. }, 0));
    assert!(!window.moves());
}

#[test]
fn a_slide_runs_with_the_frames_of_the_page_and_the_host_asks_only_for_what_the_app_does() {
    let mut window = Window::open(f64::NAN);
    window.stage.draw(0., &[]);
    window.slide_the_list_to(400.);
    assert!(window.moves());
    let mut seams = vec![300.];
    while window.moves() {
        assert!(seams.len() < 1000, "the slide ends");
        std::thread::sleep(std::time::Duration::from_millis(5));
        let time = window.stage.time + 0.01;
        window.stage.draw(time, &[]);
        let wakes = window.steps();
        assert!(wakes <= 1, "a frame wakes the host at most once");
        let acts = if wakes == 1 { window.tell(LoomSplitAsk::default()).1 } else { Vec::new() };
        assert!(acts.iter().all(|kind| [2, 5, 16].contains(kind)), "no pane is placed by the host: {acts:?}");
        if acts.contains(&2) {
            window.lay_out();
        }
        seams.push(window.list().width);
        window.stage.draw(time, &[]);
        assert_eq!((window.list().width, window.steps()), (seams[seams.len() - 1], 0), "one frame is one step");
    }
    assert!(seams.is_sorted() && seams.iter().any(|&seam| seam > 300. && seam < 400.), "{seams:?}");
    window.stage.draw(100., &[]);
    assert_eq!((window.list().width, window.steps()), (400., 0));
}

#[test]
fn a_clock_of_the_host_moves_nothing_on_its_own() {
    let mut window = Window::open(0.);
    window.stage.draw(0., &[]);
    window.slide_the_list_to(400.);
    window.stage.draw(1., &[]);
    assert_eq!((window.list().width, window.moves()), (300., false));
    for now in [0., 9., 9.1] {
        window.now = now;
        window.tell(LoomSplitAsk { kind: 11, ..Default::default() });
    }
    window.stage.draw(1., &[]);
    assert!(window.list().width > 300. && window.list().width < 400.);
}

#[test]
fn a_command_to_the_page_sees_the_panes_that_were_told_before_it() {
    let window = Window::open(f64::NAN);
    window.stage.set("wallpaper", Input::Null);
    assert!(window.stage.value("view").contains("pane:1"));
}

#[test]
fn the_pages_of_the_dock_place_it_and_its_panes_without_the_host() {
    let dock = |x| Frame { x, y: 0., width: 200., height: 300. };
    for has_owner in [false, true] {
        let mut window = Window::open(f64::NAN);
        window.has_owner = has_owner;
        window.draw_all();
        window.show(8);
        let (shown, _) = window.slide_all(true);
        let steps: Vec<_> = shown.iter().filter_map(|shown| shown[0]).map(|frame| frame.x).collect();
        assert!(steps.is_sorted_by(|a, b| a >= b) && steps.iter().any(|&x| x > 800. && x < 1000.), "{steps:?}");
        assert_eq!(shown.last(), Some(&[Some(dock(800.)), Some(dock(0.)), None]), "{has_owner}");
        assert!(shown.iter().filter_map(|shown| shown[1]).all(|frame| frame == dock(0.)));

        assert!(window.show(9).contains(&12), "the pane that comes is laid out before it moves");
        let (shown, wakes) = window.slide_all(false);
        assert_eq!(wakes, 2, "the app hears that the old pane is gone and that the resize ends");
        let steps: Vec<_> = shown.iter().filter_map(|shown| shown[2]).map(|frame| frame.x).collect();
        assert!(steps.is_sorted_by(|a, b| a >= b) && steps.iter().any(|&x| x > 0. && x < 200.), "{steps:?}");
        assert!(shown.iter().all(|shown| shown[0] == Some(dock(800.))));
        assert_eq!(shown.last(), Some(&[Some(dock(800.)), None, Some(dock(0.))]));

        window.show(0);
        window.dock.set("wallpaper", Input::Null);
        window.owner.set("wallpaper", Input::Null);
        assert!(window.dock.value("view").contains("true"), "a page that rested hears that the slide begins");
        assert_eq!(window.owner.value("view").contains("true"), has_owner);
        let (shown, _) = window.slide_all(false);
        let steps: Vec<_> = shown.iter().filter_map(|shown| shown[0]).map(|frame| frame.x).collect();
        assert!(steps.is_sorted() && steps.iter().any(|&x| x > 800. && x < 1000.), "{has_owner} {steps:?}");
        assert_eq!(shown.last(), Some(&[None; 3]), "{has_owner}");
    }
}
