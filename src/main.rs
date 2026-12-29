use std::{collections::HashSet, fs, io::Write, path::PathBuf};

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
    collapsed: HashSet<PathBuf>,
    show_right: bool,
    backlinks: Vec<PathBuf>,
    status: String,
    search: Entity<InputState>,
    editor: Entity<EditorState>,
    _subs: Vec<Subscription>,
}

impl App {
    fn new(root: PathBuf, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Ara, Enter: yeni not, >: komut"));
        let editor = cx.new(|cx| {
            EditorState::new(window, cx).language("markdown").line_number(true)
        });
        let subs = vec![
            cx.subscribe_in(&search, window, |this, search, event, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    let name = search.read(cx).value().trim().to_string();
                    match name.strip_prefix('>') {
                        Some(cmd) => this.command(cmd.trim(), window, cx),
                        None => this.open_name(&name, window, cx),
                    }
                    search.update(cx, |s, cx| s.set_value("", window, cx));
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
            collapsed: HashSet::new(),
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

    fn command(&mut self, input: &str, window: &mut Window, cx: &mut Context<Self>) {
        let (cmd, arg) = input.split_once(' ').unwrap_or((input, ""));
        let today = chrono::Local::now().format("%Y-%m-%d").to_string();
        match cmd {
            "günlük" => self.open_name(&today, window, cx),
            "sil" => self.delete(window, cx),
            "adlandır" => self.rename(arg.trim(), window, cx),
            "şablon" => self.template(arg.trim(), &today, window, cx),
            _ => self.status = format!("Bilinmeyen komut: {cmd}"),
        }
        cx.notify();
    }

    /// Silinen not kalıcı olarak gitmez, `.trash` klasörüne taşınır.
    fn delete(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = self.current.clone() else { return };
        let trash = self.root.join(".trash");
        let stamp = chrono::Local::now().timestamp_millis();
        let target = trash.join(format!("{}-{stamp}.md", vault::name(&path)));
        if let Err(e) = fs::create_dir_all(&trash).and_then(|_| fs::rename(&path, target)) {
            self.status = format!("Silinemedi: {e}");
            return;
        }
        self.notes = vault::notes(&self.root);
        if let Some(i) = self.tabs.iter().position(|p| p == &path) {
            self.close(i, window, cx);
        }
    }

    fn rename(&mut self, new: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = self.current.clone() else { return };
        let taken = self.notes.iter().any(|p| vault::name(p) == new);
        if new.is_empty() || new.starts_with('.') || new.contains(['/', '\\', ':']) || taken {
            self.status = "Bu ad kullanılamaz".into();
            return;
        }
        let target = path.with_file_name(format!("{new}.md"));
        if target.exists() {
            self.status = "Bu ad kullanılamaz".into();
            return;
        }
        if let Err(e) = fs::rename(&path, &target) {
            self.status = format!("Adlandırılamadı: {e}");
            return;
        }
        let old = vault::name(&path);
        self.notes = vault::notes(&self.root);
        let mut failed = 0;
        for note in &self.notes {
            let Ok(text) = fs::read_to_string(note) else { continue };
            let updated = vault::rename_links(&text, &old, new);
            if updated != text && fs::write(note, updated).is_err() {
                failed += 1;
            }
        }
        for tab in self.tabs.iter_mut().filter(|t| **t == path) {
            *tab = target.clone();
        }
        self.open(target, window, cx);
        if failed > 0 {
            self.status = format!("{failed} notta bağlantı güncellenemedi");
        }
    }

    /// `templates/<ad>.md` içeriğini açık notun sonuna ekler.
    fn template(&mut self, name: &str, today: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = self.current.clone() else { return };
        let source = self.root.join("templates").join(format!("{name}.md"));
        let result = fs::read_to_string(source).and_then(|t| {
            let mut text = self.editor.read(cx).value().to_string();
            text.push_str(&t.replace("{{date}}", today));
            fs::write(&path, &text)
        });
        match result {
            Ok(()) => self.open(path, window, cx),
            Err(e) => self.status = format!("Şablon eklenemedi: {e}"),
        }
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
        let mut files: Vec<Stateful<Div>> = Vec::new();
        let mut seen: HashSet<PathBuf> = HashSet::new();
        for (i, path) in self.notes.iter().enumerate() {
            let rel = path.strip_prefix(&self.root).unwrap_or(path);
            let matches = query.is_empty()
                || rel.to_string_lossy().to_lowercase().contains(&query)
                || fs::read_to_string(path).is_ok_and(|t| t.to_lowercase().contains(&query));
            if !matches {
                continue;
            }
            // Arama sırasında tüm klasörler açık sayılır.
            let mut hidden = false;
            let mut dir = PathBuf::new();
            let mut depth = 0;
            for part in rel.parent().into_iter().flat_map(|p| p.components()) {
                dir.push(part);
                let closed = query.is_empty() && self.collapsed.contains(&dir);
                if !hidden && seen.insert(dir.clone()) {
                    let arrow = if closed { "▸" } else { "▾" };
                    let label = format!("{arrow} {}", part.as_os_str().to_string_lossy());
                    let key = dir.clone();
                    files.push(
                        self.row(("dir", seen.len()), label)
                            .pl(px(8. + 14. * depth as f32))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if !this.collapsed.remove(&key) {
                                    this.collapsed.insert(key.clone());
                                }
                                cx.notify();
                            })),
                    );
                }
                hidden |= closed;
                depth += 1;
            }
            if hidden {
                continue;
            }
            let target = path.clone();
            files.push(
                self.row(("file", i), vault::name(path))
                    .pl(px(8. + 14. * depth as f32))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.open(target.clone(), window, cx)
                    })),
            );
        }

        if query.starts_with('>') {
            for (i, help) in [">günlük", ">adlandır yeni ad", ">sil", ">şablon ad"].iter().enumerate() {
                files.push(self.row(("help", i), help.to_string()));
            }
        }

        let text = self.editor.read(cx).value();
        let shown: &str = if self.current.is_some() { &text } else { "" };
        let outline: Vec<_> = vault::outline(shown)
            .into_iter()
            .map(|h| div().px_2().child(h))
            .collect();
        let tags: Vec<_> = vault::tags(shown)
            .into_iter()
            .enumerate()
            .map(|(i, tag)| {
                let label = format!("#{tag}");
                let value = label.clone();
                self.row(("tag", i), label)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.show_left = true;
                        this.search
                            .update(cx, |s, cx| s.set_value(value.clone(), window, cx));
                        cx.notify();
                    }))
            })
            .collect();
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
            .children(backlinks)
            .child("Etiketler")
            .children(tags)
            .child("Anahat")
            .children(outline);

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
