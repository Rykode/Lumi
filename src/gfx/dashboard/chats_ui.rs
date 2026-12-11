use super::super::design::ds;
use super::super::icons_data;
use super::*;
use crate::chats;
use crate::dashboard::{CHAT_LINE_H, RowTool, Target};

/// Red for what went wrong.
const ERROR_INK: (f32, f32, f32) = (1.0, 0.45, 0.5);

impl Gfx {
    /// The Chats page: a chip for each chat, Pin and Delete, the last lines of the chat, how long it has to
    /// live and what it has used, and the field a message is typed in.
    pub(super) fn chats_page(&self, scene: &Scene, o: Origin, a: f32, pose: Pose) {
        if a <= 0.0 {
            return;
        }
        let c = layout::chat_card();
        let m = self.begin_card(&c, o, a, pose);
        let (look, fonts) = (&self.look, &self.fonts);
        let (white, accent, muted) = (ds::TEXT, look.accent, ds::TEXT_2);
        let scale = o.scale;
        self.text_at(&utf16("Chats"), &fonts.greeting, muted, a, o.at(c.x + 16.0, c.y + 26.5), Align::Left);
        let place = |card: &Card, bubble: f32| {
            let at = o.at(card.x + card.w / 2.0, card.y + card.h / 2.0);
            self.set_matrix(then(pose_matrix(at, Pose { scale: bubble.max(0.2), dy: 0.0 }), m));
        };

        chats::with(|state| {
            let total = state.chats().len();
            for (i, chat) in state.chats().iter().enumerate() {
                let slot = layout::chat_slot(i);
                place(&slot, scene.motion.bubbles.scale(Target::ClipRow(i)));
                let hot = Self::hover_of(scene, Target::ClipRow(i));
                let fill = if i == state.selected_index() { ds::SURFACE_SEL } else { Self::mix3(ds::SURFACE_UP, ds::SURFACE_SEL, hot * 0.6) };
                self.fill_round(o.at(slot.x, slot.y), (slot.w * scale, slot.h * scale), ds::R_CONTROL * scale, fill, a);
                let title = self.fit_text(&chat.title, &fonts.side_text, slot.w - 14.0, scale);
                let ink = if i == state.selected_index() { white } else { Self::mix3(muted, white, hot) };
                self.text_at(&title, &fonts.side_text, ink, a, o.at(slot.x + slot.w / 2.0, slot.y + slot.h / 2.0 + 4.5), Align::Center);
                if chat.pinned || chat.waiting {
                    // A small dot in the corner: the accent while it waits for an answer, grey when pinned.
                    let dot = if chat.waiting { accent } else { ds::TEXT_3 };
                    self.fill_round(o.at(slot.x + slot.w - 9.0, slot.y + 5.0), (4.0 * scale, 4.0 * scale), 2.0 * scale, dot, a);
                }
            }
            if total < chats::MAX {
                let slot = layout::chat_slot(total);
                place(&slot, scene.motion.bubbles.scale(Target::RowTool(RowTool::Copy, 0)));
                let hot = Self::hover_of(scene, Target::RowTool(RowTool::Copy, 0));
                self.fill_round(o.at(slot.x, slot.y), (slot.w * scale, slot.h * scale), ds::R_CONTROL * scale, Self::mix3(ds::SURFACE_UP, ds::SURFACE_SEL, hot), a);
                self.text_at(&utf16("+ New"), &fonts.side_text, Self::mix3(muted, white, hot), a, o.at(slot.x + slot.w / 2.0, slot.y + slot.h / 2.0 + 4.5), Align::Center);
            }
            let Some(chat) = state.selected() else {
                self.clear_pose();
                place(&c, 1.0);
                let middle = c.x + c.w / 2.0;
                self.text_at(&utf16("No chats yet"), &fonts.date, white, a, o.at(middle, c.y + 108.0), Align::Center);
                self.text_at(&utf16("Start one with New: quick questions to Haiku"), &fonts.label, muted, a, o.at(middle, c.y + 130.0), Align::Center);
                return;
            };

            let pin = layout::chat_pin();
            place(&pin, scene.motion.bubbles.scale(Target::RowTool(RowTool::Pin, 0)));
            let hot = Self::hover_of(scene, Target::RowTool(RowTool::Pin, 0));
            self.fill_round(o.at(pin.x, pin.y), (pin.w * scale, pin.h * scale), ds::R_CONTROL * scale, Self::mix3(ds::SURFACE_UP, ds::SURFACE_SEL, hot), a);
            let ink = if chat.pinned { accent } else { Self::mix3(muted, white, hot) };
            self.text_at(&utf16(if chat.pinned { "Pinned" } else { "Pin" }), &fonts.side_text, ink, a, o.at(pin.x + pin.w / 2.0, pin.y + pin.h / 2.0 + 4.5), Align::Center);
            let del = layout::chat_delete();
            place(&del, scene.motion.bubbles.scale(Target::RowTool(RowTool::Delete, 0)));
            let hot = Self::hover_of(scene, Target::RowTool(RowTool::Delete, 0));
            self.fill_round(o.at(del.x, del.y), (del.w * scale, del.h * scale), ds::R_CONTROL * scale, Self::mix3(ds::SURFACE_UP, ds::SURFACE_SEL, hot), a);
            self.glyph(icons_data::CLOSE, o.at(del.x + del.w / 2.0, del.y + del.h / 2.0), 12.0 * scale, Ink::new(Self::mix3(muted, white, hot), a));
            place(&c, 1.0);

            // The lines, newest at the bottom; only as many messages are wrapped as the window can show.
            let text = layout::chat_text();
            let mut lines: Vec<(bool, bool, String)> = Vec::new();
            let rows = layout::chat_lines();
            let text_w = text.w;
            let want = rows + state.scroll() + 1;
            for msg in chat.msgs.iter().rev() {
                let wrapped = self.wrap_lines(&msg.text, text.w - 14.0, scale);
                let mut block: Vec<(bool, bool, String)> = wrapped.into_iter().enumerate().map(|(k, l)| (msg.user, k == 0, l)).collect();
                block.append(&mut lines);
                lines = block;
                if lines.len() >= want + 4 {
                    break;
                }
            }
            if chat.waiting {
                // What has come of the answer so far, else dots while nothing has.
                match chats::partial(&chat.id) {
                    Some(text) => lines.extend(self.wrap_lines(&text, text_w - 14.0, scale).into_iter().map(|l| (false, false, l))),
                    None => lines.push((false, false, "\u{2026}".to_string())),
                }
            } else if let Some(why) = &chat.error {
                lines.push((false, false, format!("\u{26a0} {why}")));
            }
            let max_scroll = lines.len().saturating_sub(rows);
            let at = state.scroll().min(max_scroll);
            if chat.msgs.is_empty() && !chat.waiting {
                let middle = c.x + c.w / 2.0;
                self.text_at(&utf16("Ask Haiku anything"), &fonts.date, white, a, o.at(middle, text.y + 36.0), Align::Center);
                self.text_at(&utf16("Each chat is a Claude Code session on this PC"), &fonts.label, muted, a, o.at(middle, text.y + 58.0), Align::Center);
                self.text_at(&utf16("Type /plugin and what you want to add a page or a theme"), &fonts.label, muted, a, o.at(middle, text.y + 80.0), Align::Center);
            }
            let end = lines.len() - at;
            let first = end.saturating_sub(rows);
            let clip = D2D_RECT_F { left: o.at(text.x - 2.0, 0.0).0, top: o.at(0.0, text.y).1, right: o.at(text.x + text.w + 2.0, 0.0).0, bottom: o.at(0.0, text.y + text.h).1 };
            unsafe { self.ctx.PushAxisAlignedClip(&clip, D2D1_ANTIALIAS_MODE_ALIASED) };
            let shown = end - first;
            for (k, (user, starts, line)) in lines[first..end].iter().enumerate() {
                // The lines sit on the bottom of the area, so the newest is always next to the field.
                let y = text.y + text.h - (shown - k) as f32 * CHAT_LINE_H + CHAT_LINE_H / 2.0 + 4.5;
                let error = line.starts_with('\u{26a0}');
                let ink = if error { ERROR_INK } else if *user { muted } else { white };
                if *user && *starts {
                    self.text_at(&utf16("\u{203a}"), &fonts.label, accent, a, o.at(text.x, y), Align::Left);
                }
                self.text_at(&utf16(line), &fonts.label, ink, a, o.at(text.x + 14.0, y), Align::Left);
            }
            unsafe { self.ctx.PopAxisAlignedClip() };
            if at > 0 {
                self.text_at(&utf16("\u{2193} newer"), &fonts.side_num, ds::TEXT_3, a, o.at(text.x + text.w, text.y + text.h - 3.0), Align::Right);
            }

            // How long it lives, and what it has used.
            let status = layout::chat_status();
            let left = match chat.countdown(chats::now_secs()) {
                None if chat.pinned => "Pinned: it is kept when Lumi or the PC restarts".to_string(),
                None => "Waiting for an answer".to_string(),
                Some(s) => format!("Deleted in {} unless pinned", chats::clock_text(s)),
            };
            self.text_at(&utf16(&left), &fonts.side_num, ds::TEXT_3, a, o.at(status.x, status.y + 13.0), Align::Left);
            if chat.plugin().is_some() {
                let install = layout::chat_install();
                place(&install, scene.motion.bubbles.scale(Target::RowTool(RowTool::Reveal, 1)));
                let hot = Self::hover_of(scene, Target::RowTool(RowTool::Reveal, 1));
                self.fill_round(o.at(install.x, install.y), (install.w * scale, install.h * scale), ds::R_CONTROL * scale, Self::mix3(accent, white, hot * 0.3), a);
                self.text_at(&utf16("Install"), &fonts.side_num, (0.04, 0.04, 0.05), a, o.at(install.x + install.w / 2.0, install.y + install.h / 2.0 + 4.0), Align::Center);
                place(&c, 1.0);
            }
            if chat.code().is_some() {
                let copy = layout::chat_copy();
                place(&copy, scene.motion.bubbles.scale(Target::RowTool(RowTool::Copy, 1)));
                let hot = Self::hover_of(scene, Target::RowTool(RowTool::Copy, 1));
                let done = chats::code_just_copied();
                self.fill_round(o.at(copy.x, copy.y), (copy.w * scale, copy.h * scale), ds::R_CONTROL * scale, Self::mix3(ds::SURFACE_UP, ds::SURFACE_SEL, hot), a);
                let ink = if done { accent } else { Self::mix3(muted, white, hot) };
                self.text_at(&utf16(if done { "Copied" } else { "Copy code" }), &fonts.side_num, ink, a, o.at(copy.x + copy.w / 2.0, copy.y + copy.h / 2.0 + 4.0), Align::Center);
                place(&c, 1.0);
            }
            let used = format!("{} tokens \u{b7} ${:.4}", chats::tokens_text(chat.tokens), chat.cost);
            self.text_at(&utf16(&used), &fonts.side_num, ds::TEXT_3, a, o.at(status.x + status.w, status.y + 13.0), Align::Right);
            self.chat_input_field(scene, o, a, chat.waiting);
            // The strip that is dragged to change the height.
            let grip = layout::chat_grip();
            let lit = if crate::window::resizing() { 1.0 } else { Self::hover_of(scene, Target::AgentCard) };
            self.fill_round(o.at(c.x + c.w / 2.0 - 18.0, c.y + c.h - 7.0), (36.0 * scale, 3.5 * scale), 1.75 * scale, Self::mix3(ds::SURFACE_SEL, ds::TEXT_2, lit), a);
            let _ = grip;
            state.clamp_scroll(max_scroll);
        });
        self.clear_pose();
    }

