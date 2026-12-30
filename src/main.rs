#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::{collections::HashSet, fs, io::Write, path::PathBuf};

use gpui_kit::component::input::{Editor, EditorState, Input, InputEvent, InputState};
use gpui_kit::component::text::TextView;
use gpui_kit::component::{Theme, ThemeMode};
use gpui_kit::*;

actions!(rustidian, [QuickSwitch, CommandPalette]);

#[derive(Clone)]
enum Choice {
    Note(PathBuf),
    Command(&'static str),
}

mod board;
mod updater;
mod vault;

const RIBBON: u32 = 0x14181b;
const SIDE: u32 = 0x1a1f23;
const MAIN: u32 = 0x20262b;
const HOVER: u32 = 0x2c353b;
const TEXT: u32 = 0xd8dee3;

struct Rustidian {
    root: PathBuf,
    notes: Vec<PathBuf>,
    current: Option<PathBuf>,
    tabs: Vec<PathBuf>,
    reading: bool,
    split: bool,
    table: bool,
    graph: bool,
    board: bool,
    cards: std::collections::HashMap<String, (f32, f32)>,
    drag: Option<(String, Point<Pixels>)>,
    /// Açık notun diskte bilinen son hali.
    disk: String,
    light: bool,
    /// Some(true): komut paleti, Some(false): hızlı geçiş.
    palette: Option<bool>,
    query: Entity<InputState>,
    show_left: bool,
    collapsed: HashSet<PathBuf>,
    show_right: bool,
    backlinks: Vec<PathBuf>,
    status: String,
    search: Entity<InputState>,
    editor: Entity<EditorState>,
    _subs: Vec<Subscription>,
}

impl Rustidian {
    fn new(root: PathBuf, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Ara, Enter: yeni not, >: komut"));
        let editor = cx.new(|cx| {
            EditorState::new(window, cx).language("markdown").line_number(true)
        });
        let query = cx.new(|cx| InputState::new(window, cx).placeholder("Ara, Enter: ilk sonuç"));
        search.update(cx, |s, cx| s.focus(window, cx));
        let subs = vec![
            cx.subscribe_in(&query, window, |this, _, event, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    if let Some((_, choice)) = this.choices(cx).into_iter().next() {
                        this.pick(choice, window, cx);
                    }
                }
                cx.notify();
            }),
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
                        Ok(()) => {
                            this.disk = text.to_string();
                            "Kaydedildi".into()
                        }
                        Err(e) => format!("Kaydedilemedi: {e}"),
                    };
                    cx.notify();
                }
            }),
        ];
        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_secs(2))
                    .await;
                if this.update_in(cx, |this, window, cx| this.refresh(window, cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
        Self {
            notes: vault::notes(&root),
            root,
            current: None,
            tabs: Vec::new(),
            reading: false,
            split: false,
            table: false,
            graph: false,
            board: false,
            cards: board::load(&root),
            drag: None,
            disk: String::new(),
            light: false,
            palette: None,
            query,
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
        let relative = path
            .strip_prefix(&self.root)
            .unwrap_or(&path)
            .with_extension("")
            .to_string_lossy()
            .replace('\\', "/");
        self.backlinks = self
            .notes
            .iter()
            .filter(|p| {
                fs::read_to_string(p).is_ok_and(|t| vault::links(&t).iter().any(|l| *l == target || *l == relative))
            })
            .cloned()
            .collect();
        if !self.tabs.contains(&path) {
            self.tabs.push(path.clone());
        }
        self.current = Some(path);
        self.disk = text.clone();
        self.status.clear();
        self.editor.update(cx, |state, cx| state.set_value(text, window, cx));
        cx.notify();
    }

    /// Ada göre açar, yoksa vault kökünde oluşturur.
    fn open_name(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        // `klasör/not` yazılabilir; gizli ya da boş parçalar (`..` dahil) reddedilir.
        if name.split('/').any(|p| p.is_empty() || p.starts_with('.') || p.contains(['\\', ':'])) {
            return;
        }
        let exact = self.root.join(format!("{name}.md"));
        let found = self
            .notes
            .iter()
            .find(|p| **p == exact || (!name.contains('/') && vault::name(p) == name));
        if let Some(path) = found.cloned() {
            return self.open(path, window, cx);
        }
        let path = self.root.join(format!("{name}.md"));
        let created = fs::create_dir_all(path.parent().unwrap_or(&self.root))
            .and_then(|_| fs::OpenOptions::new().write(true).create_new(true).open(&path))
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
            "imle" => self.bookmark(),
            "rastgele" => {
                let seed = chrono::Local::now().timestamp_subsec_nanos() as usize;
                if let Some(path) = self.notes.get(seed % self.notes.len().max(1)).cloned() {
                    self.open(path, window, cx);
                }
            }
            "kopyala" => self.duplicate(window, cx),
            "oku" => self.reading = !self.reading,
            "böl" => self.split = !self.split,
            "tablo" => self.table = !self.table,
            "graf" => self.graph = !self.graph,
            "tuval" => self.board = !self.board,
            "tema" => {
                self.light = !self.light;
                let mode = if self.light { ThemeMode::Light } else { ThemeMode::Dark };
                Theme::change(mode, Some(window), cx);
            }
            "eşitle" => self.sync(window, cx),
            "sol" => self.show_left = !self.show_left,
            "sağ" => self.show_right = !self.show_right,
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
        self.move_bookmark(&vault::name(&path), None);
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
        let relative = |p: &std::path::Path| {
            p.strip_prefix(&self.root)
                .unwrap_or(p)
                .with_extension("")
                .to_string_lossy()
                .replace('\\', "/")
        };
        let (old_path, new_path) = (relative(&path), relative(&target));
        self.notes = vault::notes(&self.root);
        // Aynı adlı başka not varsa yalın `[[ad]]` bağlantıları ona ait olabilir.
        let unique = !self.notes.iter().any(|p| vault::name(p) == old);
        let mut failed = 0;
        for note in &self.notes {
            let Ok(text) = fs::read_to_string(note) else { continue };
            let mut updated = vault::rename_links(&text, &old_path, &new_path);
            if unique {
                updated = vault::rename_links(&updated, &old, new);
            }
            if updated != text && fs::write(note, updated).is_err() {
                failed += 1;
            }
        }
        for tab in self.tabs.iter_mut().filter(|t| **t == path) {
            *tab = target.clone();
        }
        self.open(target, window, cx);
        self.move_bookmark(&old, Some(new));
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

    fn toggle_palette(&mut self, commands: bool, window: &mut Window, cx: &mut Context<Self>) {
        let close = self.palette == Some(commands);
        self.palette = (!close).then_some(commands);
        let target = if close { &self.search } else { &self.query };
        target.update(cx, |s, cx| {
            s.set_value("", window, cx);
            s.focus(window, cx);
        });
        cx.notify();
    }

    fn choices(&self, cx: &App) -> Vec<(String, Choice)> {
        let query = self.query.read(cx).value().to_lowercase();
        let all: Vec<(String, Choice)> = if self.palette == Some(true) {
            [
                ("Günlük notu aç", "günlük"),
                ("Okuma modunu aç/kapat", "oku"),
                ("Yan yana önizleme", "böl"),
                ("Özellik tablosu", "tablo"),
                ("Grafik görünümü", "graf"),
                ("Yer imine ekle/çıkar", "imle"),
                ("Rastgele not", "rastgele"),
                ("Notun kopyasını oluştur", "kopyala"),
                ("Tuval", "tuval"),
                ("Açık/koyu tema", "tema"),
                ("Git ile eşitle", "eşitle"),
                ("Sol paneli aç/kapat", "sol"),
                ("Sağ paneli aç/kapat", "sağ"),
                ("Açık notu sil (.trash)", "sil"),
            ]
            .into_iter()
            .map(|(label, cmd)| (label.to_string(), Choice::Command(cmd)))
            .collect()
        } else {
            self.notes
                .iter()
                .map(|p| {
                    let rel = p.strip_prefix(&self.root).unwrap_or(p).with_extension("");
                    (rel.display().to_string(), Choice::Note(p.clone()))
                })
                .collect()
        };
        all.into_iter()
            .filter(|(label, _)| label.to_lowercase().contains(&query))
            .take(20)
            .collect()
    }

    fn pick(&mut self, choice: Choice, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(commands) = self.palette {
            self.toggle_palette(commands, window, cx);
        }
        match choice {
            Choice::Note(path) => self.open(path, window, cx),
            Choice::Command(cmd) => self.command(cmd, window, cx),
        }
    }

    fn color(&self, hex: u32) -> Rgba {
        rgb(if self.light { !hex & 0x00ff_ffff } else { hex })
    }

    /// Vault bir git deposuysa commit, pull ve push yapar.
    /// Editör bu sırada üzerine yazmasın diye bilerek arayüzü bekletir.
    fn sync(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let git = |args: &[&str]| {
            std::process::Command::new("git")
                .args(args)
                .current_dir(&self.root)
                .env("GIT_TERMINAL_PROMPT", "0")
                .output()
                .is_ok_and(|o| o.status.success())
        };
        let ok = git(&["add", "-A"])
            && (git(&["diff", "--cached", "--quiet"]) || git(&["commit", "-m", "rustidian eşitleme"]))
            && (git(&["pull", "--rebase"]) || {
                git(&["rebase", "--abort"]);
                false
            })
            && git(&["push"]);
        self.notes = vault::notes(&self.root);
        if let Some(path) = self.current.clone() {
            if path.exists() {
                self.open(path, window, cx);
            } else if let Some(i) = self.tabs.iter().position(|p| p == &path) {
                self.close(i, window, cx);
            }
        }
        self.status = if ok { "Eşitlendi" } else { "Eşitleme başarısız" }.into();
    }

    /// Tüm notların özelliklerini Markdown tablosu olarak verir.
    fn property_table(&self) -> String {
        let rows: Vec<(String, Vec<(String, String)>)> = self
            .notes
            .iter()
            .map(|p| {
                let text = fs::read_to_string(p).unwrap_or_default();
                (vault::name(p), vault::properties(&text))
            })
            .filter(|(_, props)| !props.is_empty())
            .collect();
        let mut keys: Vec<&String> = rows.iter().flat_map(|r| r.1.iter().map(|p| &p.0)).collect();
        keys.sort();
        keys.dedup();
        let cell = |v: &str| v.replace('|', "\\|");
        let mut out = String::from("| Not |");
        for key in &keys {
            out.push_str(&format!(" {} |", cell(key)));
        }
        out.push_str("\n|---|");
        out.push_str(&"---|".repeat(keys.len()));
        for (name, props) in &rows {
            out.push_str(&format!("\n| {} |", cell(name)));
            for key in &keys {
                let value = props.iter().find(|p| &p.0 == *key).map_or("", |p| p.1.as_str());
                out.push_str(&format!(" {} |", cell(value)));
            }
        }
        out
    }

    /// Dışarıdan yapılan değişiklikleri alır.
    fn refresh(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let notes = vault::notes(&self.root);
        if notes != self.notes {
            self.notes = notes;
            cx.notify();
        }
        let Some(path) = &self.current else { return };
        let Ok(text) = fs::read_to_string(path) else { return };
        if text != self.disk {
            self.disk = text.clone();
            self.editor.update(cx, |s, cx| s.set_value(text, window, cx));
            self.status = "Dışarıda değişti, yenilendi".into();
            cx.notify();
        }
    }

    /// Notlar bir çember üzerinde, wikilink'ler aralarında çizgi.
    fn graph_view(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let count = self.notes.len().max(1) as f32;
        let at: Vec<(f32, f32)> = (0..self.notes.len())
            .map(|i| {
                let a = i as f32 / count * std::f32::consts::TAU;
                (360. + 270. * a.cos(), 320. + 270. * a.sin())
            })
            .collect();
        let names: Vec<String> = self.notes.iter().map(|p| vault::name(p)).collect();
        let mut edges = Vec::new();
        for (i, path) in self.notes.iter().enumerate() {
            for link in vault::links(&fs::read_to_string(path).unwrap_or_default()) {
                if let Some(j) = names.iter().position(|n| *n == link) {
                    edges.push((at[i], at[j]));
                }
            }
        }
        let color = self.color(HOVER);
        let lines = canvas(
            |_, _, _| {},
            move |bounds, _, window, _| {
                let place = |p: (f32, f32)| bounds.origin + point(px(p.0), px(p.1));
                for (from, to) in edges {
                    let mut path = PathBuilder::stroke(px(1.5));
                    path.move_to(place(from));
                    path.line_to(place(to));
                    if let Ok(path) = path.build() {
                        window.paint_path(path, color);
                    }
                }
            },
        )
        .absolute()
        .size_full();
        let nodes: Vec<_> = names
            .into_iter()
            .zip(at)
            .enumerate()
            .map(|(i, (name, (x, y)))| {
                let path = self.notes[i].clone();
                self.row(("node", i), format!("● {name}"))
                    .absolute()
                    .left(px(x - 12.))
                    .top(px(y - 12.))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.graph = false;
                        this.open(path.clone(), window, cx)
                    }))
            })
            .collect();
        div().id("graph").size_full().overflow_scroll().child(
            div()
                .relative()
                .w(px(760.))
                .h(px(660.))
                .child(lines)
                .children(nodes),
        )
    }

    /// Yer imleri not adı olarak `.rustidian-bookmarks` dosyasında tutulur.
    fn bookmarks(&self) -> Vec<String> {
        fs::read_to_string(self.root.join(".rustidian-bookmarks"))
            .unwrap_or_default()
            .lines()
            .map(str::to_string)
            .collect()
    }

    fn bookmark(&mut self) {
        let Some(path) = &self.current else { return };
        let name = vault::name(path);
        let mut marks = self.bookmarks();
        match marks.iter().position(|m| *m == name) {
            Some(i) => {
                marks.remove(i);
            }
            None => marks.push(name),
        }
        if let Err(e) = fs::write(self.root.join(".rustidian-bookmarks"), marks.join("\n")) {
            self.status = format!("Yer imi kaydedilemedi: {e}");
        }
    }

    /// Yer imini yeni ada taşır; `new` yoksa siler.
    fn move_bookmark(&mut self, old: &str, new: Option<&str>) {
        if self.notes.iter().any(|p| vault::name(p) == old) {
            return; // Aynı adlı başka not var, imi ona kalsın.
        }
        let marks = self.bookmarks();
        if !marks.iter().any(|m| m == old) {
            return;
        }
        let marks: Vec<String> = marks
            .into_iter()
            .filter_map(|m| if m == old { new.map(str::to_string) } else { Some(m) })
            .collect();
        if let Err(e) = fs::write(self.root.join(".rustidian-bookmarks"), marks.join("\n")) {
            self.status = format!("Yer imi güncellenemedi: {e}");
        }
    }

    fn duplicate(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = self.current.clone() else { return };
        let name = vault::name(&path);
        let target = (1..1000)
            .map(|n| path.with_file_name(format!("{name} kopya {n}.md")))
            .find(|p| !p.exists());
        let Some(target) = target else { return };
        match fs::copy(&path, &target) {
            Ok(_) => {
                self.notes = vault::notes(&self.root);
                self.open(target, window, cx);
            }
            Err(e) => self.status = format!("Kopyalanamadı: {e}"),
        }
    }

    fn row(&self, id: (&'static str, usize), label: String) -> Stateful<Div> {
        div()
            .id(id)
            .px_2()
            .py_1()
            .rounded_md()
            .cursor_pointer()
            .hover({
                let hover = self.color(HOVER);
                move |s| s.bg(hover)
            })
            .child(label)
    }
}

