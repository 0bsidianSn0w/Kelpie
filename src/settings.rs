//! What Kelpie remembers: shelves, pins, the look, and what was run lately. It's kept on the USB
//! drive as plain JSON, so it can be copied to another Kindle or put right by hand.

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

/// How many runs Recent keeps.
const RECENT: usize = 30;
/// How much of a run's output is kept with it.
pub const KEPT_LINES: usize = 60;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Shelf {
    pub name: String,
    /// Ids of actions, in the order they were put there.
    pub items: Vec<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Ran {
    pub id: String,
    pub name: String,
    pub when: i64,
    /// How it ended: an exit code, or nothing if it was stopped or is still going.
    pub code: Option<i32>,
    /// The end of what it printed.
    pub tail: Vec<String>,
}

#[derive(Serialize, Deserialize, Default, Debug)]
#[serde(default)]
pub struct Settings {
    pub look: String,
    pub shelves: Vec<Shelf>,
    pub pins: Vec<String>,
    /// Actions that ask first, because they're easy to tap by accident.
    pub ask: BTreeSet<String>,
    pub recent: Vec<Ran>,
    /// The first-run tidy-up has been offered.
    pub welcomed: bool,
    #[serde(skip)]
    file: PathBuf,
}

impl Settings {
    pub fn load(own: &Path) -> Settings {
        let file = own.join("settings.json");
        let mut s: Settings =
            fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        if s.look.is_empty() {
            s.look = "quiet".into();
        }
        s.file = file;
        s
    }

    pub fn save(&self) -> Result<(), String> {
        let dir = self.file.parent().ok_or("Kelpie has nowhere to keep its settings.")?;
        fs::create_dir_all(dir).map_err(|e| format!("Kelpie couldn't save its settings: {e}"))?;
        let json = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        // Written beside it first, so that a full drive can't leave half a file.
        let new = self.file.with_extension("new");
        fs::write(&new, json)
            .and_then(|()| fs::rename(&new, &self.file))
            .map_err(|e| format!("Kelpie couldn't save its settings: {e}"))
    }

    /// The shelf an action is on, if any.
    pub fn shelf_of(&self, id: &str) -> Option<&str> {
        self.shelves.iter().find(|s| s.items.iter().any(|i| i == id)).map(|s| s.name.as_str())
    }

    /// Puts an action on a shelf, taking it off any other. `None` takes it off them all.
    pub fn put(&mut self, id: &str, shelf: Option<&str>) {
        for s in &mut self.shelves {
            s.items.retain(|i| i != id);
        }
        if let Some(name) = shelf {
            match self.shelves.iter_mut().find(|s| s.name == name) {
                Some(s) => s.items.push(id.into()),
                None => self.shelves.push(Shelf { name: name.into(), items: vec![id.into()] }),
            }
        }
    }

    pub fn remove_shelf(&mut self, name: &str) {
        self.shelves.retain(|s| s.name != name);
    }

    pub fn rename_shelf(&mut self, from: &str, to: &str) -> Result<(), String> {
        if self.shelves.iter().any(|s| s.name == to) {
            return Err(format!("There is already a shelf called {to}."));
        }
        if let Some(s) = self.shelves.iter_mut().find(|s| s.name == from) {
            s.name = to.into();
        }
        Ok(())
    }

    pub fn pin(&mut self, id: &str, on: bool) {
        self.pins.retain(|p| p != id);
        if on {
            self.pins.push(id.into());
        }
    }

    /// Notes a run, or updates it if it's the one at the top.
    pub fn ran(&mut self, r: Ran) {
        if self.recent.first().is_some_and(|f| f.id == r.id && f.when == r.when) {
            self.recent[0] = r;
        } else {
            self.recent.insert(0, r);
            self.recent.truncate(RECENT);
        }
    }

    /// A scriptlet keeps its id when it moves; anything else that changes ids goes through here.
    pub fn forget(&mut self, id: &str) {
        self.put(id, None);
        self.pin(id, false);
        self.ask.remove(id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shelves_pins_and_saving() {
        let t = tempfile::tempdir().unwrap();
        let mut s = Settings::load(t.path());
        assert_eq!(s.look, "quiet");
        s.put("sh:a.sh", Some("Reading"));
        s.put("sh:b.sh", Some("Reading"));
        s.put("sh:a.sh", Some("System"));
        assert_eq!(s.shelf_of("sh:a.sh"), Some("System"));
        assert_eq!(s.shelves[0].items, ["sh:b.sh"]);
        s.pin("sh:a.sh", true);
        s.rename_shelf("System", "Tweaks").unwrap();
        assert!(s.rename_shelf("Tweaks", "Reading").is_err());
        s.save().unwrap();
        let again = Settings::load(t.path());
        assert_eq!(again.shelves, s.shelves);
        assert_eq!(again.pins, ["sh:a.sh"]);
        let mut again = again;
        again.forget("sh:a.sh");
        assert!(again.pins.is_empty() && again.shelf_of("sh:a.sh").is_none());
    }
}