    /// Breaks `text` into lines that fit `width` DIPs, at spaces where it can and mid-word where it must.
    fn wrap_lines(&self, text: &str, width: f32, scale: f32) -> Vec<String> {
        use std::hash::{Hash, Hasher};
        thread_local! {
            /// Wrapped text by what it was wrapped from, so a long reply is measured once, not every frame.
            static WRAPPED: std::cell::RefCell<std::collections::HashMap<u64, Vec<String>>> = std::cell::RefCell::new(std::collections::HashMap::new());
        }
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        (text, width.to_bits(), scale.to_bits()).hash(&mut hasher);
        let key = hasher.finish();
        if let Some(found) = WRAPPED.with(|w| w.borrow().get(&key).cloned()) {
            return found;
        }
        let lines = self.wrap_uncached(text, width, scale);
        WRAPPED.with(|w| {
            let mut w = w.borrow_mut();
            if w.len() > 200 {
                w.clear();
            }
            w.insert(key, lines.clone());
        });
        lines
    }

    fn wrap_uncached(&self, text: &str, width: f32, scale: f32) -> Vec<String> {
        let font = &self.fonts.label;
        let fits = |s: &str| self.measure(&utf16(s), font) / scale <= width;
        let mut out = Vec::new();
        for paragraph in text.split('\n') {
            let mut line = String::new();
            for word in paragraph.split_whitespace() {
                let joined = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
                if fits(&joined) {
                    line = joined;
                    continue;
                }
                if !line.is_empty() {
                    out.push(std::mem::take(&mut line));
                }
                for ch in word.chars() {
                    let longer = format!("{line}{ch}");
                    if !line.is_empty() && !fits(&longer) {
                        out.push(std::mem::replace(&mut line, ch.to_string()));
                    } else {
                        line = longer;
                    }
                }
            }
            out.push(line);
        }
        out
    }

