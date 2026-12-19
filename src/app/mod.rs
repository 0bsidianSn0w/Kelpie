//! The app's window and what happens in it.
//!
//! One thread owns `App`. Anything slow happens on another and comes back as a `Msg`.

#[allow(clippy::too_many_arguments)]
mod gfx;
#[allow(clippy::too_many_arguments, clippy::collapsible_if)]
mod look;
mod mock;
mod screens;
#[cfg(test)]
mod tests;
mod window;

pub use mock::{icon, mockups};
pub use window::{run, stop};

use crate::{
    kindle::{self, Places},
    kual::{self, Entry, Internal, Menu},
    run::{self, Job, Out, What},
    scriptlet::{self, Place as Where, Scriptlet},
    settings::{KEPT_LINES, Ran, Settings},
};
use gfx::*;
use look::Look;
use screens::*;
use std::{
    collections::{BTreeSet, HashMap, HashSet},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc::Sender,
    },
    time::{Duration, Instant},
};

/// More than anyone reads on an e-ink screen; the rest is dropped from the top.
const MOST_LINES: usize = 3000;

type Then = Box<dyn FnOnce(&mut App) + Send>;

pub enum Msg {
    Tap(f32, f32),
    Hold(f32, f32),
    Swipe(i32),
    Size(u32, u32),
    Paint,
    Show,
    Quit,
    Done(Then),
}

/// A shelf: one of the user's, or one of the two that hold whatever isn't on any of theirs.
#[derive(Clone, PartialEq, Debug)]
pub enum Shelf {
    Named(String),
    Scriptlets,
    Kual,
}

impl Shelf {
    fn name(&self) -> &str {
        match self {
            Shelf::Named(n) => n,
            Shelf::Scriptlets => "Scriptlets",
            Shelf::Kual => "KUAL extensions",
        }
    }
}

#[derive(Clone, PartialEq, Debug)]
enum Purpose {
    Search,
    /// A new shelf, and what to put on it.
    NewShelf(Option<String>),
    Rename(String),
}

/// Pages on top of the one whose tab is chosen.
#[derive(Clone, PartialEq, Debug)]
enum Page {
    Shelf(Shelf),
    /// One of KUAL's menus, by its id.
    Menu(String),
    /// What can be done with one thing.
    Item(String),
    /// A run in `App::runs`.
    Output(usize),
    /// A run from before, in Recent.
    Kept(usize),
    Typing(Purpose),
    Search(String),
    /// Choosing a shelf for something.
    MoveTo(String),
    /// Making sure, for something that asks first.
    Ask(String),
    /// Making sure, before moving a scriptlet that may not work out of the library.
    Doubt(String, Where),
    RemoveShelf(String),
    /// Scriptlets to move out of the library, the ticked ones.
    Tidy(BTreeSet<String>),
    Settings,
    Problems,
    Exit,
}

/// What a row stands for, so that tapping it knows what to do.
#[derive(Clone, PartialEq, Debug)]
enum Target {
    /// Run it, or open it if it's a menu.
    Act(String),
    /// Its page.
    Open(String),
    /// Tick it, or untick it.
    Toggle(String),
    Shelf(Shelf),
    Kept(usize),
    Live(usize),
    /// Put the thing on this shelf, or on none.
    Choose(Option<String>),
    NewShelf,
    /// Say why, as for something that has to stay in the library.
    Explain(String, String),
    Nothing,
}

/// Something run in this visit.
struct Running {
    id: String,
    name: String,
    when: i64,
    lines: Vec<String>,
    line: String,
    /// How it ended: with a code, or with none if it was stopped.
    ended: Option<Option<i32>>,
    job: Option<Job>,
    /// Shown on a page of its own, rather than left to itself.
    shown: bool,
    /// A KUAL item that prints nothing goes away by itself when it's done.
    kual: bool,
    refresh: bool,
}