impl Render for Rustidian {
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

        if query == "#" {
            let mut all: Vec<String> = self
                .notes
                .iter()
                .flat_map(|p| vault::tags(&fs::read_to_string(p).unwrap_or_default()))
                .collect();
            all.sort();
            all.dedup();
            // Dosya listesinin yerine etiketleri göster.
            files.clear();
            for (i, tag) in all.into_iter().enumerate() {
                let value = format!("#{tag}");
                files.push(self.row(("all-tag", i), value.clone()).on_click(cx.listener(
                    move |this, _, window, cx| {
                        this.search
                            .update(cx, |s, cx| s.set_value(value.clone(), window, cx));
                        cx.notify();
                    },
                )));
            }
        }

        if query.starts_with('>') {
            for (i, help) in [">oku", ">böl", ">tablo", ">graf", ">imle", ">rastgele", ">kopyala", ">tuval", ">tema", ">eşitle", ">günlük", ">adlandır yeni ad", ">sil", ">şablon ad"].iter().enumerate() {
                files.push(self.row(("help", i), help.to_string()));
            }
        }

        let text = self.editor.read(cx).value();
        let shown: &str = if self.current.is_some() { &text } else { "" };
        let outline: Vec<_> = vault::outline(shown)
            .into_iter()
            .map(|h| div().px_2().child(h))
            .collect();
        let properties: Vec<_> = vault::properties(shown)
            .into_iter()
            .map(|(key, value)| div().px_2().child(format!("{key}: {value}")))
            .collect();
        let bookmarks: Vec<_> = self
            .bookmarks()
            .into_iter()
            .enumerate()
            .map(|(i, name)| {
                self.row(("mark", i), format!("★ {name}"))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.open_name(&name, window, cx)
                    }))
            })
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
                    .bg(self.color(if active { MAIN } else { SIDE }))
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
            .bg(self.color(RIBBON))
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

        let ribbon = ribbon.child(self.row(("ribbon", 3), "¶".into()).on_click(cx.listener(
            |this, _, _, cx| {
                this.reading = !this.reading;
                cx.notify();
            },
        )));

        let left = div()
            .flex()
            .flex_col()
            .gap_2()
            .w(px(250.))
            .h_full()
            .p_2()
            .bg(self.color(SIDE))
            .child(Input::new(&self.search))
            .child(div().id("files").flex_1().overflow_y_scroll().children(files));

        let center = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .h_full()
            .bg(self.color(MAIN))
            .child(div().id("tabs").flex().bg(self.color(SIDE)).overflow_x_scroll().children(tabs))
            .child(
                div().flex_1().min_h_0().p_2().child(match self.current {
                    _ if self.board => self.board_view(cx).into_any_element(),
                    _ if self.graph => self.graph_view(cx).into_any_element(),
                    _ if self.table => TextView::markdown("table", self.property_table())
                        .scrollable(true)
                        .into_any_element(),
                    Some(_) if self.reading => TextView::markdown("preview", text.clone())
                        .selectable(true)
                        .scrollable(true)
                        .into_any_element(),
                    Some(_) if self.split => div()
                        .flex()
                        .gap_2()
                        .size_full()
                        .child(div().flex_1().min_w_0().h_full().child(Editor::new(&self.editor).h_full()))
                        .child(
                            div().flex_1().min_w_0().h_full().child(
                                TextView::markdown("split", text.clone())
                                    .selectable(true)
                                    .scrollable(true),
                            ),
                        )
                        .into_any_element(),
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
            .bg(self.color(SIDE))
            .overflow_y_scroll()
            .child("Yer imleri")
            .children(bookmarks)
            .child("Özellikler")
            .children(properties)
            .child("Bağlantılar")
            .children(links)
            .child("Geri bağlantılar")
            .children(backlinks)
            .child("Etiketler")
            .children(tags)
            .child("Anahat")
            .children(outline);

        let palette = self.palette.map(|_| {
            let rows: Vec<_> = self
                .choices(cx)
                .into_iter()
                .enumerate()
                .map(|(i, (label, choice))| {
                    self.row(("choice", i), label)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.pick(choice.clone(), window, cx)
                        }))
                })
                .collect();
            div()
                .absolute()
                .top(px(60.))
                .left(relative(0.25))
                .w(relative(0.5))
                .p_2()
                .rounded_md()
                .bg(self.color(RIBBON))
                .occlude()
                .child(Input::new(&self.query))
                .children(rows)
        });

        div()
            .relative()
            .on_action(cx.listener(|this, _: &QuickSwitch, window, cx| {
                this.toggle_palette(false, window, cx)
            }))
            .on_action(cx.listener(|this, _: &CommandPalette, window, cx| {
                this.toggle_palette(true, window, cx)
            }))
            .flex()
            .size_full()
            .text_sm()
            .text_color(self.color(TEXT))
            .child(ribbon)
            .children(self.show_left.then_some(left))
            .child(center)
            .children(self.show_right.then_some(right))
            .children(palette)
    }
}