    /// The field a message is typed in.
    fn chat_input_field(&self, scene: &Scene, o: Origin, a: f32, waiting: bool) {
        let (look, fonts) = (&self.look, &self.fonts);
        let (f, scale) = (layout::chat_input(), o.scale);
        let radius = ds::R_CONTROL * scale;
        let hot = Self::hover_of(scene, Target::AlertSearch);
        let typing = scene.typing.filter(|_| crate::window::chatting());
        self.fill_round(o.at(f.x, f.y), (f.w * scale, f.h * scale), radius, Self::mix3(ds::SURFACE_UP, ds::SURFACE_SEL, hot), a);
        let ink_y = f.y + f.h / 2.0 + 4.5;
        let left = f.x + 14.0;
        let clip = D2D_RECT_F { left: o.at(left, 0.0).0, top: o.at(0.0, f.y).1, right: o.at(f.x + f.w - 12.0, 0.0).0, bottom: o.at(0.0, f.y + f.h).1 };
        let hint = if waiting { "Haiku is answering\u{2026}" } else { "Message Haiku, Enter sends" };
        match typing {
            Some(edit) => {
                self.rim(o.at(f.x, f.y), (f.w * scale, f.h * scale), radius, look.accent, a);
                let before = self.measure(&utf16(&edit.before_caret()), &fonts.label) / scale;
                let shift = (before - (f.w - 30.0) + 2.0).max(0.0);
                unsafe { self.ctx.PushAxisAlignedClip(&clip, D2D1_ANTIALIAS_MODE_ALIASED) };
                if edit.is_empty() {
                    self.text_at(&utf16(hint), &fonts.label, ds::TEXT_3, a, o.at(left, ink_y), Align::Left);
                } else {
                    self.text_at(&utf16(&edit.text()), &fonts.label, ds::TEXT, a, o.at(left - shift, ink_y), Align::Left);
                }
                let blink = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() / 530).is_multiple_of(2);
                if blink {
                    self.fill_round(o.at(left + before - shift, f.y + 8.0), (1.5 * scale, (f.h - 16.0) * scale), 0.0, ds::TEXT, a);
                }
                unsafe { self.ctx.PopAxisAlignedClip() };
            }
            None => self.text_at(&utf16(hint), &fonts.label, ds::TEXT_3, a, o.at(left, ink_y), Align::Left),
        }
    }
}
