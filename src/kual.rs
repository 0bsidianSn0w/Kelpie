//! KUAL's extensions: folders under `extensions` with a `config.xml` naming JSON menus. Kelpie reads
//! them as KUAL does, so that the same extensions work unchanged.

use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

/// KUAL won't go deeper than this in a menu.
const DEEPEST: usize = 10;

/// A message KUAL shows when an item is chosen, before anything runs.
#[derive(Clone, Debug, PartialEq)]
pub enum Internal {
    Breadcrumb(String),
    Status(String),
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub name: String,
    /// "kual:" and the names on the way to it, which stay the same as long as the menu does.
    pub id: String,
    /// What to run, in the extension's folder: the action and its parameters.
    pub command: Option<String>,
    pub cwd: PathBuf,
    /// The name of the extension it comes from, for saying where it's from.
    pub from: String,
    pub priority: i32,
    order: usize,
    /// KUAL closes before running it, for things that take over the screen.
    pub exitmenu: bool,
    /// Ticked once it has been run.
    pub checked: bool,
    /// The menus are read again afterwards, as running it may change them.
    pub refresh: bool,
    /// KUAL shows the command it ran.
    pub status: bool,
    /// KUAL shows the time it ran.
    pub date: bool,
    pub internal: Option<Internal>,
    pub children: Vec<Entry>,
    condition: Option<String>,
    hidden: bool,
}

impl Entry {
    pub fn is_menu(&self) -> bool {
        !self.children.is_empty()
    }

    /// How many things can be run under it.
    pub fn count(&self) -> usize {
        if self.is_menu() { self.children.iter().map(Entry::count).sum() } else { 1 }
    }
}

#[derive(Default)]
pub struct Menu {
    pub items: Vec<Entry>,
    /// What couldn't be read, file by file.
    pub problems: Vec<(String, String)>,
    /// `KUAL.cfg`, with the `KUAL_` taken off the names.
    pub config: HashMap<String, String>,
    pub extensions: usize,
}

impl Menu {
    /// Finds an item anywhere in the menus.
    pub fn find(&self, id: &str) -> Option<&Entry> {
        fn look<'a>(items: &'a [Entry], id: &str) -> Option<&'a Entry> {
            items.iter().find_map(|e| if e.id == id { Some(e) } else { look(&e.children, id) })
        }
        look(&self.items, id)
    }
}

/// What is known when deciding whether to show an item.
struct Facts<'a> {
    model: &'a str,
    config: &'a HashMap<String, String>,
    /// Extensions by folder name and by the id in their `config.xml`.
    names: HashSet<String>,
}