/// Parametre > son açılan klasör > `~/Rustidian`.
fn vault_root() -> PathBuf {
    let home: PathBuf = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map_or_else(|| ".".into(), PathBuf::from);
    let memo = home.join(".rustidian-vault");
    if let Some(arg) = std::env::args_os().nth(1) {
        let path = PathBuf::from(arg);
        if let Ok(full) = std::path::absolute(&path) {
            if full.is_dir() {
                let _ = fs::write(&memo, full.to_string_lossy().as_bytes());
            }
        }
        return path;
    }
    if let Ok(saved) = fs::read_to_string(&memo) {
        let path = PathBuf::from(saved.trim());
        if path.is_dir() {
            return path;
        }
    }
    let path = home.join("Rustidian");
    let _ = fs::create_dir_all(&path);
    path
}

fn main() {
    updater::spawn();
    let root = vault_root();

    // Not klasöründeki `.rustidian-keys`: `gecis=ctrl-k` ve `palet=ctrl-j` satırları.
    let config = fs::read_to_string(root.join(".rustidian-keys")).unwrap_or_default();
    let key = |name: &str, default: &str| {
        config
            .lines()
            .filter_map(|l| l.split_once('='))
            .find(|(k, v)| k.trim() == name && Keystroke::parse(v.trim()).is_ok())
            .map_or(default.to_string(), |(_, v)| v.trim().to_string())
    };
    let switch = key("gecis", "secondary-o");
    let palette = key("palet", "secondary-p");

    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(move |cx| {
            gpui_kit::init(cx);
            Theme::change(ThemeMode::Dark, None, cx);
            cx.bind_keys([
                KeyBinding::new(&switch, QuickSwitch, None),
                KeyBinding::new(&palette, CommandPalette, None),
            ]);
            gpui_kit::open_window(WindowOptions::default(), cx, |window, cx| {
                cx.new(|cx| Rustidian::new(root, window, cx))
            })
            .detach();
        });
}
