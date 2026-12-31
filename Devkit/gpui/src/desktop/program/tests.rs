use super::{super::media::tests::exclusive, *};
use gpui::{KeyDownEvent, Keystroke, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, PlatformInput, Pixels, Point, point, px};
use loom_compiler::{Options, libraries::{Libraries, Library}};

type Heard = Rc<RefCell<Vec<String>>>;

struct Told(Heard);

fn shown(args: &[Input<'_>]) -> String {
    args.iter().map(|arg| format!(" {arg:?}")).collect()
}

impl Program for Told {
    fn event(&mut self, page: &Page, name: &str, args: &[Input<'_>]) {
        self.0.borrow_mut().push(format!("{name}{}", shown(args)));
        match name {
            "add" => assert!(page.set("count", Input::Int(5))),
            "later" => {
                let heard = self.0.clone();
                page.after(0.5, move |page| {
                    heard.borrow_mut().push("fired".into());
                    page.set("count", Input::Int(9));
                });
            }
            _ => (),
        }
    }

    fn call(&mut self, page: &Page, call: Call, name: &str, args: &[Input<'_>]) {
        self.0.borrow_mut().push(format!("call {name}{}", shown(args)));
        match name {
            "app.fetch" => {
                let value = Input::Text("no network");
                assert!(page.answer(call, if matches!(args, [Input::Int(1)]) { Ok(Input::Int(7)) } else { Err(value) }));
            }
            "app.room" => page.after(0.1, move |page| assert!([3, 4].iter().all(|&count| page.answer(call, Ok(Input::Int(count)))))),
            _ => assert!(!page.answer(call, Ok(Input::Null))),
        }
    }
}

pub(super) fn film(source: &str, size: [f32; 2], step: impl FnMut(u32, &Page) -> bool) -> (Vec<String>, image::RgbaImage) {
    let _guard = exclusive();
    let mut libraries = Libraries::standard();
    let app = r#"{"name": "app", "functions": [
        {"name": "app.fetch", "parameters": ["id"], "kind": "async", "access": "app"},
        {"name": "app.room", "parameters": [], "kind": "source", "access": "app"},
        {"name": "app.save", "parameters": ["count"], "kind": "action", "access": "app"}
    ]}"#;
    libraries.declare(Library::from_json(app).unwrap());
    let options = Options { trust: loom_compiler::Trust::App, prelude: None, libraries: &libraries, resolver: None, source_id: None, lints: false, pixels: false };
    let bytes = loom_compiler::compile(source, &options).unwrap().document.encoded().unwrap();
    let square = std::env::temp_dir().join(format!("loom-program-{}.png", std::process::id()));
    image::RgbaImage::from_pixel(24, 24, image::Rgba([255, 0, 0, 255])).save(&square).unwrap();
    let path = square.clone();
    let pictures: PictureSource = Rc::new(move |name| (name == "square").then(|| NamedPicture::File { path: path.clone(), scale: 1. }));
    let function = |name, kind| NamedBinding { name, kind, access: Trust::App, min_arguments: 0, max_arguments: 1, replies: &[] };
    let functions = [function("app.fetch", FunctionKind::Async), function("app.room", FunctionKind::Source), function("app.save", FunctionKind::Action)];
    let environment = Environment::new(&[], &[]).unwrap();
    let document = Document { bytes: &bytes, trust: Trust::App, is_dark: false, is_right_to_left: false, background: None, glass: None, state: &[], functions: &functions, environment, pictures, models: Vec::new(), sounds: None, fonts: None };
    let heard = Heard::default();
    let picture = picture(document, size, 1., Told(heard.clone()), step).unwrap();
    std::fs::remove_file(square).unwrap();
    (heard.take(), picture)
}

fn at(x: f32, y: f32) -> Point<Pixels> {
    point(px(x), px(y))
}

fn click(page: &Page, x: f32, y: f32) {
    let (button, position, modifiers) = (MouseButton::Left, at(x, y), Modifiers::default());
    page.input(PlatformInput::MouseDown(MouseDownEvent { button, position, modifiers, click_count: 1, first_mouse: false }));
    page.input(PlatformInput::MouseUp(MouseUpEvent { button, position, modifiers, click_count: 1 }));
}

fn press(page: &Page, name: &'static str) {
    let keystroke = Keystroke::parse(name).unwrap();
    page.input(PlatformInput::KeyDown(KeyDownEvent { keystroke, is_held: false, prefer_character_input: false }));
}

#[test]
fn a_program_opens_a_page_hears_it_and_draws_its_picture() {
    let source = r#"
        state count = 0
        VStack(spacing: 0) {
            Rect().fill(count == 5 ? .green : .blue).frame(width: 100, height: 60).onTap { emit("add", 2) }
            Image("square").frame(width: 24, height: 24)
        }
    "#;
    let mut colors = Vec::new();
    let (heard, picture) = film(source, [100., 100.], |index, page| {
        colors.push(page.read(|page| page.session.state().len()));
        if index == 0 {
            click(page, 50., 30.);
        }
        index == 0
    });
    assert_eq!(heard, ["add Int(2)"]);
    assert_eq!(colors, [Some(1), Some(1)]);
    assert_eq!(picture.dimensions(), (100, 100));
    let [red, green, blue, _] = picture.get_pixel(50, 40).0;
    assert!(green > red && green > blue, "{red} {green} {blue}");
    assert_eq!(picture.get_pixel(50, 80).0, [255, 0, 0, 255]);
}

#[test]
fn a_timer_of_a_program_runs_on_the_clock_of_its_picture() {
    let source = r#"
        state count = 0
        Rect().fill(count == 9 ? .green : .blue).frame(width: 40, height: 40).onTap { emit("later") }
    "#;
    let mut seen = Vec::new();
    let (heard, _) = film(source, [40., 40.], |index, page| {
        match index {
            0 => click(page, 20., 20.),
            1 => page.wait(0.4),
            2 => page.wait(0.2),
            _ => return false,
        }
        seen.push(page.0.view.get().now);
        true
    });
    assert_eq!(heard, ["later", "fired"]);
    assert_eq!(seen, [0., 0., 0.4]);
}

#[test]
fn typing_reaches_the_field_and_keys_reach_the_document() {
    let source = r#"
        state text = ""
        on key(name) { emit("key", name) }
        VStack(spacing: 0) {
            TextField("Name", text: $text).frame(width: 200, height: 40).onChange { emit("typed", newValue) }
            Rect().fill(.blue).frame(width: 200, height: 40)
        }
    "#;
    let (heard, _) = film(source, [200., 80.], |index, page| {
        match index {
            0 => press(page, "down"),
            1 => click(page, 20., 20.),
            2 => ["h", "i", "backspace"].into_iter().for_each(|key| press(page, key)),
            _ => return false,
        }
        true
    });
    assert_eq!(heard, [r#"key Text("down")"#, r#"typed Text("h")"#, r#"typed Text("hi")"#, r#"typed Text("h")"#]);
}

#[test]
fn a_program_answers_the_functions_of_a_page() {
    let source = r#"
        import app
        state room = 0 from app.room()
        on load() {
            app.save(room)
            let good = await app.fetch(1)
            emit("good", good)
            try { await app.fetch(2) } catch reason { emit("bad", reason) }
        }
        Rect().fill(.blue).frame(width: 40, height: 40)
    "#;
    let mut rooms = Vec::new();
    let (heard, _) = film(source, [40., 40.], |index, page| {
        rooms.push(page.read(|page| format!("{:?}", page.session.state()[0])).unwrap());
        match index {
            0 => page.wait(0.2),
            1 => assert!(page.handle("load", &[]) && !page.handle("missing", &[]) && !page.set("missing", Input::Null)),
            _ => return false,
        }
        true
    });
    assert_eq!(rooms, ["Int(0)", "Int(4)", "Int(4)"]);
    let known = ["call app.room", "call app.save Int(4)", "call app.fetch Int(1)", "good Int(7)", "call app.fetch Int(2)", r#"bad Text("no network")"#];
    assert_eq!(heard, known);
}

#[test]
fn a_click_opens_a_search_field_and_tab_leaves_it() {
    let source = r#"
        state query = ""
        state name = ""
        VStack(spacing: 0) {
            SearchField("Search", text: $query).id("find").frame(width: 200, height: 40).onChange { emit("query", newValue) }
            TextField("Name", text: $name).frame(width: 200, height: 40).onChange { emit("name", newValue) }
        }
    "#;
    let (heard, _) = film(source, [200., 80.], |index, page| {
        match index {
            0 => click(page, 100., 20.),
            1 => press(page, "a"),
            2 => press(page, "tab"),
            3 => press(page, "b"),
            _ => return false,
        }
        true
    });
    assert_eq!(heard, [r#"query Text("a")"#, r#"name Text("b")"#]);
}

#[test]
fn fields_are_measured_with_their_text() {
    let source = r#"
        state about = "one"
        state find = ""
        VStack(spacing: 0, alignment: .leading) {
            TextField("About", text: $about).lineLimit(4).frame(width: 120).id("about")
            TokenField("To", text: $find, tokens: [["id": 1, "title": "Alice"], ["id": 2, "title": "Somebody With A Long Name"]]).frame(width: 160).id("tokens")
        }
    "#;
    let mut heights = Vec::new();
    film(source, [200., 300.], |index, page| {
        heights.push(["about", "tokens"].map(|id| page.visible(id).unwrap()[3]));
        index == 0 && page.set("about", Input::Text("one\ntwo\nthree"))
    });
    assert!(heights[1][0] > heights[0][0] * 2., "{heights:?}");
    assert!(heights[0][1] > 40., "{heights:?}");
}

#[test]
fn an_element_is_tapped_by_its_name_or_the_reason_is_told() {
    let source = r#"
        Rect().fill(.blue).frame(width: 40, height: 40).id("box").onTap { emit("tapped") }
    "#;
    let mut seen = Vec::new();
    let (heard, _) = film(source, [40., 40.], |index, page| {
        if index == 0 {
            seen.push((page.visible("box").unwrap(), page.tap("none").unwrap_err()));
            page.tap("box").unwrap();
        }
        index == 0
    });
    assert_eq!(seen, [([0., 0., 40., 40.], "cannot tap #none: no element has this id".into())]);
    assert_eq!(heard, ["tapped"]);
}

#[test]
fn a_picture_leaves_out_a_page_that_holds_a_secret() {
    let source = r#"
        VStack(spacing: 0) {
            Rect().fill(.blue).frame(width: 200, height: 40)
            TextField("Password").secure(true).secretField("password").frame(width: 200, height: 40)
            TextField("Name").frame(width: 200, height: 40)
        }
    "#;
    let colors = |steps: &[&dyn Fn(&Page)]| {
        let (_, picture) = film(source, [200., 120.], |index, page| {
            steps.get(index as usize).inspect(|step| step(page)).is_some()
        });
        picture.pixels().collect::<std::collections::HashSet<_>>().len()
    };
    let (secret, name, letter) = (|page: &Page| click(page, 100., 60.), |page: &Page| click(page, 100., 100.), |page: &Page| press(page, "a"));
    assert!(colors(&[]) > 1);
    assert_eq!(colors(&[&secret]), 1);
    assert_eq!(colors(&[&secret, &letter, &name]), 1);
    assert!(colors(&[&secret, &name]) > 1);
}

#[test]
fn letters_without_a_field_are_not_keys_of_the_page_and_held_keys_are_named_as_documented() {
    let source = r#"
        on key(name, modifiers) { emit("key", name, modifiers) }
        Rect().fill(.blue).frame(width: 40, height: 40)
    "#;
    let (heard, _) = film(source, [40., 40.], |index, page| {
        if index == 0 {
            ["a", "7", "enter", "ctrl-k", "ctrl-shift-left", "alt-down"].into_iter().for_each(|key| press(page, key));
        }
        index == 0
    });
    let known = [r#"key Text("return") List([])"#, r#"key Text("k") List([Text("ctrl")])"#, r#"key Text("left") List([Text("shift"), Text("ctrl")])"#, r#"key Text("down") List([Text("option")])"#];
    assert_eq!(heard, known);
}

#[test]
fn the_background_is_a_color_of_the_program_or_of_the_page() {
    let corner = |source: &str| film(source, [20., 20.], |_, _| false).1.get_pixel(1, 1).0;
    let page = |color: &str| format!("meta background = \"{color}\"\nRect().fill(.clear).frame(width: 4, height: 4)");
    let usual = corner("Rect().fill(.clear).frame(width: 4, height: 4)");
    assert_eq!(corner(&page("#ff8800")), [255, 136, 0, 255]);
    assert_eq!([corner(&page("clear")), corner(&page("nothing like it")), corner(&page("background"))], [usual; 3]);
    assert_ne!(corner(&page("accent")), usual);
    let halves = corner(&page("#ff8800@0.5"));
    assert!((0..3).all(|part| (f64::from(halves[part]) - (f64::from(usual[part]) + f64::from([255, 136, 0][part])) / 2.).abs() <= 1.), "{halves:?} {usual:?}");
}

#[test]
fn return_that_nothing_takes_goes_to_the_handler_the_page_names() {
    let source = r#"
        meta returnKey = "submit"
        state text = ""
        on submit() { emit("submitted", text) }
        TextField("Name", text: $text).frame(width: 200, height: 40)
    "#;
    let (heard, _) = film(source, [200., 80.], |index, page| {
        match index {
            0 => press(page, "enter"),
            1 => click(page, 20., 20.),
            2 => ["h", "enter"].into_iter().for_each(|key| press(page, key)),
            _ => return false,
        }
        true
    });
    assert_eq!(heard, [r#"submitted Text("")"#, r#"submitted Text("h")"#]);
}

#[test]
fn a_page_that_declines_focus_keeps_the_keys_to_itself() {
    let source = r#"
        meta acceptsFocus = false
        state text = ""
        on key(name) { emit("key", name) }
        TextField("Name", text: $text).frame(width: 200, height: 40).onChange { emit("typed", newValue) }
    "#;
    let (heard, _) = film(source, [200., 80.], |index, page| {
        match index {
            0 => click(page, 20., 20.),
            1 => ["h", "enter"].into_iter().for_each(|key| press(page, key)),
            _ => return false,
        }
        true
    });
    assert_eq!(heard, [r#"key Text("return")"#]);
}