/// One thing that can be run: a scriptlet, or one of KUAL's items or menus.
#[derive(Clone, Copy)]
enum Act<'a> {
    Sh(&'a Scriptlet),
    Kual(&'a Entry),
}

/// A page as plain data, worked out before drawing.
enum View {
    Tab {
        title: &'static str,
        search: Option<String>,
        pins: Vec<Tile>,
        chips: Option<usize>,
        lines: Vec<Line>,
    },
    List {
        title: String,
        hint: String,
        lines: Vec<Line>,
        bar: Option<(String, Option<Tap>)>,
    },
    About {
        name: String,
        sub: String,
        note: String,
        art: Art,
        tile: Option<&'static str>,
        lines: Vec<Line>,
    },
    Output {
        title: String,
        state: String,
        lines: Vec<String>,
        running: bool,
    },
    Question {
        title: String,
        words: String,
        more: Vec<String>,
        buttons: Vec<(String, Tap)>,
    },
    Keyboard {
        title: String,
        hint: String,
        done: &'static str,
    },
    Empty {
        title: &'static str,
        words: String,
    },
}

const FILTERS: [&str; 4] = ["All", "In library", "Kelpie only", "Off"];

pub struct App {
    places: Places,
    settings: Settings,
    scriptlets: Vec<Scriptlet>,
    menu: Menu,
    model: String,
    /// Scriptlets' pictures, by id.
    icons: HashMap<String, Art>,
    c: Canvas,
    fonts: Fonts,
    look: Look,
    tab: usize,
    stack: Vec<Page>,
    page: usize,
    /// How far back the output on show is, in lines from the end.
    back: usize,
    /// How many lines of output there are, and how many fit.
    scroll: (usize, usize),
    /// The Library tab's filter.
    filter: usize,
    keys: Keys,
    text: String,
    hits: Hits,
    holds: Hits,
    targets: Vec<Target>,
    runs: Vec<Running>,
    /// KUAL items that are ticked once they've run.
    checked: HashSet<String>,
    notice: Option<String>,
    send: Sender<Msg>,
    dirty: bool,
    quit: bool,
    /// What to run once the window is gone.
    handover: Option<What>,
    /// For bringing Kelpie back after what it ran has covered it.
    watch: Arc<Watching>,
}

/// What the thread watching the Kindle's apps needs to know.
#[derive(Default)]
struct Watching {
    on: AtomicBool,
    live: AtomicUsize,
    ended: Mutex<Option<Instant>>,
}

impl App {
    fn new(places: Places, size: (u32, u32), send: Sender<Msg>) -> App {
        let settings = Settings::load(&places.own);
        let model = kindle::model();
        let mut app = App {
            scriptlets: vec![],
            menu: Menu::default(),
            model,
            icons: HashMap::new(),
            c: canvas(size),
            fonts: Fonts::load(),
            look: Look::from_key(&settings.look),
            tab: 0,
            stack: vec![],
            page: 0,
            back: 0,
            scroll: (0, 1),
            filter: 0,
            keys: Keys::Small,
            text: String::new(),
            hits: vec![],
            holds: vec![],
            targets: vec![],
            runs: vec![],
            checked: HashSet::new(),
            notice: None,
            send,
            dirty: true,
            quit: false,
            handover: None,
            watch: Arc::default(),
            places,
            settings,
        };
        app.reload();
        if !app.settings.welcomed {
            let movable = app.movable();
            if movable.is_empty() {
                app.settings.welcomed = true;
                app.save();
            } else {
                app.stack.push(Page::Tidy(BTreeSet::new()));
            }
        }
        app
    }

    fn say(&mut self, s: impl Into<String>) {
        self.notice = Some(s.into());
    }

    fn save(&mut self) {
        if let Err(e) = self.settings.save() {
            self.say(e);
        }
    }

    /// Looks for scriptlets and extensions again.
    fn reload(&mut self) {
        self.scriptlets = scriptlet::scan(&self.places);
        self.menu = kual::load(&self.places.extensions, &self.model);
        self.load_icons();
    }

    /// Reads the pictures that aren't here yet, elsewhere, as big ones are slow to decode.
    fn load_icons(&mut self) {
        let wanted: Vec<Scriptlet> = self
            .scriptlets
            .iter()
            .filter(|s| s.header.icon.is_some() && !self.icons.contains_key(&s.id()))
            .cloned()
            .collect();
        if wanted.is_empty() {
            return;
        }
        let (places, send) = (self.places.clone(), self.send.clone());
        std::thread::spawn(move || {
            for s in wanted {
                let art = scriptlet::icon_bytes(&s, &places).and_then(|b| picture(&b)).map(Arc::new);
                let id = s.id();
                let done: Then = Box::new(move |app| {
                    app.icons.insert(id, art);
                });
                if send.send(Msg::Done(done)).is_err() {
                    return;
                }
            }
        });
    }

    fn act(&self, id: &str) -> Option<Act<'_>> {
        if id.starts_with("sh:") {
            return self.scriptlets.iter().find(|s| s.id() == id).map(Act::Sh);
        }
        self.menu.find(id).map(Act::Kual)
    }

    fn name_of(&self, id: &str) -> String {
        match self.act(id) {
            Some(Act::Sh(s)) => s.name(),
            Some(Act::Kual(e)) => e.name.clone(),
            None => "That".into(),
        }
    }

    /// Everything on Home's shelves and the All tab: scriptlets that aren't off, and KUAL's menus.
    fn all(&self) -> Vec<(String, String)> {
        let mut all: Vec<(String, String)> = self
            .scriptlets
            .iter()
            .filter(|s| s.place != Where::Off)
            .map(|s| (s.id(), s.name()))
            .chain(self.menu.items.iter().map(|e| (e.id.clone(), e.name.clone())))
            .collect();
        all.sort_by_key(|(_, n)| n.to_lowercase());
        all
    }

    /// The ids on a shelf, in order, leaving out whatever is no longer there.
    fn on_shelf(&self, shelf: &Shelf) -> Vec<String> {
        match shelf {
            Shelf::Named(n) => self
                .settings
                .shelves
                .iter()
                .find(|s| s.name == *n)
                .map(|s| s.items.iter().filter(|i| self.shown(i)).cloned().collect())
                .unwrap_or_default(),
            Shelf::Scriptlets | Shelf::Kual => {
                let want = *shelf == Shelf::Scriptlets;
                self.all()
                    .into_iter()
                    .map(|(id, _)| id)
                    .filter(|id| id.starts_with("sh:") == want && self.settings.shelf_of(id).is_none())
                    .collect()
            }
        }
    }

    /// Whether something is still there and not turned off.
    fn shown(&self, id: &str) -> bool {
        match self.act(id) {
            Some(Act::Sh(s)) => s.place != Where::Off,
            Some(Act::Kual(_)) => true,
            None => false,
        }
    }

    fn shelves(&self) -> Vec<Shelf> {
        let mut out: Vec<Shelf> =
            self.settings.shelves.iter().map(|s| Shelf::Named(s.name.clone())).collect();
        for s in [Shelf::Scriptlets, Shelf::Kual] {
            if !self.on_shelf(&s).is_empty() {
                out.push(s);
            }
        }
        out
    }

    /// Library scriptlets that may leave it.
    fn movable(&self) -> BTreeSet<String> {
        self.scriptlets
            .iter()
            .filter(|s| s.place == Where::Library && scriptlet::may_move(s, Where::Kelpie).is_ok())
            .map(Scriptlet::id)
            .collect()
    }

    pub fn handle(&mut self, msg: Msg) {
        self.dirty = true;
        match msg {
            Msg::Size(w, h) => self.c = canvas((w, h)),
            Msg::Paint | Msg::Show => {}
            Msg::Quit => self.quit = true,
            Msg::Done(then) => then(self),
            Msg::Swipe(by) => self.turn(by),
            Msg::Tap(x, y) | Msg::Hold(x, y) => {
                let (x, y) = (x / self.c.s, y / self.c.s);
                let inside = |r: &[f32; 4]| x >= r[0] && x < r[0] + r[2] && y >= r[1] && y < r[1] + r[3];
                let held =
                    matches!(msg, Msg::Hold(..)).then(|| self.holds.iter().rev().find(|h| inside(&h.0)));
                // What was drawn last is on top.
                let tap = match held.flatten() {
                    Some((_, Tap::Item(i))) => Some(Tap::Details(*i)),
                    Some((_, t)) => Some(*t),
                    None => self.hits.iter().rev().find(|(r, _)| inside(r)).map(|h| h.1),
                };
                self.dirty = self.notice.take().is_some() || tap.is_some();
                if let Some(tap) = tap {
                    self.tap(tap);
                }
            }
        }
    }

    fn top(&self) -> Option<&Page> {
        self.stack.last()
    }

    fn turn(&mut self, by: i32) {
        if matches!(self.top(), Some(Page::Output(_) | Page::Kept(_))) {
            let (total, fits) = self.scroll;
            let back = self.back as i32 - by * fits as i32;
            self.back = back.clamp(0, total.saturating_sub(fits) as i32) as usize;
        } else {
            self.page = (self.page as i32 + by).max(0) as usize;
        }
    }

    fn push(&mut self, p: Page) {
        self.stack.push(p);
        (self.page, self.back) = (0, 0);
    }

    fn pop(&mut self) {
        self.stack.pop();
        (self.page, self.back) = (0, 0);
    }

    fn tap(&mut self, tap: Tap) {
        match tap {
            Tap::Dismiss => {}
            Tap::Exit if self.runs.iter().any(|r| r.job.is_some() && r.shown) => self.push(Page::Exit),
            Tap::Exit => self.quit = true,
            Tap::ExitYes => {
                for r in &self.runs {
                    if let Some(j) = &r.job {
                        j.stop();
                    }
                }
                self.quit = true;
            }
            Tap::Tab(t) => {
                self.stack.clear();
                (self.tab, self.page) = (t, 0);
            }
            Tap::Back => {
                if let Some(Page::Tidy(_)) = self.top() {
                    self.settings.welcomed = true;
                    self.save();
                }
                self.pop();
                self.keys = Keys::Small;
            }
            Tap::Settings => self.push(Page::Settings),
            Tap::Search => {
                self.text = match self.top() {
                    Some(Page::Search(w)) => w.clone(),
                    _ => String::new(),
                };
                self.push(Page::Typing(Purpose::Search));
            }
            Tap::ClearSearch => self.pop(),
            Tap::Page(by) => self.turn(by),
            Tap::Filter(f) => (self.filter, self.page) = (f, 0),
            Tap::Item(i) => self.chose(i),
            Tap::Details(i) => match self.targets.get(i).cloned() {
                Some(Target::Act(id) | Target::Open(id) | Target::Toggle(id)) => self.push(Page::Item(id)),
                // In Tidy, a row that can't be ticked still has a page.
                Some(Target::Explain(id, _)) => self.push(Page::Item(id)),
                _ => self.chose(i),
            },
            Tap::Pin(i) => {
                if let Some(id) = self.pins().get(i).cloned() {
                    self.start(&id, false);
                }
            }
            Tap::Run => match self.top().cloned() {
                Some(Page::Item(id)) => self.start(&id, false),
                Some(Page::Output(r)) => {
                    let id = self.runs[r].id.clone();
                    self.pop();
                    self.start(&id, true);
                }
                Some(Page::Kept(k)) => {
                    if let Some(id) = self.settings.recent.get(k).map(|r| r.id.clone()) {
                        self.pop();
                        self.start(&id, true);
                    }
                }
                _ => {}
            },
            Tap::RunYes => {
                if let Some(Page::Ask(id)) = self.top().cloned() {
                    self.pop();
                    self.start(&id, true);
                }
            }
            Tap::Stop => {
                if let Some(Page::Output(r)) = self.top()
                    && let Some(j) = &self.runs[*r].job
                {
                    j.stop();
                }
            }
            Tap::Place(p) => {
                if let Some(Page::Item(id)) = self.top().cloned() {
                    let to = Where::ALL[p.min(2)];
                    let doubtful = matches!(self.act(&id), Some(Act::Sh(s))
                        if s.place == Where::Library && to != Where::Library && s.doubt.is_some()
                            && s.stays.is_none());
                    if doubtful {
                        self.push(Page::Doubt(id, to));
                    } else {
                        self.place(&id, to);
                    }
                }
            }
            Tap::PlaceAnyway => {
                if let Some(Page::Doubt(id, to)) = self.top().cloned() {
                    self.pop();
                    self.place(&id, to);
                }
            }
            Tap::ChooseShelf => {
                if let Some(Page::Item(id)) = self.top().cloned() {
                    self.push(Page::MoveTo(id));
                }
            }
            Tap::PinIt => {
                if let Some(Page::Item(id)) = self.top().cloned() {
                    let on = !self.settings.pins.contains(&id);
                    if on && self.pins().len() >= 8 {
                        return self.say("Home has room for eight pins. Unpin something first.");
                    }
                    self.settings.pin(&id, on);
                    self.save();
                }
            }
            Tap::AskFirst => {
                if let Some(Page::Item(id)) = self.top().cloned() {
                    if !self.settings.ask.remove(&id) {
                        self.settings.ask.insert(id);
                    }
                    self.save();
                }
            }
            Tap::NewShelf => {
                self.text.clear();
                let id = match self.top() {
                    Some(Page::MoveTo(id)) => Some(id.clone()),
                    _ => None,
                };
                self.push(Page::Typing(Purpose::NewShelf(id)));
            }
            Tap::RenameShelf => {
                if let Some(Page::Shelf(Shelf::Named(n))) = self.top().cloned() {
                    self.text = n.clone();
                    self.push(Page::Typing(Purpose::Rename(n)));
                }
            }
            Tap::RemoveShelf => {
                if let Some(Page::Shelf(Shelf::Named(n))) = self.top().cloned() {
                    self.push(Page::RemoveShelf(n));
                }
            }
            Tap::RemoveShelfYes => {
                if let Some(Page::RemoveShelf(n)) = self.top().cloned() {
                    self.settings.remove_shelf(&n);
                    self.save();
                    self.pop();
                    self.pop();
                }
            }
            // Nothing is ticked to start with: some scriptlets are other apps' way in.
            Tap::Tidy => self.push(Page::Tidy(BTreeSet::new())),
            Tap::TidyYes => self.tidy(),
            Tap::TidyNo => {
                self.settings.welcomed = true;
                self.save();
                self.pop();
            }
            Tap::Look(l) => {
                self.look = l;
                self.settings.look = l.key().into();
                self.save();
            }
            Tap::Problems => self.push(Page::Problems),
            Tap::Key(ch) => {
                self.text.push(ch);
                if self.keys == Keys::Big {
                    self.keys = Keys::Small;
                }
            }
            Tap::Shift => self.keys = if self.keys == Keys::Big { Keys::Small } else { Keys::Big },
            Tap::Symbols => self.keys = if self.keys == Keys::Signs { Keys::Small } else { Keys::Signs },
            Tap::Rub => {
                self.text.pop();
            }
            Tap::Done => self.typed(),
        }
    }

    /// A row was tapped.
    fn chose(&mut self, i: usize) {
        let Some(t) = self.targets.get(i).cloned() else { return };
        match t {
            Target::Act(id) => self.start(&id, false),
            Target::Open(id) => self.push(Page::Item(id)),
            Target::Toggle(id) => {
                if let Some(Page::Tidy(chosen)) = self.stack.last_mut()
                    && !chosen.remove(&id)
                {
                    chosen.insert(id);
                }
            }
            Target::Shelf(s) => self.push(Page::Shelf(s)),
            Target::Kept(k) => self.push(Page::Kept(k)),
            Target::Live(r) => self.push(Page::Output(r)),
            Target::Choose(shelf) => {
                if let Some(Page::MoveTo(id)) = self.top().cloned() {
                    self.settings.put(&id, shelf.as_deref());
                    self.save();
                    self.pop();
                }
            }
            Target::NewShelf => self.tap(Tap::NewShelf),
            Target::Explain(_, why) => self.say(why),
            Target::Nothing => self.dirty = false,
        }
    }

    fn typed(&mut self) {
        let text = self.text.trim().to_string();
        let Some(Page::Typing(purpose)) = self.top().cloned() else { return };
        self.keys = Keys::Small;
        match purpose {
            Purpose::Search => {
                self.pop();
                if matches!(self.top(), Some(Page::Search(_))) {
                    self.pop();
                }
                if !text.is_empty() {
                    self.push(Page::Search(text));
                }
            }
            _ if text.is_empty() => self.pop(),
            Purpose::NewShelf(id) => {
                if self.settings.shelves.iter().any(|s| s.name == text) {
                    return self.say(format!("There is already a shelf called {text}."));
                }
                self.pop();
                match id {
                    Some(id) => {
                        self.settings.put(&id, Some(&text));
                        // Off the shelf-choosing page too: it's done.
                        self.pop();
                    }
                    None => self.settings.shelves.push(crate::settings::Shelf { name: text, items: vec![] }),
                }
                self.save();
            }
            Purpose::Rename(old) => {
                if old == text {
                    return self.pop();
                }
                if let Err(e) = self.settings.rename_shelf(&old, &text) {
                    return self.say(e);
                }
                self.save();
                self.pop();
                if let Some(Page::Shelf(s)) = self.stack.last_mut() {
                    *s = Shelf::Named(text);
                }
            }
        }
    }

    fn pins(&self) -> Vec<String> {
        self.settings.pins.iter().filter(|p| self.shown(p)).cloned().collect()
    }

    /// Runs something, or opens it if it's a menu. `sure` skips asking first.
    fn start(&mut self, id: &str, sure: bool) {
        let Some(act) = self.act(id) else {
            return self.say("That isn't there any more.");
        };
        if let Act::Kual(e) = act
            && e.is_menu()
        {
            return self.push(Page::Menu(id.into()));
        }
        if !sure && self.settings.ask.contains(id) {
            return self.push(Page::Ask(id.into()));
        }
        match act {
            Act::Sh(s) => {
                let what = What::scriptlet(&s.path(&self.places), s.header.hooks);
                // A scriptlet that doesn't print to the screen is usually an app with a window of its
                // own, which then shows over Kelpie's.
                let (name, shown) = (s.name(), s.header.fbink);
                let id = id.to_string();
                let id = id.as_str();
                self.launch(id, &name, &what, shown, false, false);
            }
            Act::Kual(e) => {
                let e = e.clone();
                let Some(command) = e.command.clone() else { return };
                let what = What { command, cwd: e.cwd.clone() };
                match &e.internal {
                    Some(Internal::Status(m) | Internal::Breadcrumb(m)) if !m.is_empty() => {
                        self.say(m.clone())
                    }
                    _ => {}
                }
                if e.checked {
                    self.checked.insert(id.into());
                }
                if e.exitmenu {
                    self.note(id, &e.name, Some(0), vec![]);
                    self.handover = Some(what);
                    self.quit = true;
                    return;
                }
                let (name, refresh) = (e.name.clone(), e.refresh);
                self.launch(id, &name, &what, true, true, refresh);
            }
        }
    }

    fn launch(&mut self, id: &str, name: &str, what: &What, shown: bool, kual: bool, refresh: bool) {
        let index = self.runs.len();
        let send = self.send.clone();
        let tell = move |out: Out| {
            let done: Then = Box::new(move |app| app.heard(index, out));
            let _ = send.send(Msg::Done(done));
        };
        match run::start(what, tell) {
            Ok(job) => {
                let when = kindle::now();
                self.runs.push(Running {
                    id: id.into(),
                    name: name.into(),
                    when,
                    lines: vec![],
                    line: String::new(),
                    ended: None,
                    job: Some(job),
                    shown,
                    kual,
                    refresh,
                });
                self.note(id, name, None, vec![]);
                self.watch.live.fetch_add(1, Ordering::SeqCst);
                self.watch_apps();
                if shown {
                    self.push(Page::Output(index));
                } else {
                    self.say(format!("{name} has started."));
                }
            }
            Err(e) => self.say(format!("{name}: {e}")),
        }
    }

    /// Watches what is in front, on the Kindle, while something just started might cover Kelpie.
    fn watch_apps(&self) {
        let own = self.places.documents.join("Kelpie.sh");
        if !kindle::real() || !own.exists() || self.watch.on.swap(true, Ordering::SeqCst) {
            return;
        }
        let (watching, send) = (self.watch.clone(), self.send.clone());
        std::thread::spawn(move || {
            let mut w = kindle::Watch::new(kindle::active());
            loop {
                std::thread::sleep(Duration::from_secs(1));
                let ended = watching.ended.lock().unwrap().map(|t| t.elapsed().as_secs() as u32);
                match w.saw(&kindle::active(), watching.live.load(Ordering::SeqCst), ended) {
                    kindle::Next::Wait => continue,
                    kindle::Next::Stop => break,
                    kindle::Next::Reopen => {
                        let _ = send.send(Msg::Done(Box::new(App::came_back)));
                        kindle::open_scriptlet(&own);
                        break;
                    }
                }
            }
            watching.on.store(false, Ordering::SeqCst);
        });
    }

    /// Back in front after what it ran covered it. A page of nothing, from a scriptlet that
    /// started an app and ended, isn't worth coming back to.
    fn came_back(&mut self) {
        if let Some(Page::Output(i)) = self.top()
            && let Some(r) = self.runs.get(*i)
            && r.ended == Some(Some(0))
            && r.lines.is_empty()
            && r.line.is_empty()
        {
            self.pop();
        }
    }

    /// Notes a run in Recent.
    fn note(&mut self, id: &str, name: &str, code: Option<i32>, tail: Vec<String>) {
        let when = self.runs.iter().rev().find(|r| r.id == id).map_or_else(kindle::now, |r| r.when);
        self.settings.ran(Ran { id: id.into(), name: name.into(), when, code, tail });
        self.save();
    }

    /// News of something that is running.
    fn heard(&mut self, index: usize, out: Out) {
        let Some(r) = self.runs.get_mut(index) else { return };
        match out {
            Out::Lines(done, line) => {
                r.lines.extend(done);
                r.line = line;
                if r.lines.len() > MOST_LINES {
                    r.lines.drain(..r.lines.len() - MOST_LINES);
                }
            }
            Out::Ended(code) => {
                self.watch.live.fetch_sub(1, Ordering::SeqCst);
                *self.watch.ended.lock().unwrap() = Some(Instant::now());
                r.ended = Some(code);
                r.job = None;
                let mut tail = r.lines.clone();
                if !r.line.is_empty() {
                    tail.push(r.line.clone());
                }
                let quiet = tail.is_empty();
                tail.drain(..tail.len().saturating_sub(KEPT_LINES));
                let (id, name, shown, kual, refresh) =
                    (r.id.clone(), r.name.clone(), r.shown, r.kual, r.refresh);
                self.note(&id, &name, code, tail);
                if refresh {
                    self.menu = kual::load(&self.places.extensions, &self.model);
                }
                let on_show = self.top() == Some(&Page::Output(index));
                if kual && quiet && code == Some(0) && on_show {
                    self.pop();
                    self.say(format!("{name}: done."));
                } else if !shown || !on_show {
                    self.say(match code {
                        Some(0) => format!("{name} has finished."),
                        Some(c) => format!("{name} stopped with code {c}."),
                        None => format!("{name} was stopped."),
                    });
                }
            }
        }
    }

    /// Moves a scriptlet in or out of the library.
    fn place(&mut self, id: &str, to: Where) {
        let Some(Act::Sh(s)) = self.act(id) else { return };
        let s = s.clone();
        if s.place == to {
            return;
        }
        match scriptlet::move_to(&s, to, &self.places) {
            Ok(_) => {
                self.say(match to {
                    Where::Library => "It's back in the library. The library takes a few seconds to notice.",
                    Where::Kelpie => "It's out of the library, in Kelpie only.",
                    Where::Off => "It's put away. It's still on the Library tab.",
                });
                self.reload();
            }
            Err(e) => self.say(e),
        }
    }

    fn tidy(&mut self) {
        let Some(Page::Tidy(chosen)) = self.top().cloned() else { return };
        let mut moved = 0;
        let mut trouble = vec![];
        for id in &chosen {
            if let Some(Act::Sh(s)) = self.act(id) {
                match scriptlet::move_to(&s.clone(), Where::Kelpie, &self.places) {
                    Ok(_) => moved += 1,
                    Err(e) => trouble.push(e),
                }
            }
        }
        self.settings.welcomed = true;
        self.save();
        self.reload();
        self.pop();
        self.say(match (moved, trouble.first()) {
            (_, Some(e)) => e.clone(),
            (0, None) => "Nothing was moved.".into(),
            (n, None) => {
                format!("{} out of the library. It takes a few seconds to notice.", count(n, "scriptlet"))
            }
        });
    }

    // ---- what is on show ----

    fn pic(&self, a: Act) -> Pic {
        match a {
            Act::Sh(s) => Pic::Cover(self.icons.get(&s.id()).cloned().flatten()),
            Act::Kual(_) => Pic::Tile("K"),
        }
    }

    /// A row for something that can be run.
    fn act_row(&self, a: Act, target: Target, i: usize) -> Line {
        let (title, sub, more, hidden, ticked) = match a {
            Act::Sh(s) => {
                let sub = match (&s.header.author, s.place) {
                    (_, Where::Off) => "Turned off".to_string(),
                    (Some(a), _) => a.clone(),
                    (None, _) => "Scriptlet".into(),
                };
                (s.name(), sub, false, s.place != Where::Library, false)
            }
            Act::Kual(e) if e.is_menu() => {
                (e.name.clone(), format!("KUAL · {}", count(e.count(), "item")), true, false, false)
            }
            Act::Kual(e) => {
                (e.name.clone(), format!("KUAL · {}", e.from), false, false, self.checked.contains(&e.id))
            }
        };
        Line::Row(Row {
            title,
            sub,
            pic: self.pic(a),
            more,
            hidden,
            ticked,
            tap: (target != Target::Nothing).then_some(Tap::Item(i)),
            ..Row::default()
        })
    }

    /// Rows for things to run, and what each stands for.
    fn act_rows(&self, ids: &[String], open: bool, targets: &mut Vec<Target>) -> Vec<Line> {
        let mut lines = vec![];
        for id in ids {
            let Some(a) = self.act(id) else { continue };
            let t = if open { Target::Open(id.clone()) } else { Target::Act(id.clone()) };
            lines.push(self.act_row(a, t.clone(), targets.len()));
            targets.push(t);
        }
        lines
    }

    fn view(&self) -> (View, Vec<Target>) {
        let mut t = vec![];
        let view = match self.top() {
            None => self.tab_view(&mut t),
            Some(page) => self.page_view(page, &mut t),
        };
        (view, t)
    }

    fn tab_view(&self, t: &mut Vec<Target>) -> View {
        match self.tab {
            0 => {
                let pins = self
                    .pins()
                    .iter()
                    .filter_map(|id| self.act(id))
                    .map(|a| match a {
                        Act::Sh(s) => Tile {
                            name: s.name(),
                            art: self.icons.get(&s.id()).cloned().flatten(),
                            tile: None,
                        },
                        Act::Kual(e) => Tile { name: e.name.clone(), art: None, tile: Some("K") },
                    })
                    .collect();
                let shelves = self.shelves();
                if shelves.is_empty() {
                    return View::Empty {
                        title: "Kelpie",
                        words:
                            "There are no scriptlets or KUAL extensions on this Kindle yet. Scriptlets go in \
                                the documents folder, and KUAL's extensions in the extensions folder."
                                .into(),
                    };
                }
                let mut lines = vec![Line::Section("Shelves".into())];
                for s in shelves {
                    let ids = self.on_shelf(&s);
                    let sh = ids.iter().filter(|i| i.starts_with("sh:")).count();
                    let parts: Vec<String> = [(ids.len() - sh, "KUAL"), (sh, "scriptlet")]
                        .into_iter()
                        .filter(|(n, _)| *n > 0)
                        .map(|(n, w)| if w == "KUAL" { format!("{n} KUAL") } else { count(n, w) })
                        .collect();
                    let sub = if parts.is_empty() { "Empty".into() } else { parts.join(" · ") };
                    lines.push(Line::Row(Row {
                        title: s.name().into(),
                        sub,
                        pic: Pic::Folder,
                        more: true,
                        tap: Some(Tap::Item(t.len())),
                        ..Row::default()
                    }));
                    t.push(Target::Shelf(s));
                }
                let n = self.all().len();
                View::Tab {
                    title: "Kelpie",
                    search: Some(format!("Search {}", count(n, "action"))),
                    pins,
                    chips: None,
                    lines,
                }
            }
            1 => {
                let ids: Vec<String> = self.all().into_iter().map(|(id, _)| id).collect();
                let lines = self.act_rows(&ids, false, t);
                View::Tab { title: "All", search: None, pins: vec![], chips: None, lines }
            }
            2 => {
                if self.settings.recent.is_empty() {
                    return View::Empty {
                        title: "Recent",
                        words: "What you run shows here, with what it printed.".into(),
                    };
                }
                let mut lines = vec![];
                for (k, r) in self.settings.recent.iter().enumerate() {
                    let live = self.runs.iter().rposition(|x| x.id == r.id && x.when == r.when);
                    let running = live.is_some_and(|i| self.runs[i].ended.is_none());
                    let how = match (running, r.code) {
                        (true, _) => "running now".to_string(),
                        (_, Some(0)) => "finished".into(),
                        (_, Some(c)) => format!("ended with code {c}"),
                        (_, None) => "stopped".into(),
                    };
                    let pic = self.act(&r.id).map_or(Pic::Tile("?"), |a| self.pic(a));
                    lines.push(Line::Row(Row {
                        title: r.name.clone(),
                        sub: format!("Ran {} · {how}", kindle::clock(r.when)),
                        pic,
                        tap: Some(Tap::Item(t.len())),
                        hold: self.act(&r.id).is_some().then_some(Tap::Details(t.len())),
                        ..Row::default()
                    }));
                    t.push(match live {
                        Some(i) => Target::Live(i),
                        None => Target::Kept(k),
                    });
                }
                View::Tab { title: "Recent", search: None, pins: vec![], chips: None, lines }
            }
            _ => {
                let want =
                    [None, Some(Where::Library), Some(Where::Kelpie), Some(Where::Off)][self.filter.min(3)];
                let ids: Vec<String> = self
                    .scriptlets
                    .iter()
                    .filter(|s| want.is_none_or(|w| s.place == w))
                    .map(Scriptlet::id)
                    .collect();
                let mut lines = vec![];
                for id in &ids {
                    let Some(Act::Sh(s)) = self.act(id) else { continue };
                    let mut row = self.act_row(Act::Sh(s), Target::Open(id.clone()), t.len());
                    if let Line::Row(r) = &mut row {
                        r.sub = s.place.words().into();
                    }
                    lines.push(row);
                    t.push(Target::Open(id.clone()));
                }
                View::Tab { title: "Library", search: None, pins: vec![], chips: Some(self.filter), lines }
            }
        }
    }

    fn page_view(&self, page: &Page, t: &mut Vec<Target>) -> View {
        let list = |title: &str, hint: &str, lines: Vec<Line>| View::List {
            title: title.into(),
            hint: hint.into(),
            lines,
            bar: None,
        };
        match page {
            Page::Shelf(s) => {
                let ids = self.on_shelf(s);
                let mut lines = self.act_rows(&ids, false, t);
                if let Shelf::Named(_) = s {
                    lines.push(Line::Section("This shelf".into()));
                    for (title, tap) in [("Rename it", Tap::RenameShelf), ("Remove it", Tap::RemoveShelf)] {
                        lines.push(Line::Row(Row { title: title.into(), tap: Some(tap), ..Row::default() }));
                    }
                }
                let hint = if ids.is_empty() {
                    "Nothing is on this shelf yet. Hold anything elsewhere to put it here."
                } else {
                    "Tap to run. Hold for more."
                };
                list(s.name(), hint, lines)
            }
            Page::Menu(id) => {
                let Some(e) = self.menu.find(id) else {
                    return list("Gone", "That menu isn't there any more.", vec![]);
                };
                let ids: Vec<String> = e.children.iter().map(|c| c.id.clone()).collect();
                let lines = self.act_rows(&ids, false, t);
                list(
                    &e.name,
                    &format!("From KUAL's {} extension. Hold an item to pin it or shelve it.", e.from),
                    lines,
                )
            }
            Page::Search(words) => {
                let w = words.to_lowercase();
                let mut ids: Vec<String> = self
                    .scriptlets
                    .iter()
                    .filter(|s| s.place != Where::Off && s.name().to_lowercase().contains(&w))
                    .map(Scriptlet::id)
                    .collect();
                fn deep(items: &[Entry], w: &str, out: &mut Vec<String>) {
                    for e in items {
                        if e.name.to_lowercase().contains(w) {
                            out.push(e.id.clone());
                        }
                        deep(&e.children, w, out);
                    }
                }
                deep(&self.menu.items, &w, &mut ids);
                let lines = self.act_rows(&ids, false, t);
                let hint = if ids.is_empty() {
                    format!("Nothing is called anything like “{words}”.")
                } else {
                    String::new()
                };
                list(&format!("“{words}”"), &hint, lines)
            }
            Page::Item(id) => self.item_view(id, t),
            Page::Output(r) => {
                let r = &self.runs[*r];
                let mut lines = r.lines.clone();
                if !r.line.is_empty() {
                    lines.push(r.line.clone());
                }
                let state = match r.ended {
                    None => format!("Running · started {}", kindle::clock(r.when)),
                    Some(Some(0)) => "Finished".into(),
                    Some(Some(c)) => format!("Ended with code {c}"),
                    Some(None) => "Stopped".into(),
                };
                View::Output { title: r.name.clone(), state, lines, running: r.ended.is_none() }
            }
            Page::Kept(k) => {
                let Some(r) = self.settings.recent.get(*k) else { return list("Gone", "", vec![]) };
                let how = match r.code {
                    Some(0) => "finished".to_string(),
                    Some(c) => format!("ended with code {c}"),
                    None => "stopped".into(),
                };
                let state = format!("Ran {} · {how}", kindle::clock(r.when));
                View::Output { title: r.name.clone(), state, lines: r.tail.clone(), running: false }
            }
            Page::Typing(p) => {
                let (title, hint, done) = match p {
                    Purpose::Search => {
                        ("Search", "Scriptlets and KUAL items whose names have this in them.", "Search")
                    }
                    Purpose::NewShelf(Some(id)) => {
                        ("New shelf", &*format!("A shelf for {}.", self.name_of(id)), "Make")
                    }
                    Purpose::NewShelf(None) => ("New shelf", "Shelves keep things together on Home.", "Make"),
                    Purpose::Rename(_) => ("Rename shelf", "", "Rename"),
                };
                View::Keyboard { title: title.into(), hint: hint.into(), done }
            }
            Page::MoveTo(id) => {
                let now = self.settings.shelf_of(id);
                let mut lines = vec![];
                let mut add = |title: String, ticked: bool, target: Target, lines: &mut Vec<Line>| {
                    let pic = if target == Target::NewShelf { Pic::None } else { Pic::Folder };
                    lines.push(Line::Row(Row {
                        title,
                        ticked,
                        pic,
                        tap: Some(Tap::Item(t.len())),
                        ..Row::default()
                    }));
                    t.push(target);
                };
                for s in &self.settings.shelves {
                    add(
                        s.name.clone(),
                        now == Some(&s.name),
                        Target::Choose(Some(s.name.clone())),
                        &mut lines,
                    );
                }
                let default = if id.starts_with("sh:") { "Scriptlets" } else { "KUAL extensions" };
                add(
                    format!("{default} (no shelf of its own)"),
                    now.is_none(),
                    Target::Choose(None),
                    &mut lines,
                );
                add("New shelf…".into(), false, Target::NewShelf, &mut lines);
                list("Choose a shelf", &format!("Where {} goes on Home.", self.name_of(id)), lines)
            }
            Page::Doubt(id, to) => {
                let why = match self.act(id) {
                    Some(Act::Sh(s)) => s.doubt.as_ref().map_or(String::new(), |w| w.long.clone()),
                    _ => String::new(),
                };
                let what = if *to == Where::Off { "Turn it off" } else { "Move it anyway" };
                View::Question {
                    title: "Out of the library?".into(),
                    words: format!("{} may not work out of the library.", self.name_of(id)),
                    more: vec![why, "If it stops working, put it back in the library from its page.".into()],
                    buttons: vec![
                        ("Keep it in the library".into(), Tap::Back),
                        (what.into(), Tap::PlaceAnyway),
                    ],
                }
            }
            Page::Ask(id) => View::Question {
                title: "Run it?".into(),
                words: format!("Run {}?", self.name_of(id)),
                more: vec!["It asks first, as you asked. You can change that on its page.".into()],
                buttons: vec![("Run it".into(), Tap::RunYes), ("Go back".into(), Tap::Back)],
            },
            Page::RemoveShelf(n) => View::Question {
                title: "Remove shelf".into(),
                words: format!("Remove the shelf {n}?"),
                more: vec![
                    "What's on it stays on the Kindle, and goes back to the shelves Kelpie keeps by itself."
                        .into(),
                ],
                buttons: vec![("Remove it".into(), Tap::RemoveShelfYes), ("Keep it".into(), Tap::Back)],
            },
            Page::Exit => {
                let r = self.runs.iter().find(|r| r.job.is_some() && r.shown);
                View::Question {
                    title: "Leave Kelpie".into(),
                    words: format!("{} is still running.", r.map_or("Something", |r| &r.name)),
                    more: vec!["Leaving Kelpie stops it.".into()],
                    buttons: vec![("Stay".into(), Tap::Back), ("Stop it and leave".into(), Tap::ExitYes)],
                }
            }
            Page::Tidy(chosen) => {
                let mut lines = vec![];
                for s in self.scriptlets.iter().filter(|s| s.place == Where::Library) {
                    let id = s.id();
                    let may = scriptlet::may_move(s, Where::Kelpie).is_ok();
                    let mut row = self.act_row(Act::Sh(s), Target::Nothing, t.len());
                    if let Line::Row(r) = &mut row {
                        if may {
                            r.check = Some(chosen.contains(&id));
                        }
                        r.tap = Some(Tap::Item(t.len()));
                        // Holding it opens its page, as anywhere else.
                        r.hold = Some(Tap::Details(t.len()));
                        if let Some(why) = s.stays.as_ref().or(s.doubt.as_ref()) {
                            r.sub = why.short.into();
                        }
                    }
                    lines.push(row);
                    t.push(match (&s.stays, may) {
                        (_, true) => Target::Toggle(id),
                        (Some(why), false) => {
                            Target::Explain(id, format!("{} It has to stay in the library.", why.long))
                        }
                        (None, false) => Target::Nothing,
                    });
                }
                let n = chosen.len();
                View::List {
                    title: "Tidy the library".into(),
                    hint: "Ticked scriptlets leave the library and live in Kelpie only. Nothing is deleted, and \
                           any can go back later."
                        .into(),
                    lines,
                    bar: Some((
                        if n == 0 { "Move none".into() } else { format!("Move {n} into Kelpie") },
                        (n > 0).then_some(Tap::TidyYes),
                    )),
                }
            }
            Page::Settings => {
                let mut lines = vec![Line::Section("Look".into())];
                for l in Look::ALL {
                    lines.push(Line::Row(Row {
                        title: l.name().into(),
                        ticked: l == self.look,
                        tap: Some(Tap::Look(l)),
                        ..Row::default()
                    }));
                }
                lines.push(Line::Section("Scriptlets".into()));
                let n = self.movable().len();
                lines.push(Line::Row(Row {
                    title: "Tidy the library".into(),
                    sub: if n == 0 {
                        "None left to move".into()
                    } else {
                        format!("{} could leave it", count(n, "scriptlet"))
                    },
                    more: true,
                    tap: Some(Tap::Tidy),
                    ..Row::default()
                }));
                lines.push(Line::Section("KUAL".into()));
                let p = self.menu.problems.len();
                lines.push(Line::Row(Row {
                    title: format!("{} read", count(self.menu.extensions, "extension")),
                    sub: if p == 0 {
                        "No problems".into()
                    } else {
                        format!("{} — tap to see", count(p, "problem"))
                    },
                    more: p > 0,
                    tap: (p > 0).then_some(Tap::Problems),
                    ..Row::default()
                }));
                lines.push(Line::Row(Row {
                    title: "New shelf…".into(),
                    tap: Some(Tap::NewShelf),
                    ..Row::default()
                }));
                lines.push(Line::Section("About".into()));
                lines.push(Line::Row(Row {
                    title: format!("Kelpie {}", env!("CARGO_PKG_VERSION")),
                    sub: "Settings are in kelpie/settings.json on the USB drive".into(),
                    ..Row::default()
                }));
                list("Settings", "", lines)
            }
            Page::Problems => {
                let lines = self
                    .menu
                    .problems
                    .iter()
                    .map(|(file, why)| {
                        Line::Row(Row { title: why.clone(), sub: file.clone(), ..Row::default() })
                    })
                    .collect();
                list("Problems", "Kelpie shows what it can of these, as KUAL does.", lines)
            }
        }
    }

    fn item_view(&self, id: &str, t: &mut Vec<Target>) -> View {
        let Some(a) = self.act(id) else {
            return View::List {
                title: "Gone".into(),
                hint: "That isn't there any more.".into(),
                lines: vec![],
                bar: None,
            };
        };
        let row = |title: &str, sub: String, tap: Tap| {
            Line::Row(Row { title: title.into(), sub, tap: Some(tap), ..Row::default() })
        };
        let mut lines = vec![];
        let (name, sub, note, art, tile) = match a {
            Act::Sh(s) => {
                lines.push(row("Run it", String::new(), Tap::Run));
                lines.push(Line::Section("Where it shows".into()));
                let stuck = s.stays.as_ref().filter(|_| s.place == Where::Library);
                for (i, w) in Where::ALL.into_iter().enumerate() {
                    let sub = match w {
                        Where::Library => "In documents, as now in the library",
                        _ if stuck.is_some() => stuck.map_or("", |w| w.short),
                        Where::Kelpie if s.doubt.is_some() => "Out of the library, where it may not work",
                        Where::Kelpie => "Out of the library; only Kelpie runs it",
                        Where::Off => "Kept, but not on Home or any shelf",
                    };
                    lines.push(Line::Row(Row {
                        title: w.words().into(),
                        sub: sub.into(),
                        ticked: s.place == w,
                        tap: Some(Tap::Place(i)),
                        ..Row::default()
                    }));
                }
                let kind = if s.header.fbink { "Shows what it prints" } else { "Runs by itself" };
                let sub = s.header.author.clone().map_or(kind.to_string(), |a| format!("{a} · {kind}"));
                let path = s.path(&self.places);
                let shown = path.strip_prefix(&self.places.usb).unwrap_or(&path).display().to_string();
                (s.name(), sub, shown, self.icons.get(&s.id()).cloned().flatten(), None)
            }
            Act::Kual(e) => {
                let (label, sub) = if e.is_menu() {
                    ("Open it", count(e.count(), "item"))
                } else {
                    let how = if e.exitmenu { "Kelpie closes for it" } else { "Shows what it prints" };
                    ("Run it", how.to_string())
                };
                lines.push(row(label, String::new(), Tap::Run));
                let note = e.command.clone().unwrap_or_default();
                (e.name.clone(), format!("KUAL · from {} · {sub}", e.from), note, None, Some("K"))
            }
        };
        lines.push(Line::Section("In Kelpie".into()));
        let shelf =
            self.settings.shelf_of(id).map(String::from).unwrap_or_else(|| {
                if id.starts_with("sh:") { "Scriptlets" } else { "KUAL extensions" }.into()
            });
        lines.push(Line::Row(Row {
            title: "Shelf".into(),
            right: shelf,
            more: true,
            tap: Some(Tap::ChooseShelf),
            ..Row::default()
        }));
        lines.push(Line::Row(Row {
            title: "Pinned to Home".into(),
            check: Some(self.settings.pins.iter().any(|p| p == id)),
            tap: Some(Tap::PinIt),
            ..Row::default()
        }));
        lines.push(Line::Row(Row {
            title: "Ask before running".into(),
            check: Some(self.settings.ask.contains(id)),
            tap: Some(Tap::AskFirst),
            ..Row::default()
        }));
        let _ = t;
        View::About { name, sub, note, art, tile, lines }
    }

    fn draw(&mut self) {
        let (view, targets) = self.view();
        let mut ui =
            Ui { c: &mut self.c, f: &self.fonts, look: self.look, hits: vec![], holds: vec![], shown: 0..0 };
        let h = ui.c.h;
        let mut place = Place::Bottom;
        let mut scroll = self.scroll;
        match view {
            View::Tab { title, search, pins, chips, lines } => {
                let mut y = ui.top(title);
                if let Some(hint) = search {
                    y = ui.search_box(y, "", &hint);
                }
                y = ui.pins(y, &pins);
                if let Some(on) = chips {
                    y = ui.chips(y + 4.0, &FILTERS, on) + 4.0;
                }
                if lines.is_empty() && chips.is_some() {
                    ui.hint(y, "None of them.");
                }
                ui.list(y, h - TAB_BAR, &lines, self.page);
                ui.tabs(self.tab);
                place = Place::AboveTabs;
            }
            View::Empty { title, words } => {
                ui.top(title);
                ui.message(&words, None);
                ui.tabs(self.tab);
                place = Place::AboveTabs;
            }
            View::List { title, hint, lines, bar } => {
                let mut y = ui.sub(&title);
                if !hint.is_empty() {
                    y = ui.hint(y - 4.0, &hint) + 4.0;
                }
                let bottom = if bar.is_some() { h - TAB_BAR - 14.0 } else { h - 10.0 };
                ui.list(y, bottom, &lines, self.page);
                if let Some((label, yes)) = bar {
                    ui.bar(("Not now", Tap::TidyNo), (&label, yes));
                    place = Place::AboveTabs;
                }
            }
            View::About { name, sub, note, art, tile, lines } => {
                let y = ui.about(&About { name: &name, sub: &sub, note: &note, art, tile });
                ui.list(y, h - 10.0, &lines, self.page);
            }
            View::Output { title, state, lines, running } => {
                let y = ui.sub(&title);
                let l = ui.look;
                ui.c.text(ui.f, l.body(19.0), M, y + 20.0, Align::Left, look::SOFT, &state);
                let bottom = h - TAB_BAR - 64.0;
                let total = ui.output(y + 38.0, bottom, &lines, self.back, running);
                let fits = (((bottom - y - 38.0 - 24.0) / 23.0) as usize).max(1);
                scroll = (total, fits);
                let yes = if running { ("Stop", Some(Tap::Stop)) } else { ("Run again", Some(Tap::Run)) };
                ui.bar(("Back", Tap::Back), yes);
                place = Place::AboveTabs;
            }
            View::Question { title, words, more, buttons } => {
                let more: Vec<&str> = more.iter().map(String::as_str).collect();
                let buttons: Vec<(&str, Tap)> = buttons.iter().map(|(s, t)| (s.as_str(), *t)).collect();
                ui.question(&title, &words, &more, &buttons);
            }
            View::Keyboard { title, hint, done } => {
                ui.keyboard(&Typing { title: &title, hint: &hint, text: &self.text, keys: self.keys, done });
                place = Place::AboveKeyboard;
            }
        }
        if let Some(n) = &self.notice {
            ui.notice(n, place);
        }
        (self.hits, self.holds) = (ui.hits, ui.holds);
        self.targets = targets;
        self.scroll = scroll;
        self.dirty = false;
    }
}

