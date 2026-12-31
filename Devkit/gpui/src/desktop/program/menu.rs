use super::{super::window, Input, Page, input::{COMMAND, CONTROL, Reader, SHIFT, documented, point}};
use loom_bridge::{ElementKind, Point, Size, UnicodeMenuText, Misspelled, commands::{control, typing}, edit_menu::{Correction, EditChoice, EditCommand, EditMenus, EditOffer}, with_page};

const FIELDS: [ElementKind; 5] =
    [ElementKind::TextField, ElementKind::SearchField, ElementKind::TokenField, ElementKind::CodeField, ElementKind::TimePicker];

const MOVED: u32 = 0;
const PRESSED: u32 = 1;
const RELEASED: u32 = 2;

pub(super) struct Guessed {
    at: [f64; 2],
    word: Misspelled,
}

fn spot([x, y]: [f64; 2]) -> Point {
    Point { x, y }
}

impl Page {
    pub(super) fn shows_menu(&self) -> bool {
        self.menus(|menus| menus.open().is_some()) == Some(true)
    }

    fn menus<T>(&self, work: impl FnOnce(&mut EditMenus) -> T) -> Option<T> {
        with_page(self.0.id, |page| work(page.edit_menus()))
    }

    pub(super) fn field_under(&self, at: [f64; 2]) -> Option<i64> {
        let found = with_page(self.0.id, |page| {
            let field = FIELDS.iter().find_map(|&kind| page.field_at(kind as u8, spot(at)).ok()?)?;
            let (_, menu) = page.menu_hits(spot(at), None).ok()?;
            let owner = menu.and_then(|hit| Some(page.snapshot().ok()?.session.instances().get(hit.instance as usize)?.identity.0));
            (owner != Some(field)).then_some(field as i64)
        });
        found?
    }

    fn unit_under(&self, at: [f64; 2]) -> Option<u32> {
        let [x, y] = point(at);
        Reader(&self.editor(&[x, y, Input::Null])?).count()
    }

    fn is_selected(&self, field: i64, at: [f64; 2]) -> bool {
        let [start, end] = self.0.hands.selected.get();
        let is_edited = self.0.hands.editor().is_some_and(|editor| editor.field == field);
        is_edited && self.unit_under(at).is_some_and(|index| (start..end).contains(&index))
    }

    pub(super) fn press_menu(&self, at: [f64; 2], modifiers: u32) {
        self.0.hands.pointer.set(Some(at));
        if let Some(field) = self.field_under(at) {
            if !self.is_selected(field, at) {
                self.focus(Input::Null, at, 0, false);
            }
            return self.open_edits(at, self.unit_under(at));
        }
        if loom_bridge::selected_text(self.0.id).is_some() {
            if let Some(offer) = with_page(self.0.id, |page| page.copy_offer()) {
                self.show_menu(at, offer);
            }
            return;
        }
        let [x, y] = point(at);
        self.touch(at, modifiers, &[Input::Int(control::CONTEXT_MENU), x, y]);
    }

    pub(super) fn open_menu_at_caret(&self) {
        let caret = self.0.hands.caret.get();
        if self.0.hands.editor().is_some() {
            return self.open_edits([caret[0], caret[1] + caret[3]], None);
        }
        let middle = with_page(self.0.id, |page| {
            let focused = page.focused_identity()?;
            let instance = page.snapshot().ok()?.session.instances().iter().position(|instance| instance.identity == focused)?;
            let frame = page.visible_frame(instance as u32, None, Some(0.)).ok()??;
            Some([frame.x + frame.width / 2., frame.y + frame.height / 2.])
        });
        if let Some(at) = middle.flatten() {
            let [x, y] = point(at);
            self.touch(at, 0, &[Input::Int(control::CONTEXT_MENU), x, y]);
        }
    }

    fn open_edits(&self, at: [f64; 2], unit: Option<u32>) {
        let unit = unit.unwrap_or(self.0.hands.selected.get()[1]);
        let word = self.misspelled_at(unit as usize);
        self.0.guessed.replace(word.map(|word| Guessed { at, word }));
        if self.0.guessed.borrow().is_some() { self.offer_guesses() } else { self.show_edits(at, None) }
    }

    pub(super) fn offer_guesses(&self) {
        let view = self.0.view.get();
        let Some(Guessed { at, word }) = self.0.guessed.take() else { return };
        match word.correction(Correction::guesses_in(view.size[1]), view.is_capturing) {
            Some(correction) => self.show_edits(at, Some(correction)),
            None => {
                self.0.guessed.replace(Some(Guessed { at, word }));
                window::loom_host_wake(1. / 60.);
            }
        }
    }

    fn show_edits(&self, at: [f64; 2], correction: Option<Correction>) {
        let offer = with_page(self.0.id, |page| {
            let field = page.focused_identity()?;
            page.edit_offer(field, page.field_edit()?, correction).ok()
        });
        if let Some(offer) = offer.flatten() {
            self.show_menu(at, offer);
        }
    }

    fn show_menu(&self, at: [f64; 2], offer: EditOffer) {
        if window::open_edit_menu(self.0.id, spot(at), offer) {
            self.changed();
        }
    }

    pub(super) fn point_at_menu(&self, kind: u32, at: [f64; 2]) {
        let choice = self.menus(|menus| match kind {
            MOVED => {
                menus.point_at(spot(at));
                None
            }
            PRESSED => {
                menus.point_at(spot(at));
                menus.press(spot(at));
                None
            }
            RELEASED => menus.release(spot(at)),
            _ => None,
        });
        self.changed();
        self.choose(choice.flatten());
    }

    pub(super) fn press_menu_key(&self, name: &str) {
        let choice = self.menus(|menus| menus.key(&UnicodeMenuText, documented(name)));
        self.changed();
        self.choose(choice.and_then(Result::ok).flatten());
    }

    pub(super) fn type_in_menu(&self, text: &str) {
        let now = self.0.view.get().now;
        self.menus(|menus| menus.type_text(&UnicodeMenuText, text, now));
        self.changed();
    }

    pub(super) fn resize_menu(&self, [width, height]: [f32; 2]) {
        self.menus(|menus| menus.resize(Size { width: width.into(), height: height.into() }));
    }

    pub(super) fn choose_row(&self, row: usize) {
        let choice = self.menus(|menus| menus.choose(row));
        self.changed();
        self.choose(choice.flatten());
    }

    fn choose(&self, choice: Option<EditChoice>) {
        const EDITS: u32 = CONTROL | COMMAND;
        let Some(EditChoice { command, correction }) = choice else { return };
        if let Some(Correction { range, word, .. }) = correction
            && self.shown_units(range.clone()) == Some(word.clone())
        {
            let range = [range.start, range.end].map(|unit| Input::Int(unit as i64));
            match &command {
                EditCommand::Guess(guess) => _ = self.edit(&[&[Input::Int(typing::TEXT), Input::Text(guess)], &range[..]].concat()),
                EditCommand::IgnoreSpelling | EditCommand::LearnSpelling => self.accept_word(&word, command == EditCommand::LearnSpelling),
                _ => (),
            }
        }
        match command {
            EditCommand::Undo => self.key("z", EDITS),
            EditCommand::Redo => self.key("z", EDITS | SHIFT),
            EditCommand::Cut => self.key("x", EDITS),
            EditCommand::Copy => self.key("c", EDITS),
            EditCommand::SelectAll => self.key("a", EDITS),
            EditCommand::Delete => self.key("delete", 0),
            EditCommand::Paste => window::loom_host_paste(false),
            _ => (),
        }
    }
}
