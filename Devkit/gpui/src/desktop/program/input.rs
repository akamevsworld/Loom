use super::{super::{field, window}, Input, Page, running};
use field::{Edit, LoomHostRect, REPEATED_TEXT};
use std::cell::{Cell, RefCell};

const NONE: u32 = u32::MAX;
const HELD: u32 = 32;
const LINE: f64 = 40.;
const SLOP: f64 = 4.;
const MODIFIERS: [(u32, u32, &str); 4] = [(1, 1 << 17, "shift"), (2, 1 << 18, "control"), (4, 1 << 19, "option"), (16, 1 << 20, "command")];

const CONSUMED: u8 = 1;
const COPIED: u8 = 2;

pub(super) struct Reader<'a>(pub(super) &'a [u8]);

impl Reader<'_> {
    fn take<const N: usize>(&mut self) -> Option<[u8; N]> {
        let (head, rest) = self.0.split_first_chunk()?;
        self.0 = rest;
        Some(*head)
    }

    fn count(&mut self) -> Option<u32> {
        self.take().map(u32::from_le_bytes)
    }

    fn whole(&mut self) -> Option<i64> {
        self.take().map(i64::from_le_bytes)
    }

    fn frame(&mut self) -> Option<[f64; 4]> {
        let mut side = || self.take().map(f64::from_le_bytes);
        Some([side()?, side()?, side()?, side()?])
    }

    pub(super) fn text(&mut self) -> Option<String> {
        let length = self.count()? as usize;
        let (head, rest) = self.0.split_at_checked(length)?;
        self.0 = rest;
        String::from_utf8(head.to_vec()).ok()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Typing {
    Text,
    Time,
    Entry,
    Code,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Editor {
    lease: i64,
    field: i64,
    typing: Typing,
}

#[derive(Default)]
pub(super) struct Hands {
    pointer: Cell<Option<[f64; 2]>>,
    is_pressed: Cell<bool>,
    turns: Cell<bool>,
    editor: Cell<Option<Editor>>,
    session: Cell<u32>,
    cursor: Cell<u32>,
    shown: RefCell<String>,
}

impl Hands {
    pub(super) fn cursor(&self) -> u32 {
        self.cursor.get()
    }
}

fn flags(modifiers: u32) -> i64 {
    let named = MODIFIERS.iter().filter(|(mask, ..)| modifiers & mask != 0);
    named.fold(i64::from(modifiers & 0x1f), |flags, (_, flag, _)| flags | i64::from(*flag))
}

fn documented(name: &str) -> &str {
    match name {
        "enter" => "return",
        "backspace" => "delete",
        "delete" => "forwardDelete",
        "pageup" => "pageUp",
        "pagedown" => "pageDown",
        name => name,
    }
}

fn point([x, y]: [f64; 2]) -> [Input<'static>; 2] {
    [Input::Double(x), Input::Double(y)]
}

impl Page {
    fn give(&self, at: [f64; 2], modifiers: i64, editor: Option<Editor>, rows: &[Input<'_>]) -> Option<Vec<u8>> {
        let [x, y] = point(at);
        let editor = editor.map(|editor| [self.0.id as i64, editor.field, editor.lease].map(Input::Int));
        let place = [x, y, Input::Int(modifiers), Input::Bool(true), editor.as_ref().map_or(Input::Null, |editor| Input::List(editor))];
        let place = &place[..if editor.is_some() { 5 } else { 4 }];
        let reply = self.0.is_open.get().then(|| {
            self.0.view.get().with(|settings| {
                loom_bridge::input_page(self.0.id, &[settings, Input::List(&[]), Input::List(place), Input::List(rows)])
            })
        })?;
        self.collect();
        self.changed();
        reply.filter(|reply| reply.len() > 4)
    }

    fn touch(&self, at: [f64; 2], modifiers: u32, row: &[Input<'_>]) -> bool {
        self.give(at, flags(modifiers), None, &[Input::List(row)]).is_some_and(|reply| reply[4] & CONSUMED != 0)
    }

    fn edit(&self, event: &[Input<'_>]) -> bool {
        let Some(editor) = self.0.hands.editor.get() else { return false };
        let Some(reply) = self.give([0.; 2], 0, Some(editor), &[Input::List(event)]) else { return false };
        if reply[4] & COPIED != 0
            && let Some(text) = Reader(&reply[5..]).text().as_deref().and_then(field::sanitized_c_box)
        {
            window::loom_host_copy(text.as_ref());
        }
        self.publish();
        reply[4] & CONSUMED != 0
    }

    fn editor(&self, question: &[Input<'_>]) -> Option<Vec<u8>> {
        let editor = self.0.hands.editor.get()?;
        let handle = [self.0.id as i64, editor.field, editor.lease].map(Input::Int);
        self.ask(&[&[Input::Text("editing"), Input::List(&handle)], question].concat())
    }

    fn publish(&self) {
        let hands = &self.0.hands;
        let answer = self.ask(&[Input::Text("editing")]).unwrap_or_default();
        let next = self.shown_field(&mut Reader(&answer));
        if next.is_none() && hands.editor.take().is_some() {
            field::loom_host_field(0, false, c"".into(), false, 0, 0, NONE, NONE, 0., 0., 0., 0.);
        }
    }

    fn shown_field(&self, answer: &mut Reader<'_>) -> Option<()> {
        let hands = &self.0.hands;
        let (lease, size, field) = (answer.whole()?, answer.count()?, answer.whole()?);
        let typing = match size {
            12 => Typing::Time,
            44 => Typing::Entry,
            48 => Typing::Code,
            _ => Typing::Text,
        };
        let editor = Editor { lease, field, typing };
        if hands.editor.replace(Some(editor)) != Some(editor) {
            hands.session.set(hands.session.get().wrapping_add(1).max(1));
        }
        let show = |text: &str, is_secret, [anchor, caret, from, to]: [u32; 4], frame: [f64; 4]| {
            let [x, y, width, height] = frame.map(|side| side as f32);
            let text = field::sanitized_c_box(text)?;
            field::loom_host_field(hands.session.get(), false, text.as_ref(), is_secret, anchor, caret, from, to, x, y, width, height);
            Some(())
        };
        if typing != Typing::Text {
            let frame = if typing == Typing::Time { [0.; 4] } else { answer.frame()? };
            let caret = if typing == Typing::Code { answer.count()? } else { 0 };
            return show("", true, [caret, caret, NONE, NONE], frame);
        }
        let mut shown = hands.shown.borrow_mut();
        *shown = answer.text()?;
        let is_secret = answer.count()? != 0;
        let places = [answer.count()?, answer.count()?, answer.count()?, answer.count()?];
        answer.count()?;
        show(&shown, is_secret, places, answer.frame()?)
    }

    pub(super) fn follow(&self) {
        let hands = &self.0.hands;
        if hands.turns.get() {
            self.turn([0.; 2], 0, &[Input::List(&[Input::Int(10)])]);
        }
        if let Some(at) = hands.pointer.get().filter(|_| !hands.is_pressed.get()) {
            let [x, y] = point(at);
            let look = self.ask(&[Input::Text("pointer"), x, y, Input::Bool(false)]).unwrap_or_default();
            if look.first().is_some_and(|look| look & 1 != 0) {
                self.touch(at, 0, &[Input::Int(2), x, y, Input::Null, Input::Bool(true)]);
            }
            let cursor = look.get(1..).and_then(|look| Reader(look).count()).filter(|&cursor| cursor != NONE);
            hands.cursor.set(cursor.unwrap_or(0));
        }
        self.publish();
    }

    fn turn(&self, at: [f64; 2], modifiers: u32, rows: &[Input<'_>]) -> bool {
        let rests = [Input::List(&[Input::Int(23), Input::Bool(true)]), Input::List(&[Input::Int(24), Input::Bool(false)])];
        let reply = self.give(at, flags(modifiers), None, &[&rests[..], rows].concat());
        let is_consumed = reply.is_some_and(|reply| reply[4] & CONSUMED != 0);
        self.0.hands.turns.set(is_consumed);
        is_consumed
    }

    fn scroll(&self, at: [f64; 2], by: [f64; 2], is_precise: bool, modifiers: u32) {
        let rolls = [Input::Int(9), Input::Bool(!self.0.view.get().is_capturing), Input::Bool(false)];
        let [x, y] = point(at);
        let [dx, dy] = point(by.map(|side| if is_precise { side } else { side / LINE }));
        let wheel = [Input::Int(3), x, y, dx, dy, Input::Int(0), Input::Int(0), Input::Bool(is_precise), Input::Int(0), Input::Bool(true)];
        self.0.hands.pointer.set(Some(at));
        self.turn(at, modifiers, &[Input::List(&rolls), Input::List(&wheel)]);
        self.0.hands.turns.set(true);
    }

    fn pointer(&self, kind: u32, at: [f64; 2], button: u32, clicks: u32, modifiers: u32) {
        let hands = &self.0.hands;
        let [x, y] = point(at);
        let clicks = Input::Int(clicks.into());
        let is_shifted = Input::Bool(modifiers & 1 != 0);
        match (kind, button) {
            (0, 1) if hands.is_pressed.get() => {
                hands.pointer.set(Some(at));
                self.touch(at, modifiers, &[Input::Int(6), x, y, Input::Double(SLOP)]);
                if hands.editor.get().is_some_and(|editor| editor.typing == Typing::Entry) {
                    self.edit(&[Input::Int(21), x, y, is_shifted]);
                }
            }
            (0, _) => {
                hands.pointer.set(Some(at));
                self.touch(at, modifiers, &[Input::Int(2), x, y, Input::Null, Input::Bool(false)]);
            }
            (1 | 7, 0) => {
                hands.pointer.set(Some(at));
                hands.is_pressed.set(true);
                self.touch(at, modifiers, &[Input::Int(0), x, y, clicks]);
                self.give([0.; 2], 0, None, &[Input::List(&[Input::Int(16), Input::Null, x, y, clicks, is_shifted])]);
                self.publish();
            }
            (1, 1) => _ = self.touch(at, modifiers, &[Input::Int(15), x, y]),
            (2, 0) if hands.is_pressed.replace(false) => {
                self.touch(at, modifiers, &[Input::Int(1), x, y, Input::Null, Input::Bool(false), clicks]);
                self.publish();
            }
            (3, _) => {
                hands.pointer.set(None);
                self.give([0.; 2], 0, None, &[Input::List(&[Input::Int(2)]), Input::List(&[Input::Int(2), Input::Null])]);
            }
            (4, _) => {
                hands.is_pressed.set(false);
                self.touch([0.; 2], 0, &[Input::Int(7), Input::Bool(true)]);
            }
            _ => (),
        }
    }

    fn offer(&self, name: &str, modifiers: u32) -> bool {
        if self.read(|page| page.session.has_handler("key")) != Some(true) {
            return false;
        }
        let held = MODIFIERS.iter().filter(|(mask, ..)| modifiers & mask != 0).map(|(.., name)| Input::Text(name));
        let held = held.collect::<Vec<_>>();
        let earlier = self.0.calls.borrow().len();
        let args = [Input::Text(documented(name)), Input::List(&held), Input::Bool(modifiers & HELD != 0)];
        let is_done = self.send(&[Input::Int(1), Input::Text("key"), Input::List(&args)]);
        let is_passed = {
            let mut calls = self.0.calls.borrow_mut();
            let passed = (earlier..calls.len()).find(|&at| calls[at].name == "ui.pass");
            passed.map(|at| calls.remove(at)).is_some()
        };
        self.changed();
        is_done && !is_passed
    }

    fn key(&self, name: &str, modifiers: u32) {
        let letter = if name.len() == 1 { Input::Text(name) } else { Input::Null };
        let keys = MODIFIERS.iter().filter(|(mask, ..)| modifiers & mask != 0).fold(0, |keys, (_, flag, _)| keys | i64::from(*flag));
        let editor = self.0.hands.editor.get();
        if editor.is_some_and(|editor| name != "tab" || editor.typing == Typing::Code)
            && (self.edit(&[Input::Int(11), Input::Text(name), letter, Input::Int(keys)]) || name != "tab")
        {
            return;
        }
        if name == "tab" {
            if self.has_pass() && self.offer(name, modifiers) {
                return;
            }
            let way = [Input::Int(5), Input::Bool(modifiers & 1 == 0)];
            self.give([0.; 2], 0, None, &[Input::List(&way), Input::List(&[Input::Int(19)])]);
            self.give([0.; 2], 0, None, &[Input::List(&[Input::Int(15)])]);
            return self.publish();
        }
        let press = [Input::Int(4), Input::Text(name), Input::Bool(modifiers & HELD != 0)];
        let is_taken = self.ask(&[Input::Text("focusRoute"), Input::Null, Input::Text(name)]).is_some_and(|answer| answer.first() == Some(&1));
        if !is_taken && self.offer(name, modifiers) {
            return;
        }
        if name == "escape" && !is_taken {
            self.touch([0.; 2], 0, &[Input::Int(26), Input::Null]);
        } else {
            self.touch([0.; 2], modifiers, &press);
        }
        self.publish();
    }

    fn has_pass(&self) -> bool {
        self.read(|page| page.session.has_function("ui.pass")) == Some(true)
    }

    fn type_text(&self, edit: Edit<'_>) {
        let text = Input::Text(edit.text);
        let place = |range: Option<std::ops::Range<usize>>| range.map(|range| [range.start, range.end].map(|unit| Input::Int(unit as i64)));
        let range = place(edit.range);
        let range = range.as_ref().map_or(&[][..], |range| range);
        if self.0.hands.editor.get().is_none() {
            if edit.kind == 0 || edit.kind == REPEATED_TEXT {
                let repeats = if edit.kind == 0 { 0 } else { HELD };
                let is_upper = edit.text.chars().all(char::is_uppercase);
                self.offer(&edit.text.to_lowercase(), repeats | u32::from(is_upper));
            }
            return;
        }
        match edit.kind {
            0 | REPEATED_TEXT => _ = self.edit(&[&[Input::Int(12), text], range].concat()),
            1 => {
                let end = Input::Int(edit.text.encode_utf16().count() as i64);
                let selected = place(edit.selected).unwrap_or([end, end]);
                self.edit(&[&[Input::Int(14), text], range, &selected].concat());
            }
            2 => _ = self.edit(&[Input::Int(15)]),
            3 => _ = self.edit(&[&[Input::Int(18)], range].concat()),
            4 => _ = self.edit(&[Input::Int(13), text]),
            _ => (),
        }
    }
}

extern "C" fn mouse(kind: u32, x: f32, y: f32, button: u32, clicks: u32, modifiers: u32) {
    if let Some(page) = running() {
        page.pointer(kind, [x.into(), y.into()], button, clicks, modifiers);
    }
}

extern "C" fn scroll(x: f32, y: f32, dx: f32, dy: f32, is_precise: bool, modifiers: u32) {
    if let Some(page) = running() {
        page.scroll([x.into(), y.into()], [dx.into(), dy.into()], is_precise, modifiers);
    }
}

extern "C" fn key(kind: u32, code: u32, modifiers: u32) {
    if kind == 0 && let (Some(page), Some(name)) = (running(), window::key_name(code)) {
        page.key(name, modifiers);
    }
}

fn typed(edit: Edit<'_>) {
    if let Some(page) = running() {
        page.type_text(edit);
    }
}

fn asked(session: u32, question: &[Input<'_>]) -> Option<Vec<u8>> {
    let page = running().filter(|page| page.0.hands.session.get() == session)?;
    page.editor(question)
}

extern "C" fn rect(session: u32, start: u32, end: u32) -> LoomHostRect {
    let answer = if start == NONE {
        asked(session, &[Input::Text("bounds")])
    } else {
        asked(session, &[Input::Int(start.into()), Input::Int(end.into())])
    };
    answer.and_then(|answer| Reader(&answer).frame()).map_or_else(LoomHostRect::default, |frame| {
        let [x, y, w, h] = frame.map(|side| side as f32);
        LoomHostRect { x, y, w, h, found: true }
    })
}

extern "C" fn index(session: u32, x: f32, y: f32) -> u32 {
    let question = [Input::Double(x.into()), Input::Double(y.into()), Input::Null];
    asked(session, &question).and_then(|answer| Reader(&answer).count()).unwrap_or(NONE)
}

pub(super) fn hooks() -> window::Input {
    field::edit_with(typed, rect, index);
    window::Input { mouse, scroll, key }
}