/// A scriptlet's picture, small and grey, on white where it's see-through, and with room added to
/// make it the shape of a cover, so that a square icon isn't cut.
fn picture(bytes: &[u8]) -> Option<Image> {
    let img = image::load_from_memory(bytes).ok()?.thumbnail(240, 240).to_rgba8();
    let (w, h) = (img.width() as usize, img.height() as usize);
    let (cw, ch) = if h * 3 >= w * 4 { (w, h) } else { (w, (w * 4).div_ceil(3)) };
    let (cw, ch) = if cw * 4 < ch * 3 { ((ch * 3).div_ceil(4), ch) } else { (cw, ch) };
    let (ox, oy) = ((cw - w) / 2, (ch - h) / 2);
    let mut px = vec![255u8; cw * ch];
    for (x, y, p) in img.enumerate_pixels() {
        let [r, g, b, a] = p.0;
        let grey = 0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32;
        let a = a as f32 / 255.0;
        px[(y as usize + oy) * cw + x as usize + ox] = (grey * a + 255.0 * (1.0 - a)).round() as u8;
    }
    Some(Image { w: cw, h: ch, px })
}

fn count(n: usize, what: &str) -> String {
    format!("{n} {what}{}", if n == 1 { "" } else { "s" })
}

fn canvas((w, h): (u32, u32)) -> Canvas {
    // Every Kindle so far has one of three densities, and its width gives it away.
    let dpi = match w.min(h) {
        0..=700 => 167.0,
        701..=1000 => 212.0,
        _ => 300.0,
    };
    Canvas::new(w.max(1), h.max(1), dpi)
}
