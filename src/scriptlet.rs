//! Scriptlets: `.sh` files with a few header lines, which the jailbreak's SH Integration puts in the
//! Kindle's library. Kelpie lists them wherever they are, and can move them out of the library and
//! back again.

use crate::kindle::Places;
use std::fs;
use std::path::{Path, PathBuf};

/// The line that marks Kelpie's own scriptlet, which is never listed or moved.
pub const OURS: &str = "# Kelpie scriptlet";
/// SH Integration only looks at this many lines for its headers.
const HEADER_LINES: usize = 6;
/// Bigger than any script, small enough not to matter if a book is misnamed `.sh`.
const MOST: u64 = 8 << 20;

/// What the header lines say. Anything missing is left out, as SH Integration does.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Header {
    pub name: Option<String>,
    pub author: Option<String>,
    /// A `data:image/…;base64,` picture, or the path of one.
    pub icon: Option<String>,
    /// `# UseHooks`: the library runs `on_install` when it is added and `on_remove` when it goes.
    pub hooks: bool,
    /// Without `# DontUseFBInk` the library shows what it prints on the screen.
    pub fbink: bool,
    pub ours: bool,
}

impl Header {
    /// Reads the header from the start of a script, line by line as SH Integration does: a
    /// carriage return ends a line too, so "\r\n" counts as two.
    pub fn read(text: &str) -> Header {
        let mut h = Header { fbink: true, ..Header::default() };
        let value = |line: &str, key: &str| {
            line.strip_prefix(key).map(str::trim).filter(|v| !v.is_empty()).map(String::from)
        };
        for line in text.split(['\n', '\r']).take(HEADER_LINES) {
            if let Some(v) = value(line, "# Name: ") {
                h.name = Some(v);
            } else if let Some(v) = value(line, "# Author: ") {
                h.author = Some(v);
            } else if let Some(v) = value(line, "# Icon: ") {
                h.icon = Some(v);
            } else if line.starts_with("# UseHooks") {
                h.hooks = true;
            } else if line.starts_with("# DontUseFBInk") {
                h.fbink = false;
            }
        }
        // Ours says so further down too, where nothing else is read.
        h.ours = text.lines().take(12).any(|l| l.trim_end() == OURS);
        h
    }
}

/// Where a scriptlet's file is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Place {
    /// In `documents`, so it's in the Kindle's library as well.
    Library,
    /// In Kelpie's own folder, out of the library.
    Kelpie,
    /// Put away: listed nowhere but on Kelpie's Library tab.
    Off,
}

impl Place {
    pub const ALL: [Place; 3] = [Place::Library, Place::Kelpie, Place::Off];

    pub fn root(self, p: &Places) -> &Path {
        match self {
            Place::Library => &p.documents,
            Place::Kelpie => &p.hidden,
            Place::Off => &p.off,
        }
    }

