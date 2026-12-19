//! The pages. Each takes plain data and draws it, returning what can be tapped.

use super::{gfx::*, look::*};
use std::ops::Range;
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tap {
    Tab(usize),
    Back,
    Exit,
    ExitYes,
    Settings,
    Search,
    ClearSearch,
    Page(i32),
    /// The n-th thing listed on the page, whatever it is there.
    Item(usize),
    /// The n-th pin on Home.
    Pin(usize),
    /// Details of the n-th thing listed.
    Details(usize),
    /// One of the Library tab's filters.
    Filter(usize),
    Run,
    Stop,
    /// Where a scriptlet goes: 0 the library, 1 Kelpie only, 2 off.
    Place(usize),
    /// Moving it out of the library though it may not work there.
    PlaceAnyway,
    ChooseShelf,
    PinIt,
    AskFirst,
    NewShelf,
    RenameShelf,
    RemoveShelf,
    RemoveShelfYes,
    RunYes,
    Tidy,
    TidyYes,
    TidyNo,
    Look(Look),
    Problems,
    Key(char),
    Shift,
    Symbols,
    Rub,
    Done,
    /// The notice itself, to put it away. Anything else that's tapped does that as well.
    Dismiss,
}

pub type Hits = Vec<([f32; 4], Tap)>;

pub const TABS: [&str; 4] = ["Home", "All", "Recent", "Library"];
pub const M: f32 = 34.0;
const KEY: f32 = 62.0;
pub const TAB_BAR: f32 = 64.0;
const COVER: [f32; 2] = [48.0, 64.0];
/// From the top of one button to the next.
const EACH: f32 = 68.0;

/// A picture, if there is one yet.
pub type Art = Option<Arc<Image>>;

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Keys {
    #[default]
    Small,
    Big,
    Signs,
}

#[derive(Clone, Copy)]
pub enum Place {
    AboveTabs,
    AboveKeyboard,
    Bottom,
}

/// What goes at the start of a row.
#[derive(Clone, Default)]
pub enum Pic {
    #[default]
    None,
    /// A scriptlet's cover, or its first letter until there is one.
    Cover(Art),
    /// A square with a few letters in, for what has no picture.
    Tile(&'static str),
    Folder,
}

pub enum Line {
    Section(String),
    Row(Row),
}

#[derive(Default)]
pub struct Row {
    pub title: String,
    pub sub: String,
    pub right: String,
    pub pic: Pic,
    pub ticked: bool,
    /// Out of the library: a small mark, so that it can be told apart at a glance.
    pub hidden: bool,
    /// Whether it's chosen, where things can be.
    pub check: Option<bool>,
    /// Goes on to more, rather than doing something.
    pub more: bool,
    pub tap: Option<Tap>,
    /// What holding it does, if not the same as tapping.
    pub hold: Option<Tap>,
}

impl Line {
    fn height(&self) -> f32 {
        match self {
            Line::Section(_) => 44.0,
            Line::Row(Row { pic: Pic::Cover(_), .. }) => 80.0,
            Line::Row(Row { pic: Pic::None, sub, .. }) if sub.is_empty() => 54.0,
            Line::Row(_) => 64.0,
        }
    }
}

/// Something pinned to Home.
pub struct Tile {
    pub name: String,
    pub art: Art,
    pub tile: Option<&'static str>,
}

pub struct Typing<'a> {
    pub title: &'a str,
    pub hint: &'a str,
    pub text: &'a str,
    pub keys: Keys,
    pub done: &'a str,
}

/// The top of a page about one thing.
pub struct About<'a> {
    pub name: &'a str,
    pub sub: &'a str,
    pub note: &'a str,
    pub art: Art,
    pub tile: Option<&'static str>,
}

pub struct Ui<'a> {
    pub c: &'a mut Canvas,
    pub f: &'a Fonts,
    pub look: Look,
    pub hits: Hits,
    pub holds: Hits,
    /// Which lines of a list were drawn.
    pub shown: Range<usize>,
}