/// Reads every extension, as KUAL would show them.
pub fn load(dir: &Path, model: &str) -> Menu {
    let mut menu = Menu { config: read_config(&dir.join("KUAL.cfg")), ..Menu::default() };
    let cfg = |k: &str| menu.config.get(k).cloned();
    let depth = cfg("search_depth").and_then(|d| d.parse().ok()).filter(|d| (1..=10).contains(d)).unwrap_or(2);
    let follow = !cfg("nofollow").is_some_and(|v| v.eq_ignore_ascii_case("true"));
    let exclude = cfg("search_exclude_paths").filter(|v| !v.is_empty()).unwrap_or_else(|| "system".into());
    let exclude: Vec<&str> = exclude.split(';').map(str::trim).filter(|s| !s.is_empty()).collect();
    let mut found = vec![];
    let mut seen = HashSet::new();
    find_configs(dir, dir, 0, depth, follow, &exclude, &mut seen, &mut found);
    found.sort();
    let mut names = HashSet::new();
    let mut order = 0;
    for file in found {
        let shown = file.strip_prefix(dir).unwrap_or(&file).to_string_lossy().into_owned();
        let (id, menus) = match fs::read_to_string(&file).map_err(|e| e.to_string()).and_then(|x| read_xml(&x)) {
            Ok(r) => r,
            Err(e) => {
                menu.problems.push((shown, e));
                continue;
            }
        };
        let cwd = file.parent().unwrap_or(dir).to_path_buf();
        let folder = cwd.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        if menus.is_empty() {
            menu.problems.push((shown, "It names no JSON menu.".into()));
            continue;
        }
        let mut any = false;
        for m in menus {
            let path = cwd.join(&m);
            let shown = path.strip_prefix(dir).unwrap_or(&path).to_string_lossy().into_owned();
            match read_menu(&path, &cwd, &folder, &mut order, &mut menu.problems) {
                Ok(items) => {
                    any = true;
                    menu.items.extend(items);
                }
                Err(e) => menu.problems.push((shown, e)),
            }
        }
        if any {
            menu.extensions += 1;
            names.insert(folder);
            names.extend(id);
        }
    }
    let facts = Facts { model, config: &menu.config, names };
    let mut problems = vec![];
    prune(&mut menu.items, &facts, &mut problems);
    menu.problems.extend(problems);
    if !cfg("collate").is_some_and(|v| v.eq_ignore_ascii_case("false")) {
        collate(&mut menu.items);
    }
    match cfg("sort_mode").unwrap_or_else(|| "ABC".into()).to_uppercase().as_str() {
        "123" => sort(&mut menu.items, true, true),
        "ABC!" => sort(&mut menu.items, false, true),
        _ => sort(&mut menu.items, false, false),
    }
    name_ids(&mut menu.items, "kual:");
    menu
}

