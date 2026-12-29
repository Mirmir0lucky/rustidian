//! Basit tuval: her not sürüklenebilir bir kart, konumlar `.rustidian-canvas` dosyasında.
use std::{collections::HashMap, fs, path::Path};

use gpui_kit::*;

use crate::{vault, Rustidian};

pub fn load(root: &Path) -> HashMap<String, (f32, f32)> {
    fs::read_to_string(root.join(".rustidian-canvas"))
        .unwrap_or_default()
        .lines()
        .filter_map(|line| {
            let mut parts = line.split('\t');
            let name = parts.next()?.to_string();
            let x = parts.next()?.parse().ok()?;
            let y = parts.next()?.parse().ok()?;
            Some((name, (x, y)))
        })
        .collect()
}

impl Rustidian {
    fn end_drag(&mut self, cx: &mut Context<Self>) {
        if self.drag.take().is_none() {
            return;
        }
        let text: String = self
            .cards
            .iter()
            .map(|(name, (x, y))| format!("{name}\t{x}\t{y}\n"))
            .collect();
        if let Err(e) = fs::write(self.root.join(".rustidian-canvas"), text) {
            self.status = format!("Tuval kaydedilemedi: {e}");
        }
        cx.notify();
    }

    pub(crate) fn board_view(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let cards: Vec<_> = self
            .notes
            .iter()
            .enumerate()
            .map(|(i, path)| {
                let name = vault::name(path);
                let default = (20. + (i % 4) as f32 * 180., 20. + (i / 4) as f32 * 80.);
                let (x, y) = self.cards.get(&name).copied().unwrap_or(default);
                let path = path.clone();
                let key = name.clone();
                self.row(("card", i), name)
                    .absolute()
                    .left(px(x))
                    .top(px(y))
                    .w(px(160.))
                    .h(px(60.))
                    .bg(self.color(crate::SIDE))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, event: &MouseDownEvent, _, _| {
                            this.cards.entry(key.clone()).or_insert((x, y));
                            this.drag = Some((key.clone(), event.position));
                        }),
                    )
                    .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                        if event.click_count() >= 2 {
                            this.board = false;
                            this.open(path.clone(), window, cx);
                        }
                    }))
            })
            .collect();

        div()
            .id("board")
            .size_full()
            .overflow_scroll()
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                if event.pressed_button != Some(MouseButton::Left) {
                    return this.end_drag(cx);
                }
                let Some((name, last)) = &mut this.drag else { return };
                let delta = event.position - *last;
                *last = event.position;
                if let Some((x, y)) = this.cards.get_mut(name) {
                    *x = (*x + f32::from(delta.x)).max(0.);
                    *y = (*y + f32::from(delta.y)).max(0.);
                }
                cx.notify();
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| this.end_drag(cx)),
            )
            .child(div().relative().w(px(2000.)).h(px(2000.)).children(cards))
    }
}
