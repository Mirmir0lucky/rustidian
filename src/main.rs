use std::{fs, io::Write, path::PathBuf};

use gpui_kit::component::input::{Editor, EditorState, Input, InputEvent, InputState};
use gpui_kit::component::{Theme, ThemeMode};
use gpui_kit::*;

mod updater;
mod vault;

const RIBBON: u32 = 0x14181b;
const SIDE: u32 = 0x1a1f23;
const MAIN: u32 = 0x20262b;
const HOVER: u32 = 0x2c353b;
const TEXT: u32 = 0xd8dee3;

struct App {
    root: PathBuf,
    notes: Vec<PathBuf>,
    current: Option<PathBuf>,
    tabs: Vec<PathBuf>,
    show_left: bool,
    show_right: bool,
    backlinks: Vec<PathBuf>,
    status: String,
    search: Entity<InputState>,
    editor: Entity<EditorState>,
    _subs: Vec<Subscription>,
}

impl App {
    fn new(root: PathBuf, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Ara / Enter: yeni not"));
        let editor = cx.new(|cx| {
            EditorState::new(window, cx).language("markdown").line_number(true)
        });
        let subs = vec![
            cx.subscribe_in(&search, window, |this, search, event, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    let name = search.read(cx).value().trim().to_string();
                    this.open_name(&name, window, cx);
                }
                cx.notify();
            }),
            cx.subscribe(&editor, |this, editor, event: &InputEvent, cx| {
                if !matches!(event, InputEvent::Change) {
                    return;
                }
                if let Some(path) = &this.current {
                    let text = editor.read(cx).value();
                    this.status = match fs::write(path, text.as_bytes()) {
                        Ok(()) => "Kaydedildi".into(),
                        Err(e) => format!("Kaydedilemedi: {e}"),
                    };
                    cx.notify();
                }
            }),
        ];
        Self {
            notes: vault::notes(&root),
            root,
            current: None,
            tabs: Vec::new(),
            show_left: true,
            show_right: true,
            backlinks: Vec::new(),
            status: String::new(),
            search,
            editor,
            _subs: subs,
        }
    }

    fn open(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let text = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) => {
                self.status = format!("Okunamadı: {e}");
                cx.notify();
                return;
            }
        };
        let target = vault::name(&path);
        self.backlinks = self
            .notes
            .iter()
            .filter(|p| {
                fs::read_to_string(p).is_ok_and(|t| vault::links(&t).contains(&target))
            })
            .cloned()
            .collect();
        if !self.tabs.contains(&path) {
            self.tabs.push(path.clone());
        }
        self.current = Some(path);
        self.status.clear();
        self.editor.update(cx, |state, cx| state.set_value(text, window, cx));
        cx.notify();
    }

    /// Ada göre açar, yoksa vault kökünde oluşturur.
    fn open_name(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        if name.is_empty() || name.starts_with('.') || name.contains(['/', '\\', ':']) {
            return;
        }
        if let Some(path) = self.notes.iter().find(|p| vault::name(p) == name).cloned() {
            return self.open(path, window, cx);
        }
        let path = self.root.join(format!("{name}.md"));
        let created = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .and_then(|mut f| f.flush());
        match created {
            Ok(()) => {
                self.notes = vault::notes(&self.root);
                self.open(path, window, cx);
            }
            Err(e) => {
                self.status = format!("Oluşturulamadı: {e}");
                cx.notify();
            }
        }
    }

    fn close(&mut self, i: usize, window: &mut Window, cx: &mut Context<Self>) {
        if i >= self.tabs.len() {
            return;
        }
        let closed = self.tabs.remove(i);
        if self.current.as_ref() == Some(&closed) {
            self.current = None;
            self.backlinks.clear();
            let next = self.tabs.get(i).or(self.tabs.last()).cloned();
            if let Some(next) = next {
                self.open(next, window, cx);
            }
        }
        cx.notify();
    }

    fn row(&self, id: (&'static str, usize), label: String) -> Stateful<Div> {
        div()
            .id(id)
            .px_2()
            .py_1()
            .rounded_md()
            .cursor_pointer()
            .hover(|s| s.bg(rgb(HOVER)))
            .child(label)
    }
}