fn read_config(path: &Path) -> HashMap<String, String> {
    let text = fs::read_to_string(path).unwrap_or_default();
    let mut out = HashMap::new();
    for line in text.lines().map(str::trim).filter(|l| !l.starts_with('#')) {
        let Some((k, v)) = line.split_once('=') else { continue };
        let Some(k) = k.trim().strip_prefix("KUAL_").filter(|k| !k.is_empty()) else { continue };
        let v = v.trim();
        let v = ['"', '\'']
            .iter()
            .find_map(|q| v.strip_prefix(*q).and_then(|v| v.strip_suffix(*q)))
            .unwrap_or(v);
        out.insert(k.to_string(), v.to_string());
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn find_configs(
    root: &Path,
    dir: &Path,
    depth: usize,
    most: usize,
    follow: bool,
    exclude: &[&str],
    seen: &mut HashSet<(u64, u64)>,
    out: &mut Vec<PathBuf>,
) {
    use std::os::unix::fs::MetadataExt;
    let meta = if follow { fs::metadata(dir) } else { fs::symlink_metadata(dir) };
    let Ok(meta) = meta else { return };
    // A link back up would otherwise go round for ever.
    if !meta.is_dir() || !seen.insert((meta.dev(), meta.ino())) {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        let path = e.path();
        let rel = path.strip_prefix(root).unwrap_or(&path).to_string_lossy().into_owned();
        if exclude.iter().any(|x| rel == *x || rel.starts_with(&format!("{x}/"))) {
            continue;
        }
        let meta = if follow { fs::metadata(&path) } else { fs::symlink_metadata(&path) };
        let Ok(meta) = meta else { continue };
        if meta.is_dir() && depth < most {
            find_configs(root, &path, depth + 1, most, follow, exclude, seen, out);
        } else if meta.is_file() && e.file_name() == "config.xml" {
            out.push(path);
        }
    }
}

/// The id and JSON menus that a `config.xml` names.
fn read_xml(text: &str) -> Result<(Option<String>, Vec<String>), String> {
    let doc = roxmltree::Document::parse_with_options(
        text,
        roxmltree::ParsingOptions { allow_dtd: true, ..Default::default() },
    )
    .map_err(|e| format!("Its XML can't be read: {e}"))?;
    let ext = doc
        .descendants()
        .find(|n| n.has_tag_name("extension"))
        .ok_or("It isn't a KUAL extension's config.xml.")?;
    let text = |n: roxmltree::Node| n.text().unwrap_or("").trim().to_string();
    let id = ext.descendants().find(|n| n.has_tag_name("id")).map(text).filter(|s| !s.is_empty());
    let menus = ext
        .descendants()
        .filter(|n| n.has_tag_name("menu") && n.attribute("type") == Some("json"))
        .map(text)
        .filter(|s| !s.is_empty())
        .collect();
    Ok((id, menus))
}

fn read_menu(
    path: &Path,
    cwd: &Path,
    from: &str,
    order: &mut usize,
    problems: &mut Vec<(String, String)>,
) -> Result<Vec<Entry>, String> {
    let text = fs::read_to_string(path).map_err(|e| format!("It can't be read: {e}"))?;
    let json: Value = serde_json::from_str(&relax(&text)).map_err(|e| format!("Its JSON can't be read: {e}"))?;
    let items = json.get("items").and_then(Value::as_array).ok_or("It has no list of items.")?;
    let shown = path.to_string_lossy().into_owned();
    let mut out = vec![];
    for item in items {
        if let Some(e) = entry(item, cwd, from, 0, order, &shown, problems) {
            out.push(e);
        }
    }
    Ok(out)
}

fn entry(
    v: &Value,
    cwd: &Path,
    from: &str,
    depth: usize,
    order: &mut usize,
    file: &str,
    problems: &mut Vec<(String, String)>,
) -> Option<Entry> {
    if depth >= DEEPEST {
        problems.push((file.into(), format!("A menu goes deeper than {DEEPEST} levels.")));
        return None;
    }
    let s = |k: &str| match v.get(k)? {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    };
    // KUAL takes 1, "1", true and "true", and so on.
    let flag = |k: &str, or: bool| match v.get(k) {
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_i64().map_or(or, |n| n != 0),
        Some(Value::String(s)) => match s.trim() {
            "true" | "1" => true,
            "false" | "0" => false,
            _ => or,
        },
        _ => or,
    };
    let name = s("name").filter(|n| !n.trim().is_empty());
    let children: Vec<Value> = v.get("items").and_then(Value::as_array).cloned().unwrap_or_default();
    let has_items = v.get("items").is_some_and(Value::is_array);
    let action = s("action");
    let (Some(name), true) = (name, action.is_some() || has_items) else {
        problems.push((file.into(), "An item has no name, or nothing to do.".into()));
        return None;
    };
    *order += 1;
    let internal = s("internal").filter(|_| !has_items).and_then(|i| {
        let (kind, rest) = i.split_once(' ').unwrap_or((&i, ""));
        match kind {
            "breadcrumb" => Some(Internal::Breadcrumb(rest.into())),
            "status" => Some(Internal::Status(rest.into())),
            _ => None,
        }
    });
    let command = action.map(|a| match s("params").filter(|p| !p.is_empty()) {
        Some(p) => format!("{a} {p}"),
        None => a,
    });
    let mut e = Entry {
        name: name.trim().to_string(),
        id: String::new(),
        command: if has_items { None } else { command },
        cwd: cwd.to_path_buf(),
        from: from.into(),
        priority: s("priority").and_then(|p| p.trim().parse().ok()).unwrap_or(0),
        order: *order,
        exitmenu: flag("exitmenu", true),
        checked: flag("checked", false),
        refresh: flag("refresh", false),
        status: flag("status", true),
        date: flag("date", false),
        internal,
        children: vec![],
        condition: s("if"),
        hidden: flag("hidden", false),
    };
    for c in &children {
        if let Some(c) = entry(c, cwd, from, depth + 1, order, file, problems) {
            e.children.push(c);
        }
    }
    Some(e)
}

/// Takes out what a hand-written menu often has but JSON doesn't allow: comments and a comma
/// before a closing bracket.
fn relax(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    let mut in_string = false;
    while let Some(c) = chars.next() {
        if in_string {
            out.push(c);
            match c {
                '\\' => out.extend(chars.next()),
                '"' => in_string = false,
                _ => {}
            }
            continue;
        }
        match c {
            '"' => {
                in_string = true;
                out.push(c);
            }
            '/' if chars.peek() == Some(&'/') => {
                while chars.next_if(|c| *c != '\n').is_some() {}
            }
            '/' if chars.peek() == Some(&'*') => {
                chars.next();
                let mut last = ' ';
                for c in chars.by_ref() {
                    if last == '*' && c == '/' {
                        break;
                    }
                    last = c;
                }
            }
            ',' => {
                let mut look = chars.clone();
                while look.next_if(|c| c.is_whitespace()).is_some() {}
                if !matches!(look.peek(), Some(']' | '}')) {
                    out.push(c);
                }
            }
            _ => out.push(c),
        }
    }
    out
}

fn prune(items: &mut Vec<Entry>, facts: &Facts, problems: &mut Vec<(String, String)>) {
    items.retain_mut(|e| {
        if e.hidden {
            return false;
        }
        let keep = match e.condition.as_deref().map(|c| condition(c, &e.cwd, facts)) {
            None => true,
            Some(Ok(keep)) => keep,
            // KUAL shows an item whose condition it can't make sense of.
            Some(Err(why)) => {
                problems.push((e.from.clone(), format!("The condition for “{}”: {why}", e.name)));
                true
            }
        };
        if keep {
            let had = e.is_menu();
            prune(&mut e.children, facts, problems);
            // A menu whose every item went has nothing left to show.
            return !had || e.is_menu();
        }
        false
    });
}

/// Puts together menus with the same name, as KUAL does, so that extensions can share one.
fn collate(items: &mut Vec<Entry>) {
    let mut i = 0;
    while i < items.len() {
        if items[i].is_menu() {
            let mut j = i + 1;
            while j < items.len() {
                if items[j].is_menu() && items[j].name == items[i].name {
                    let more = items.remove(j).children;
                    items[i].children.extend(more);
                } else {
                    j += 1;
                }
            }
            collate(&mut items[i].children);
        }
        i += 1;
    }
}

fn sort(items: &mut [Entry], by_priority: bool, deep: bool) {
    if by_priority {
        items.sort_by_key(|e| (e.priority, e.order));
    } else {
        items.sort_by_key(|e| (e.name.to_lowercase(), e.order));
    }
    if deep {
        for e in items {
            sort(&mut e.children, by_priority, true);
        }
    }
}

fn name_ids(items: &mut [Entry], above: &str) {
    for e in items {
        e.id = format!("{above}{}", e.name.replace('/', "∕"));
        let above = format!("{}/", e.id);
        name_ids(&mut e.children, &above);
    }
}

/// KUAL's conditions are written backwards, operands first: `"bin/x" -f "a" "b" -o &&`.
fn condition(expr: &str, cwd: &Path, f: &Facts) -> Result<bool, String> {
    const OPS: [&str; 13] = ["-ext", "-gg!", "-gg", "-g!", "-g", "-z!", "-e", "-f", "-m", "-o", "&&", "||", "!"];
    let truth = |s: &str| !s.is_empty() && s != "0" && s != "false";
    let yes = |b: bool| if b { "1".to_string() } else { "0".to_string() };
    let path = |p: &str| if p.starts_with('/') { PathBuf::from(p) } else { cwd.join(p) };
    let mut stack: Vec<String> = vec![];
    let mut rest = expr;
    loop {
        rest = rest.trim_start();
        if rest.is_empty() {
            break;
        }
        // Operators need no space after them: `"x" -m!` is `-m` then `!`.
        if let Some(op) = OPS.iter().find(|o| !rest.starts_with('"') && rest.starts_with(**o)) {
            rest = &rest[op.len()..];
            let unary = matches!(*op, "!" | "-e" | "-f" | "-z!" | "-ext" | "-m");
            let x = stack.pop().ok_or(format!("Nothing for {op} to work on."))?;
            let result = if unary {
                match *op {
                    "!" => !truth(&x),
                    "-ext" => f.names.contains(&x),
                    "-m" => f.model == x,
                    _ => {
                        let m = fs::metadata(path(&x));
                        match *op {
                            "-e" => m.is_ok(),
                            "-f" => m.is_ok_and(|m| m.is_file()),
                            _ => m.is_ok_and(|m| m.is_file() && m.len() > 0),
                        }
                    }
                }
            } else {
                let y = stack.pop().ok_or(format!("Nothing for {op} to work on."))?;
                match *op {
                    "&&" => truth(&y) && truth(&x),
                    "||" => truth(&y) || truth(&x),
                    "-o" => f.config.get(&y).is_some_and(|v| *v == x),
                    // A grep: does the file `y` have a line matching `x`?
                    _ => {
                        let invert = op.ends_with('!');
                        match fs::read_to_string(path(&y)) {
                            Ok(text) => text.lines().any(|l| simple_match(&x, l)) != invert,
                            Err(_) if op.starts_with("-gg") => false,
                            Err(_) => return Err(format!("There's no file {y}.")),
                        }
                    }
                }
            };
            stack.push(yes(result));
            continue;
        }
        let (word, after) = if let Some(quoted) = rest.strip_prefix('"') {
            let mut word = String::new();
            let mut chars = quoted.char_indices();
            let mut end = None;
            while let Some((i, c)) = chars.next() {
                match c {
                    '"' => {
                        end = Some(i + 1);
                        break;
                    }
                    '\\' => match chars.next() {
                        Some((_, 'n')) => word.push('\n'),
                        Some((_, 't')) => word.push('\t'),
                        Some((_, c)) => word.push(c),
                        None => {}
                    },
                    c => word.push(c),
                }
            }
            (word, &quoted[end.ok_or("A quotation isn't closed.")?..])
        } else {
            let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
            (rest[..end].to_string(), &rest[end..])
        };
        stack.push(word);
        rest = after;
    }
    match stack.as_slice() {
        [one] => Ok(truth(one)),
        _ => Err("It doesn't add up to one answer.".into()),
    }
}

/// The part of extended regular expressions that conditions use: anchors, `.`, `*` and `+`, and
/// plain text. Anything else is taken literally.
fn simple_match(pattern: &str, line: &str) -> bool {
    fn here(p: &[char], s: &[char]) -> bool {
        match p {
            [] => true,
            ['$'] => s.is_empty(),
            [c, '*', rest @ ..] => {
                let mut i = 0;
                loop {
                    if here(rest, &s[i..]) {
                        return true;
                    }
                    if i < s.len() && (*c == '.' || s[i] == *c) {
                        i += 1;
                    } else {
                        return false;
                    }
                }
            }
            [c, '+', rest @ ..] => {
                !s.is_empty() && (*c == '.' || s[0] == *c) && here(&[&[*c, '*'][..], rest].concat(), &s[1..])
            }
            ['\\', c, rest @ ..] => s.first() == Some(c) && here(rest, &s[1..]),
            [c, rest @ ..] => !s.is_empty() && (*c == '.' || s[0] == *c) && here(rest, &s[1..]),
        }
    }
    let p: Vec<char> = pattern.chars().collect();
    let s: Vec<char> = line.chars().collect();
    if let Some(p) = p.strip_prefix(&['^']) {
        return here(p, &s);
    }
    (0..=s.len()).any(|i| here(&p, &s[i..]))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ext(root: &Path, dir: &str, id: &str, menu: &str) {
        let d = root.join(dir);
        fs::create_dir_all(&d).unwrap();
        let xml = format!(
            "<?xml version=\"1.0\"?>\n<extension><information><name>{dir}</name><id>{id}</id></information>\
             <menus><menu type=\"json\" dynamic=\"true\">menu.json</menu></menus></extension>"
        );
        fs::write(d.join("config.xml"), xml).unwrap();
        fs::write(d.join("menu.json"), menu).unwrap();
    }

    #[test]
    fn reads_menus_as_kual_does() {
        let t = tempfile::tempdir().unwrap();
        let root = t.path();
        ext(
            root,
            "helper",
            "helper",
            r#"{ "items": [ { "name": "Helper", "priority": 1, "items": [
                // People write comments.
                { "name": "Restart", "action": "./bin/restart.sh", "params": "now", "exitmenu": false, },
                { "name": "Only on a PW5", "action": "x", "if": "\"KindlePaperWhite5\" -m" },
                { "name": "Not on a PW5", "action": "x", "if": "\"KindlePaperWhite5\" -m!" },
                { "name": "Has a file", "action": "x", "if": "\"bin/restart.sh\" -f \"usbnet\" -ext &&" },
                { "name": "Hidden", "action": "x", "hidden": "true" },
                { "name": "Broken condition", "action": "x", "if": "-f" },
                { "name": "Nameless" }
            ] } ] }"#,
        );
        fs::create_dir_all(root.join("helper/bin")).unwrap();
        fs::write(root.join("helper/bin/restart.sh"), "echo").unwrap();
        ext(
            root,
            "usbnet",
            "usbnet",
            r#"{"items":[{"name":"Helper","items":[{"name":"USBNet","action":"u","checked":1}]},
               {"name":"KOReader","action":"/mnt/us/koreader/koreader.sh"}]}"#,
        );
        fs::create_dir_all(root.join("broken")).unwrap();
        fs::write(root.join("broken/config.xml"), "<extension><menus>").unwrap();
        let m = load(root, "KindlePaperWhite5");
        let names: Vec<_> = m.items.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["Helper", "KOReader"], "the two Helpers are one");
        let helper = &m.items[0];
        let names: Vec<_> = helper.children.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["Restart", "Only on a PW5", "Has a file", "Broken condition", "USBNet"]);
        let restart = m.find("kual:Helper/Restart").unwrap();
        assert_eq!(restart.command.as_deref(), Some("./bin/restart.sh now"));
        assert!(!restart.exitmenu && restart.status);
        assert_eq!(restart.cwd, root.join("helper"));
        assert!(m.find("kual:Helper/USBNet").unwrap().checked);
        assert_eq!(m.extensions, 2);
        let problems: Vec<_> = m.problems.iter().map(|p| p.1.as_str()).collect();
        assert!(problems.iter().any(|p| p.contains("XML")), "{problems:?}");
        assert!(problems.iter().any(|p| p.contains("no name")), "{problems:?}");
        assert!(problems.iter().any(|p| p.contains("Broken condition")), "{problems:?}");
    }

    #[test]
    fn conditions() {
        let t = tempfile::tempdir().unwrap();
        fs::write(t.path().join("f"), "alpha=1\nbeta=two\n").unwrap();
        fs::write(t.path().join("empty"), "").unwrap();
        let config = HashMap::from([("sort_mode".to_string(), "123".to_string())]);
        let facts = Facts { model: "KindleBasic4", config: &config, names: HashSet::from(["kterm".into()]) };
        let c = |e: &str| condition(e, t.path(), &facts);
        assert_eq!(c("\"f\" -f"), Ok(true));
        assert_eq!(c("\"empty\" -z!"), Ok(false));
        assert_eq!(c("\"empty\" -e \"nothing\" -e ||"), Ok(true));
        assert_eq!(c("\"f\" \"^beta=t.o$\" -g"), Ok(true));
        assert_eq!(c("\"f\" \"gamma\" -g!"), Ok(true));
        assert_eq!(c("\"nope\" \"x\" -gg"), Ok(false));
        assert!(c("\"nope\" \"x\" -g").is_err());
        assert_eq!(c("\"sort_mode\" \"123\" -o \"kterm\" -ext &&"), Ok(true));
        assert_eq!(c("\"KindleBasic4\" -m!"), Ok(false));
        assert!(c("&&").is_err());
    }

    #[test]
    fn relaxes_json() {
        assert_eq!(relax("{\"a\": [1, 2,], // x\n \"b\": \"//,]\" /* y */}"), "{\"a\": [1, 2], \n \"b\": \"//,]\" }");
    }
}