    pub fn words(self) -> &'static str {
        match self {
            Place::Library => "In the library and Kelpie",
            Place::Kelpie => "Kelpie only",
            Place::Off => "Turned off",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Scriptlet {
    /// Its path under whichever folder it's in, which stays the same when it moves.
    pub rel: PathBuf,
    pub place: Place,
    pub header: Header,
    /// Why it has to stay in the library, if it does.
    pub stays: Option<Why>,
    /// Why it might not work out of the library, from reading it.
    pub doubt: Option<Why>,
}

/// A reason, short for a row and long for a notice.
#[derive(Clone, Debug, PartialEq)]
pub struct Why {
    pub short: &'static str,
    pub long: String,
}

/// Scriptlets known not to work out of `documents`: (file name, `# Name:`, why), either matching.
/// Names are matched without regard to case.
const KNOWN: &[(&str, &str, &str)] = &[(
    "jobman.sh",
    "Jobman",
    "Jobman starts itself again from documents/jobman.sh, so it only works from there.",
)];

/// Why a scriptlet has to stay in the library: it sets itself up there, or it's known not to work
/// anywhere else.
fn stays(rel: &Path, header: &Header) -> Option<Why> {
    if header.hooks {
        return Some(Why {
            short: "Sets itself up, so it stays",
            long: "It sets itself up when the library adds it, and the library would undo that if it \
                   left."
                .into(),
        });
    }
    let file = rel.file_name()?.to_string_lossy().to_lowercase();
    let name = header.name.as_deref().unwrap_or_default().to_lowercase();
    KNOWN
        .iter()
        .find(|(f, n, _)| file == *f || name == n.to_lowercase())
        .map(|(_, _, why)| Why { short: "Only works from the library", long: (*why).into() })
}

/// Signs in a script that it depends on where it is. `rel` is where it is under `documents`.
fn doubt(rel: &Path, text: &str) -> Option<Why> {
    // The picture in the header is long and says nothing about the rest.
    let body: String =
        text.split(['\n', '\r']).filter(|l| !l.trim_start().starts_with('#')).collect::<Vec<_>>().join("\n");
    let rel = rel.to_string_lossy();
    let mut why = vec![];
    if body.contains(&format!("documents/{rel}")) {
        why.push(format!("It names its own place, documents/{rel}, which it wouldn't be in any more."));
    } else if body.contains(&format!("{rel}.sdr")) || body.contains("$0.sdr") || body.contains("${0}.sdr") {
        why.push("It uses the folder the library keeps beside it, which would stay behind.".into());
    }
    let own_folder = [
        "dirname \"$0\"",
        "dirname $0",
        "dirname \"${0}\"",
        "${0%/*}",
        "readlink -f \"$0\"",
        "realpath \"$0\"",
    ];
    if own_folder.iter().any(|w| body.contains(w)) {
        why.push("It looks for files beside itself, which would stay behind in documents.".into());
    }
    (!why.is_empty()).then(|| Why { short: "May not work out of the library", long: why.join(" ") })
}

impl Scriptlet {
    pub fn id(&self) -> String {
        format!("sh:{}", self.rel.to_string_lossy())
    }

    pub fn path(&self, p: &Places) -> PathBuf {
        self.place.root(p).join(&self.rel)
    }

    pub fn name(&self) -> String {
        self.header.name.clone().unwrap_or_else(|| {
            self.rel.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned())
        })
    }
}

/// Every scriptlet, in the library and out of it, except Kelpie's own.
pub fn scan(p: &Places) -> Vec<Scriptlet> {
    let mut out = vec![];
    for place in Place::ALL {
        let root = place.root(p);
        let mut found = vec![];
        walk(root, root, 0, &mut found);
        for rel in found {
            let Some(text) = read(&root.join(&rel)) else { continue };
            let header = Header::read(&text);
            if !header.ours {
                let (stays, doubt) = (stays(&rel, &header), doubt(&rel, &text));
                out.push(Scriptlet { rel, place, header, stays, doubt });
            }
        }
    }
    out.sort_by_key(|s| s.name().to_lowercase());
    out
}

fn read(path: &Path) -> Option<String> {
    let meta = fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() > MOST {
        return None;
    }
    let bytes = fs::read(path).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

fn walk(root: &Path, dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        let name = e.file_name();
        let name = name.to_string_lossy();
        // The library keeps its notes on a book in a folder beside it.
        if name.starts_with('.') || name.ends_with(".sdr") {
            continue;
        }
        let path = e.path();
        let Ok(kind) = e.file_type() else { continue };
        if kind.is_dir() && depth < 8 {
            walk(root, &path, depth + 1, out);
        } else if kind.is_file()
            && name.ends_with(".sh")
            && let Ok(rel) = path.strip_prefix(root)
        {
            out.push(rel.to_path_buf());
        }
    }
}

/// Why a scriptlet can't go somewhere, if it can't.
pub fn may_move(s: &Scriptlet, to: Place) -> Result<(), String> {
    if s.place == to {
        return Err("It's there already.".into());
    }
    // Leaving the library runs a UseHooks script's `on_remove`, which undoes what `on_install` did.
    match &s.stays {
        Some(why) if s.place == Place::Library => Err(format!("{} It has to stay in the library.", why.long)),
        _ => Ok(()),
    }
}

/// Moves a scriptlet's file, keeping its place under the folder. The library notices on its own.
pub fn move_to(s: &Scriptlet, to: Place, p: &Places) -> Result<Scriptlet, String> {
    may_move(s, to)?;
    let (from, dest) = (s.path(p), to.root(p).join(&s.rel));
    if dest.exists() {
        return Err(format!("There is already a file at {}.", dest.display()));
    }
    if let Some(dir) = dest.parent() {
        fs::create_dir_all(dir).map_err(|e| format!("Can't make {}: {e}", dir.display()))?;
    }
    fs::rename(&from, &dest).map_err(|e| format!("Can't move {}: {e}", s.name()))?;
    // An empty folder left behind in Kelpie's own is just clutter.
    if s.place != Place::Library {
        let mut dir = from.parent();
        while let Some(d) = dir.filter(|d| *d != s.place.root(p)) {
            if fs::remove_dir(d).is_err() {
                break;
            }
            dir = d.parent();
        }
    }
    Ok(Scriptlet { place: to, ..s.clone() })
}

/// The bytes of a scriptlet's picture, from its header.
pub fn icon_bytes(s: &Scriptlet, p: &Places) -> Option<Vec<u8>> {
    use base64::Engine;
    let icon = s.header.icon.as_deref()?;
    if let Some(rest) = icon.strip_prefix("data:") {
        let (_, data) = rest.split_once(',')?;
        let data: String = data.chars().filter(|c| !c.is_whitespace() && *c != '=').collect();
        return base64::engine::general_purpose::STANDARD_NO_PAD.decode(data).ok();
    }
    let path = Path::new(icon);
    let path = if path.is_absolute() { path.to_path_buf() } else { s.path(p).parent()?.join(path) };
    // On a computer, a Kindle's absolute paths are looked for in the stand-in USB drive.
    let path = match path.strip_prefix(crate::kindle::USB) {
        Ok(rest) if !crate::kindle::real() => p.usb.join(rest),
        _ => path,
    };
    let meta = fs::metadata(&path).ok()?;
    (meta.len() < MOST).then(|| fs::read(&path).ok()).flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_headers_like_sh_integration() {
        let h = Header::read("#!/bin/sh\n# Name:  Jobman \n# Author: Someone\n# DontUseFBInk\necho hi\n");
        assert_eq!(h.name.as_deref(), Some("Jobman"));
        assert_eq!(h.author.as_deref(), Some("Someone"));
        assert!(!h.fbink && !h.hooks && !h.ours);
        // Only six lines count, and "\r\n" is two of them.
        let h = Header::read("#!/bin/sh\r\n# Author: A\r\n# UseHooks\r\n# Name: Late\n");
        assert!(h.hooks);
        assert_eq!(h.name, None);
        assert_eq!(Header::read("# Name: \n").name, None);
        assert!(Header::read("#!/bin/sh\n# Name: Kelpie\n# Kelpie scriptlet\n").ours);
    }

    #[test]
    fn moves_out_of_the_library_and_back() {
        let t = tempfile::tempdir().unwrap();
        let p = Places::under(&t.path().join("usb"), t.path().join("data"));
        fs::create_dir_all(p.documents.join("tools")).unwrap();
        fs::write(p.documents.join("tools/a.sh"), "# Name: A\n").unwrap();
        fs::write(p.documents.join("hooked.sh"), "# Name: H\n# UseHooks\n").unwrap();
        fs::write(p.documents.join("Kelpie.sh"), "# Name: Kelpie\n# Kelpie scriptlet\n").unwrap();
        fs::create_dir_all(p.documents.join("tools/a.sh.sdr")).unwrap();
        fs::write(p.documents.join("book.txt"), "").unwrap();
        let all = scan(&p);
        assert_eq!(all.iter().map(Scriptlet::name).collect::<Vec<_>>(), ["A", "H"]);
        let a = move_to(&all[0], Place::Kelpie, &p).unwrap();
        assert!(p.hidden.join("tools/a.sh").is_file() && !p.documents.join("tools/a.sh").exists());
        assert_eq!(a.id(), all[0].id());
        assert!(move_to(&all[1], Place::Off, &p).is_err());
        let off = move_to(&a, Place::Off, &p).unwrap();
        assert!(!p.hidden.join("tools").exists(), "the empty folder goes");
        move_to(&off, Place::Library, &p).unwrap();
        assert!(p.documents.join("tools/a.sh").is_file());
    }

    #[test]
    fn knows_which_must_stay_and_which_may_not_work() {
        let h = |t: &str| Header::read(t);
        let jobman = h("#!/bin/sh\n# Name: Jobman\n");
        assert!(stays(Path::new("jobman.sh"), &h("# Name: Other\n")).is_some());
        assert!(stays(Path::new("x/other.sh"), &jobman).is_some());
        assert!(stays(Path::new("x.sh"), &h("# UseHooks\n")).is_some());
        assert!(stays(Path::new("x.sh"), &h("# Name: Fine\n")).is_none());
        let d = |rel: &str, t: &str| doubt(Path::new(rel), t);
        assert!(d("a/b.sh", "setsid sh /mnt/us/documents/a/b.sh --again &\n").is_some());
        assert!(d("b.sh", "cd \"$(dirname \"$0\")\"\n./tool\n").is_some());
        assert!(d("b.sh", "cat \"${0%/*}/data\"\n").is_some());
        assert!(d("b.sh", "ls /mnt/us/documents/b.sh.sdr\n").is_some());
        assert!(d("b.sh", "echo hello\ncp a /mnt/us/documents/books/\n").is_none());
        // Headers say nothing about how it runs.
        assert!(d("b.sh", "# Icon: /mnt/us/documents/b.sh.png\necho hi\n").is_none());
    }

    #[test]
    fn decodes_pictures() {
        let t = tempfile::tempdir().unwrap();
        let p = Places::under(&t.path().join("usb"), t.path().join("data"));
        let s = |icon: &str| Scriptlet {
            rel: "x.sh".into(),
            place: Place::Library,
            header: Header { icon: Some(icon.into()), ..Header::default() },
            stays: None,
            doubt: None,
        };
        assert_eq!(icon_bytes(&s("data:image/png;base64,aGk="), &p).unwrap(), b"hi");
        fs::create_dir_all(&p.documents).unwrap();
        fs::write(p.documents.join("x.png"), b"png").unwrap();
        assert_eq!(icon_bytes(&s("x.png"), &p).unwrap(), b"png");
        assert_eq!(icon_bytes(&s("/mnt/us/documents/x.png"), &p).unwrap(), b"png");
    }
}