impl Render for App {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let query = self.search.read(cx).value().to_lowercase();
        let files: Vec<_> = self
            .notes
            .iter()
            .filter(|p| {
                let rel = p.strip_prefix(&self.root).unwrap_or(p).to_string_lossy();
                query.is_empty()
                    || rel.to_lowercase().contains(&query)
                    || fs::read_to_string(p).is_ok_and(|t| t.to_lowercase().contains(&query))
            })
            .enumerate()
            .map(|(i, path)| {
                let rel = path.strip_prefix(&self.root).unwrap_or(path).with_extension("");
                let path = path.clone();
                self.row(("file", i), rel.display().to_string())
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.open(path.clone(), window, cx)
                    }))
            })
            .collect();

        let text = self.editor.read(cx).value();
        let links = if self.current.is_some() { vault::links(&text) } else { Vec::new() };
        let links: Vec<_> = links
            .into_iter()
            .enumerate()
            .map(|(i, name)| {
                self.row(("link", i), name.clone())
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.open_name(&name, window, cx)
                    }))
            })
            .collect();
        let backlinks: Vec<_> = self
            .backlinks
            .iter()
            .enumerate()
            .map(|(i, path)| {
                let path = path.clone();
                self.row(("back", i), vault::name(&path))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.open(path.clone(), window, cx)
                    }))
            })
            .collect();

        let tabs: Vec<_> = self
            .tabs
            .iter()
            .enumerate()
            .map(|(i, path)| {
                let active = self.current.as_ref() == Some(path);
                let path = path.clone();
                div()
                    .id(("tab", i))
                    .flex()
                    .gap_2()
                    .px_3()
                    .py_1()
                    .cursor_pointer()
                    .bg(rgb(if active { MAIN } else { SIDE }))
                    .child(vault::name(&path))
                    .child(div().id(("close", i)).child("×").on_click(cx.listener(
                        move |this, _, window, cx| {
                            cx.stop_propagation();
                            this.close(i, window, cx)
                        },
                    )))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.open(path.clone(), window, cx)
                    }))
            })
            .collect();

        let status = format!(
            "{}   {} geri bağlantı   {} kelime   {} karakter",
            self.status,
            self.backlinks.len(),
            if self.current.is_some() { text.split_whitespace().count() } else { 0 },
            if self.current.is_some() { text.chars().count() } else { 0 },
        );

        let ribbon = div()
            .flex()
            .flex_col()
            .items_center()
            .gap_2()
            .w(px(44.))
            .h_full()
            .py_2()
            .bg(rgb(RIBBON))
            .child(self.row(("ribbon", 0), "◧".into()).on_click(cx.listener(|this, _, _, cx| {
                this.show_left = !this.show_left;
                cx.notify();
            })))
            .child(self.row(("ribbon", 1), "+".into()).on_click(cx.listener(
                |this, _, window, cx| {
                    let name = (1..)
                        .map(|n| format!("Adsız {n}"))
                        .find(|name| !this.notes.iter().any(|p| &vault::name(p) == name))
                        .unwrap_or_default();
                    this.open_name(&name, window, cx);
                },
            )))
            .child(self.row(("ribbon", 2), "◨".into()).on_click(cx.listener(|this, _, _, cx| {
                this.show_right = !this.show_right;
                cx.notify();
            })));

        let left = div()
            .flex()
            .flex_col()
            .gap_2()
            .w(px(250.))
            .h_full()
            .p_2()
            .bg(rgb(SIDE))
            .child(Input::new(&self.search))
            .child(div().id("files").flex_1().overflow_y_scroll().children(files));

        let center = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .h_full()
            .bg(rgb(MAIN))
            .child(div().id("tabs").flex().bg(rgb(SIDE)).overflow_x_scroll().children(tabs))
            .child(
                div().flex_1().min_h_0().p_2().child(match self.current {
                    Some(_) => Editor::new(&self.editor).h_full().into_any_element(),
                    None => div().child("Bir not seç veya + ile oluştur").into_any_element(),
                }),
            )
            .child(div().flex().justify_end().px_3().text_xs().child(status));

        let right = div()
            .id("side")
            .w(px(230.))
            .h_full()
            .p_2()
            .bg(rgb(SIDE))
            .overflow_y_scroll()
            .child("Bağlantılar")
            .children(links)
            .child("Geri bağlantılar")
            .children(backlinks);

        div()
            .flex()
            .size_full()
            .text_sm()
            .text_color(rgb(TEXT))
            .child(ribbon)
            .children(self.show_left.then_some(left))
            .child(center)
            .children(self.show_right.then_some(right))
    }
}

fn main() {
    updater::spawn();
    let root: PathBuf = std::env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| ".".into());

    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(move |cx| {
            gpui_kit::init(cx);
            Theme::change(ThemeMode::Dark, None, cx);
            gpui_kit::open_window(WindowOptions::default(), cx, |window, cx| {
                cx.new(|cx| App::new(root, window, cx))
            })
            .expect("pencere açılamadı");
        });
}