impl Ui<'_> {
    fn text(&mut self, t: Type, x: f32, y: f32, align: Align, g: u8, s: &str) {
        self.c.text(self.f, t, x, y, align, g, s);
    }

    /// Text in a paragraph. Returns the baseline of the line after it.
    fn lines(&mut self, t: Type, [x, y, w]: [f32; 3], gap: f32, g: u8, most: usize, s: &str) -> f32 {
        let lines = self.c.wrap(self.f, t, s, w, most);
        for (i, line) in lines.iter().enumerate() {
            self.text(t, x, y + i as f32 * gap, Align::Left, g, line);
        }
        y + lines.len() as f32 * gap
    }

    /// A cover, or the first letters of the name until there is one.
    fn art(&mut self, art: &Art, title: &str, [x, y, w, h]: [f32; 4], grand: bool) {
        if let Some(i) = art {
            return self.look.cover(self.c, i, x, y, w, h, grand);
        }
        let initials: String = title.chars().filter(|c| c.is_alphanumeric()).take(2).collect();
        self.tile(&initials, [x, y, w, h]);
    }

    /// A dark square with letters in.
    fn tile(&mut self, s: &str, [x, y, w, h]: [f32; 4]) {
        let r = match self.look {
            Look::Marble => 0.0,
            Look::Quiet => w * 0.16,
            Look::Nouveau => w * 0.3,
        };
        self.c.round(x, y, w, h, r, INK);
        let t = ty(Font::Jost, w * 0.36).bold();
        self.text(t, x + w / 2.0, y + h / 2.0 + w * 0.13, Align::Center, PAPER, s);
    }

    /// The top of a main page. Returns the y below it.
    pub fn top(&mut self, title: &str) -> f32 {
        self.c.clear(PAPER);
        let y = self.look.header(self.c, self.f, title);
        let quiet = self.look == Look::Quiet;
        let x = if quiet { self.c.w - 84.0 } else { M + 10.0 };
        draw_icon(self.c, Icon::Exit, x, 41.0, 11.0, INK);
        self.text(self.look.body(17.0), x + 18.0, 47.0, Align::Left, INK, "Exit");
        self.hits.push(([x - 30.0, 0.0, 114.0, 72.0], Tap::Exit));
        let g = if quiet { x - 56.0 } else { self.c.w - M - 14.0 };
        draw_icon(self.c, Icon::Gear, g, 41.0, 13.0, INK);
        self.hits.push(([g - 32.0, 0.0, 64.0, 72.0], Tap::Settings));
        y
    }

    /// The top of a page reached from another.
    pub fn sub(&mut self, title: &str) -> f32 {
        let (l, w) = (self.look, self.c.w);
        self.c.clear(PAPER);
        draw_icon(self.c, Icon::Back, M + 6.0, 40.0, 13.0, INK);
        self.hits.push(([0.0, 0.0, 100.0, 78.0], Tap::Back));
        let s = if l == Look::Marble { title.to_uppercase() } else { title.into() };
        let t = l.heading(26.0);
        let s = self.c.fit(self.f, t, &s, w - 190.0);
        self.text(t, w / 2.0, 49.0, Align::Center, INK, &s);
        if l != Look::Quiet {
            self.c.hline(M, 74.0, w - M * 2.0, 1.0, FAINT);
        }
        84.0
    }

    pub fn tabs(&mut self, on: usize) {
        for (i, r) in self.look.tabs(self.c, self.f, &TABS, on).into_iter().enumerate() {
            self.hits.push((r, Tap::Tab(i)));
        }
    }

    pub fn search_box(&mut self, y: f32, words: &str, hint: &str) -> f32 {
        let w = self.c.w - M * 2.0;
        let r = match self.look {
            Look::Marble => 0.0,
            Look::Quiet => 26.0,
            Look::Nouveau => 26.0,
        };
        self.c.round_line(M, y, w, 52.0, r, 1.5, INK);
        draw_icon(self.c, Icon::Search, M + 28.0, y + 26.0, 11.0, INK);
        let (s, g) = if words.is_empty() { (hint, SOFT) } else { (words, INK) };
        let t = self.look.body(20.0);
        let s = self.c.fit(self.f, t, s, w - 130.0);
        self.text(t, M + 54.0, y + 33.0, Align::Left, g, &s);
        self.hits.push(([M, y - 6.0, w, 64.0], Tap::Search));
        if !words.is_empty() {
            draw_icon(self.c, Icon::Close, M + w - 28.0, y + 26.0, 8.0, INK);
            self.hits.push(([M + w - 60.0, y - 6.0, 60.0, 64.0], Tap::ClearSearch));
        }
        y + 64.0
    }

    /// Pinned things, as covers in a row of four. Returns the y below them.
    pub fn pins(&mut self, y: f32, tiles: &[Tile]) -> f32 {
        if tiles.is_empty() {
            return y;
        }
        self.look.section(self.c, self.f, M, y + 30.0, self.c.w - M * 2.0, "Pinned");
        let (gap, each) = (14.0, 4usize);
        let w = (self.c.w - M * 2.0 - gap * (each - 1) as f32) / each as f32;
        let (cw, ch) = (60.0, 80.0);
        let mut bottom = y;
        for (i, t) in tiles.iter().enumerate().take(each * 2) {
            let (col, row) = ((i % each) as f32, (i / each) as f32);
            let (x, top) = (M + col * (w + gap), y + 46.0 + row * 140.0);
            let art = [x + (w - cw) / 2.0, top + 4.0, cw, ch];
            match t.tile {
                Some(s) => self.tile(s, art),
                None => self.art(&t.art, &t.name, art, false),
            }
            let tt = self.look.body(16.0);
            let lines = self.c.wrap(self.f, tt, &t.name, w - 4.0, 2);
            for (j, l) in lines.iter().enumerate() {
                self.text(tt, x + w / 2.0, top + ch + 26.0 + j as f32 * 19.0, Align::Center, INK, l);
            }
            self.hits.push(([x, top, w, 134.0], Tap::Pin(i)));
            self.holds.push(([x, top, w, 134.0], Tap::Pin(i)));
            bottom = top + 134.0;
        }
        bottom + 6.0
    }

    /// A row of choices, one of them on. Returns the y below it.
    pub fn chips(&mut self, y: f32, names: &[&str], on: usize) -> f32 {
        let w = (self.c.w - M * 2.0) / names.len() as f32;
        let r = if self.look == Look::Marble { 0.0 } else { 22.0 };
        self.c.round_line(M, y, self.c.w - M * 2.0, 44.0, r, 1.5, INK);
        for (i, name) in names.iter().enumerate() {
            let x = M + i as f32 * w;
            let t = self.look.body(17.0);
            let g = if i == on {
                self.c.round(x + 3.0, y + 3.0, w - 6.0, 38.0, (r - 3.0).max(0.0), INK);
                PAPER
            } else {
                INK
            };
            let s = self.c.fit(self.f, t, name, w - 10.0);
            self.text(t, x + w / 2.0, y + 28.0, Align::Center, g, &s);
            self.hits.push(([x, y - 6.0, w, 56.0], Tap::Filter(i)));
        }
        y + 56.0
    }

    /// Something to read in an otherwise empty page, and maybe something to do about it.
    pub fn message(&mut self, s: &str, button: Option<(&str, Tap)>) {
        let t = self.look.body(22.0);
        let mut y = self.c.h * 0.4;
        for line in self.c.wrap(self.f, t, s, self.c.w - 140.0, 6) {
            self.text(t, self.c.w / 2.0, y, Align::Center, INK, &line);
            y += 31.0;
        }
        if let Some((label, tap)) = button {
            self.button([M + 70.0, y + 14.0, self.c.w - (M + 70.0) * 2.0, 58.0], label, true, tap);
        }
    }

    fn button(&mut self, r: [f32; 4], label: &str, strong: bool, tap: Tap) {
        self.look.button(self.c, self.f, r, label, strong, false);
        self.hits.push((r, tap));
    }

    /// As much of a list as fits above `bottom`, a page at a time. Returns how many pages there are.
    pub fn list(&mut self, top: f32, bottom: f32, lines: &[Line], page: usize) -> usize {
        // Room to turn pages is kept only if there is more than one.
        let all: f32 = lines.iter().map(Line::height).sum();
        let foot = if top + all <= bottom { 0.0 } else { 46.0 };
        let bottom = bottom - foot;
        let (mut pages, mut y) = (vec![0], top);
        for (i, line) in lines.iter().enumerate() {
            // A heading never ends a page.
            let next = matches!(line, Line::Section(_)).then(|| lines.get(i + 1)).flatten();
            if y + line.height() + next.map_or(0.0, Line::height) > bottom && i > 0 {
                pages.push(i);
                y = top;
            }
            y += line.height();
        }
        let page = page.min(pages.len() - 1);
        let end = pages.get(page + 1).copied().unwrap_or(lines.len());
        self.shown = pages[page]..end;
        let mut y = top;
        for (i, line) in lines.iter().enumerate().take(end).skip(pages[page]) {
            let h = line.height();
            match line {
                Line::Section(s) => self.look.section(self.c, self.f, M, y + 30.0, self.c.w - M * 2.0, s),
                Line::Row(r) => {
                    self.row(y, h, r);
                    if matches!(lines.get(i + 1), Some(Line::Row(_))) && i + 1 < end {
                        let quiet = self.look == Look::Quiet;
                        if quiet {
                            self.c.hline(M, y + h, self.c.w - M * 2.0, 1.0, RULE);
                        } else {
                            self.look.divider(self.c, M, y + h, self.c.w - M * 2.0);
                        }
                    }
                }
            }
            y += h;
        }
        if pages.len() > 1 {
            self.pager(bottom + foot / 2.0, page, pages.len());
        }
        pages.len()
    }

    fn pager(&mut self, y: f32, page: usize, pages: usize) {
        let mid = self.c.w / 2.0;
        let label = format!("Page {} of {pages}", page + 1);
        self.text(self.look.body(18.0), mid, y + 6.0, Align::Center, SOFT, &label);
        for (on, icon, x, by) in
            [(page > 0, Icon::Back, mid - 110.0, -1), (page + 1 < pages, Icon::Forward, mid + 110.0, 1)]
        {
            draw_icon(self.c, icon, x, y, 10.0, if on { INK } else { RULE });
            if on {
                self.hits.push(([x - 50.0, y - 28.0, 100.0, 52.0], Tap::Page(by)));
            }
        }
    }

    fn row(&mut self, y: f32, h: f32, r: &Row) {
        let l = self.look;
        let (mut x, mut right) = (M, self.c.w - M);
        let [cw, ch] = COVER;
        match &r.pic {
            Pic::None => {}
            Pic::Cover(art) => {
                self.art(art, &r.title, [x + 2.0, y + (h - ch) / 2.0, cw, ch], false);
                x += cw + 20.0;
            }
            Pic::Tile(s) => {
                self.tile(s, [x + 2.0, y + (h - 40.0) / 2.0, 40.0, 40.0]);
                x += 40.0 + 22.0;
            }
            Pic::Folder => {
                draw_icon(self.c, Icon::Folder, x + 18.0, y + h / 2.0, 15.0, INK);
                x += 36.0 + 18.0;
            }
        }
        if let Some(on) = r.check {
            let (bx, by) = (right - 26.0, y + h / 2.0 - 13.0);
            self.c.rect(bx, by, 26.0, 26.0, if on { INK } else { PAPER });
            outline(self.c, bx, by, 26.0, 26.0, 2.0, INK);
            if on {
                draw_icon(self.c, Icon::Check, bx + 13.0, by + 13.0, 9.0, PAPER);
            }
            right -= 44.0;
        }
        if r.more {
            draw_icon(self.c, Icon::Forward, right - 8.0, y + h / 2.0, 8.0, INK);
            right -= 30.0;
        }
        if r.ticked {
            draw_icon(self.c, Icon::Check, right - 12.0, y + h / 2.0, 11.0, INK);
            right -= 40.0;
        }
        if r.hidden {
            draw_icon(self.c, Icon::Hidden, right - 12.0, y + h / 2.0, 11.0, SOFT);
            right -= 36.0;
        }
        let t = l.body(18.0);
        if !r.right.is_empty() {
            self.text(t, right, y + h / 2.0 + 6.0, Align::Right, INK, &r.right);
            right -= self.c.width(self.f, t, &r.right) + 16.0;
        }
        let tt = l.title(21.0);
        let title = self.c.fit(self.f, tt, &r.title, right - x);
        let rest = if r.sub.is_empty() { 0.0 } else { 24.0 };
        let at = y + h / 2.0 + 7.0 - rest / 2.0;
        self.text(tt, x, at, Align::Left, INK, &title);
        if !r.sub.is_empty() {
            let sub = self.c.fit(self.f, l.credit(17.0), &r.sub, right - x);
            self.text(l.credit(17.0), x, at + rest, Align::Left, SOFT, &sub);
        }
        if let Some(tap) = r.tap {
            self.hits.push(([0.0, y, self.c.w, h], tap));
        }
        if let Some(hold) = r.hold.or(r.tap) {
            self.holds.push(([0.0, y, self.c.w, h], hold));
        }
    }

    /// The top of a page about one thing: its picture, its name and what it is. Returns the y below.
    pub fn about(&mut self, a: &About) -> f32 {
        let l = self.look;
        let y = self.sub("") - 4.0;
        let (cw, ch) = (96.0, 128.0);
        match a.tile {
            Some(s) => self.tile(s, [M + 8.0, y + 8.0, cw, cw]),
            None => self.art(&a.art, a.name, [M + 8.0, y, cw, ch], true),
        }
        let x = M + cw + 40.0;
        let room = self.c.w - M - x;
        let mut at = self.lines(l.title(28.0), [x, y + 30.0, room], 32.0, INK, 2, a.name) + 2.0;
        at = self.lines(l.credit(18.0), [x, at, room], 24.0, SOFT, 2, a.sub);
        self.lines(l.body(16.0), [x, at + 2.0, room], 21.0, SOFT, 2, a.note);
        y + ch + 14.0
    }

    /// What a command printed, as much of the end as fits, `back` lines up from the end.
    /// Returns how many lines it took, so that turning pages knows how far there is to go.
    pub fn output(&mut self, top: f32, bottom: f32, lines: &[String], back: usize, running: bool) -> usize {
        let l = self.look;
        let (x, w) = (M, self.c.w - M * 2.0);
        let r = if l == Look::Marble { 0.0 } else { 12.0 };
        self.c.round_line(x, top, w, bottom - top, r, 1.5, INK);
        let t = ty(Font::Jost, 17.0);
        let gap = 23.0;
        let fits = (((bottom - top - 24.0) / gap) as usize).max(1);
        // Long lines break where they must, not just at spaces: logs are full of paths.
        let mut shown: Vec<String> = vec![];
        for line in lines {
            let mut rest: &str = line;
            loop {
                if self.c.width(self.f, t, rest) <= w - 32.0 {
                    shown.push(rest.to_string());
                    break;
                }
                let mut cut = rest.len();
                while cut > 0 && self.c.width(self.f, t, &rest[..cut]) > w - 32.0 {
                    cut = rest[..cut].char_indices().last().map_or(0, |(i, _)| i);
                }
                if cut == 0 {
                    cut = rest.chars().next().map_or(rest.len(), char::len_utf8);
                }
                let at = rest[..cut].rfind(' ').filter(|&s| s > cut / 2).map_or(cut, |s| s + 1);
                shown.push(rest[..at].to_string());
                rest = &rest[at..];
            }
        }
        let back = back.min(shown.len().saturating_sub(fits));
        let end = shown.len() - back;
        let start = end.saturating_sub(fits);
        for (i, s) in shown[start..end].iter().enumerate() {
            self.text(t, x + 16.0, top + 30.0 + i as f32 * gap, Align::Left, INK, s);
        }
        if shown.is_empty() {
            let none = if running { "Nothing printed yet." } else { "It printed nothing." };
            self.text(l.body(18.0), x + 16.0, top + 32.0, Align::Left, SOFT, none);
        }
        if shown.len() > fits {
            let pages = shown.len().div_ceil(fits);
            let page = pages - back.div_ceil(fits);
            self.pager(bottom + 26.0, page - 1, pages);
        }
        shown.len()
    }

    /// A question that has to be answered before anything else, and what to know about it.
    pub fn question(&mut self, title: &str, words: &str, more: &[&str], buttons: &[(&str, Tap)]) {
        let l = self.look;
        self.sub(title);
        let (w, mut y) = (self.c.w, 150.0);
        for line in self.c.wrap(self.f, l.title(27.0), words, w - 110.0, 6) {
            self.text(l.title(27.0), w / 2.0, y, Align::Center, INK, &line);
            y += 36.0;
        }
        for part in more {
            y += 14.0;
            y = self.lines(l.body(20.0), [M + 10.0, y, w - M * 2.0 - 20.0], 28.0, SOFT, 6, part);
        }
        self.buttons(self.c.h - 30.0, buttons);
    }

    /// Buttons in a column that ends at `bottom`, the first being the one to press.
    pub fn buttons(&mut self, bottom: f32, buttons: &[(&str, Tap)]) {
        let mut y = bottom - EACH * buttons.len() as f32;
        for (i, (label, tap)) in buttons.iter().enumerate() {
            self.button([M + 40.0, y, self.c.w - (M + 40.0) * 2.0, 56.0], label, i == 0, *tap);
            y += EACH;
        }
    }

    /// Two buttons side by side along the bottom, the second being the one to press.
    pub fn bar(&mut self, no: (&str, Tap), yes: (&str, Option<Tap>)) {
        let (w, y) = (self.c.w, self.c.h - TAB_BAR);
        self.c.rect(0.0, y - 8.0, w, TAB_BAR + 8.0, PAPER);
        let wide = 170.0;
        self.button([M, y, wide, 52.0], no.0, false, no.1);
        let r = [M + wide + 14.0, y, w - M * 2.0 - wide - 14.0, 52.0];
        self.look.button(self.c, self.f, r, yes.0, true, yes.1.is_none());
        self.hits.extend(yes.1.map(|tap| (r, tap)));
    }

    /// Words over a page, such as how to use it.
    pub fn hint(&mut self, y: f32, s: &str) -> f32 {
        let l = self.look;
        self.lines(l.body(18.0), [M, y + 22.0, self.c.w - M * 2.0], 24.0, SOFT, 3, s) + 4.0
    }

    /// As much of the end of a text as fits, followed by a cursor.
    fn typing(&mut self, t: Type, [x, y, w]: [f32; 3], s: &str) {
        let mut s = s;
        while self.c.width(self.f, t, s) > w - 12.0 {
            let mut rest = s.chars();
            rest.next();
            s = rest.as_str();
        }
        self.text(t, x, y, Align::Left, INK, s);
        let end = x + self.c.width(self.f, t, s) + 3.0;
        self.c.rect(end, y - t.size * 0.9, 2.0, t.size * 1.15, INK);
    }

    pub fn keyboard(&mut self, t: &Typing) {
        let l = self.look;
        let w = self.c.w;
        let y = self.sub(t.title) + 34.0;
        self.lines(l.credit(20.0), [M, y, w - M * 2.0], 27.0, SOFT, 5, t.hint);
        let top = self.c.h - KEY * 5.0 - 12.0;
        let y = top - 66.0;
        self.typing(l.title(27.0), [M, y + 20.0, w - M * 2.0], t.text);
        self.c.hline(M, y + 34.0, w - M * 2.0, 1.5, INK);
        self.keys(top, t.keys, t.done);
    }

    fn keys(&mut self, top: f32, keys: Keys, done: &str) {
        let (w, key) = (self.c.w, KEY);
        let signs = keys == Keys::Signs;
        let rows = match keys {
            Keys::Small => ["1234567890", "qwertyuiop", "asdfghjkl", "zxcvbnm"],
            Keys::Big => ["1234567890", "QWERTYUIOP", "ASDFGHJKL", "ZXCVBNM"],
            Keys::Signs => ["!@#$%^&*()", "-_=+[]{}\\|", ";:'\",<>?/~", "`£€§°¿¡"],
        };
        let unit = (w - 16.0) / 10.0;
        for (i, row) in rows.iter().enumerate() {
            let y = top + i as f32 * key;
            let mut x = (w - row.chars().count() as f32 * unit) / 2.0;
            if i == 3 {
                let (label, tap) = if signs { ("abc", Tap::Symbols) } else { ("Shift", Tap::Shift) };
                self.cap([8.0, y, x - 8.0, key], label, tap, keys == Keys::Big);
            }
            for ch in row.chars() {
                self.cap([x, y, unit, key], &ch.to_string(), Tap::Key(ch), false);
                x += unit;
            }
            if i == 3 {
                self.cap([x, y, w - 8.0 - x, key], "Delete", Tap::Rub, false);
            }
        }
        let mut x = 8.0;
        for (wide, label, tap) in [
            (1.5, if signs { "abc" } else { "#+=" }, Tap::Symbols),
            (1.0, "-", Tap::Key('-')),
            (1.0, "'", Tap::Key('\'')),
            (3.0, "Space", Tap::Key(' ')),
            (1.0, ".", Tap::Key('.')),
            (2.5, done, Tap::Done),
        ] {
            self.cap([x, top + 4.0 * key, wide * unit, key], label, tap, tap == Tap::Done);
            x += wide * unit;
        }
    }

    fn cap(&mut self, r: [f32; 4], label: &str, tap: Tap, strong: bool) {
        let [x, y, w, h] = r;
        let radius = match self.look {
            Look::Marble => 2.0,
            Look::Quiet => 8.0,
            Look::Nouveau => 16.0,
        };
        if strong {
            self.c.round(x + 3.0, y + 3.0, w - 6.0, h - 6.0, radius, INK);
        } else {
            self.c.round_line(x + 3.0, y + 3.0, w - 6.0, h - 6.0, radius, 1.0, FAINT);
        }
        let size = if label.chars().count() > 1 { 18.0 } else { 25.0 };
        let g = if strong { PAPER } else { INK };
        self.text(ty(Font::Jost, size), x + w / 2.0, y + h / 2.0 + size * 0.34, Align::Center, g, label);
        self.hits.push((r, tap));
    }

    /// A line or two over the page, out of the way of what's being done there.
    pub fn notice(&mut self, s: &str, place: Place) {
        let l = self.look;
        let w = self.c.w;
        let lines = self.c.wrap(self.f, l.body(20.0), s, w - 130.0, 4);
        let tall = lines.len() as f32 * 27.0 + 30.0;
        let y = match place {
            Place::AboveTabs => self.c.h - TAB_BAR - 20.0 - tall,
            Place::AboveKeyboard => self.c.h - KEY * 5.0 - 24.0 - tall,
            Place::Bottom => self.c.h - 20.0 - tall,
        };
        let r = if l == Look::Marble { 0.0 } else { 12.0 };
        self.c.round(M - 6.0, y - 6.0, w - M * 2.0 + 12.0, tall + 12.0, r, PAPER);
        self.c.round(M, y, w - M * 2.0, tall, r, INK);
        for (i, line) in lines.iter().enumerate() {
            self.text(l.body(20.0), w / 2.0, y + 35.0 + i as f32 * 27.0, Align::Center, PAPER, line);
        }
        self.hits.push(([0.0, y - 6.0, w, tall + 12.0], Tap::Dismiss));
    }
}
