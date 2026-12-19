//! What is particular to the Kindle: where things are, which model this is, and going home.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub const USB: &str = "/mnt/us";
const DATA: &str = "/var/local/kelpie";

pub fn real() -> bool {
    Path::new(USB).is_dir() && Path::new("/usr/bin/lipc-set-prop").exists()
}

/// Where everything is.
#[derive(Clone, Debug)]
pub struct Places {
    pub usb: PathBuf,
    /// The library's folder, where scriptlets show up as books.
    pub documents: PathBuf,
    /// KUAL's extensions, each in a folder with a `config.xml`.
    pub extensions: PathBuf,
    /// Kelpie's folder on the USB drive: settings, where people can see and copy them.
    pub own: PathBuf,
    /// Scriptlets that only Kelpie shows.
    pub hidden: PathBuf,
    /// Scriptlets that were put away.
    pub off: PathBuf,
    /// The lock and socket, which can't be on the USB drive's FAT.
    pub data: PathBuf,
}

impl Places {
    /// On a computer, everything is under `$KELPIE_HOME`.
    pub fn find() -> Places {
        if real() {
            return Places::under(Path::new(USB), DATA.into());
        }
        let home = std::env::var_os("KELPIE_HOME").map(PathBuf::from).unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".local/share/kelpie")
        });
        Places::under(&home.join("usb"), home.join("data"))
    }

    pub fn under(usb: &Path, data: PathBuf) -> Places {
        let own = usb.join("kelpie");
        Places {
            usb: usb.into(),
            documents: usb.join("documents"),
            extensions: usb.join("extensions"),
            hidden: own.join("scriptlets"),
            off: own.join("off"),
            own,
            data,
        }
    }
}

/// Asks the Kindle to put its home screen up.
pub fn home() {
    if real() {
        let _ = Command::new("lipc-set-prop")
            .args(["-s", "com.lab126.appmgrd", "start", "app://com.lab126.booklet.home"])
            .stdin(Stdio::null())
            .status();
    }
}

/// The app the library runs scriptlets in. Kelpie opens in it too, from `documents/Kelpie.sh`.
pub const LAUNCHER: &str = "tech.hackerdude.shell_integration.launcher";
/// The Kindle's home screen, and the library that shows next.
const HOMES: &[&str] = &["com.lab126.booklet.home", "com.lab126.KPPMainApp"];

/// The app in front, or nothing if the Kindle doesn't say.
pub fn active() -> String {
    Command::new("lipc-get-prop")
        .args(["-s", "com.lab126.appmgrd", "activeApp"])
        .stdin(Stdio::null())
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default()
}

/// Opens a scriptlet as the library does, which brings Kelpie to the front when it's its own.
pub fn open_scriptlet(path: &Path) {
    if real() {
        let _ = Command::new("lipc-set-prop")
            .args(["-s", "com.lab126.appmgrd", "start", &scriptlet_uri(path)])
            .stdin(Stdio::null())
            .status();
    }
}

fn scriptlet_uri(path: &Path) -> String {
    let mut s = format!("app://{LAUNCHER}");
    for b in path.as_os_str().as_encoded_bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'/' | b'.' | b'-' | b'_' | b'~' => s.push(*b as char),
            _ => s.push_str(&format!("%{b:02X}")),
        }
    }
    s
}

/// What to do, having looked at what's in front.
#[derive(Debug, PartialEq)]
pub enum Next {
    Wait,
    /// Bring Kelpie back.
    Reopen,
    /// Nothing more to watch for.
    Stop,
}

/// Something Kelpie runs may cover it and then leave the Kindle on its home screen: an app that
/// takes over the screen (Jobman starts the browser), or one that goes home when it closes. Kelpie
/// is still running behind, so it comes back then. Going home oneself leaves it be.
pub struct Watch {
    /// The app Kelpie is in.
    mine: String,
    /// Another app has been in front since.
    taken: bool,
    /// Looks at home so far, while something was still running.
    home: u32,
    /// Looks with nothing running and Kelpie in front.
    idle: u32,
}

impl Watch {
    /// After the last thing ends, how many looks before something it left running can't be
    /// expected to take over. Jobman takes 20 seconds.
    const GRACE: u32 = 90;
    /// How close together going home and something ending must be for the one to have done the other.
    const NEAR: u32 = 5;

    pub fn new(mine: String) -> Watch {
        Watch { mine, taken: false, home: 0, idle: 0 }
    }

    /// Looks, about once a second: at the app in front, at how many things are running, and how
    /// many seconds since the last of them ended.
    pub fn saw(&mut self, active: &str, live: usize, ended: Option<u32>) -> Next {
        if active.is_empty() {
            return Next::Wait;
        }
        if active == self.mine {
            (self.taken, self.home) = (false, 0);
            self.idle = if live > 0 { 0 } else { self.idle + 1 };
            return if self.idle > Self::GRACE { Next::Stop } else { Next::Wait };
        }
        if !HOMES.contains(&active) {
            (self.taken, self.home) = (true, 0);
            return Next::Wait;
        }
        if self.taken || ended.is_some_and(|e| e <= Self::NEAR) {
            return Next::Reopen;
        }
        // Still running: it may be about to end, having sent the Kindle home as it went.
        self.home += 1;
        if live > 0 && self.home <= Self::NEAR { Next::Wait } else { Next::Stop }
    }
}

/// The model, by KUAL's names, for extensions that only show some things on some Kindles.
/// FBInk, which the jailbreak puts on every Kindle, knows it.
pub fn model() -> String {
    if let Ok(m) = std::env::var("KELPIE_MODEL") {
        return m;
    }
    let out = ["/mnt/us/libkh/bin/fbink", "/var/local/kmc/bin/fbink", "fbink"].iter().find_map(|f| {
        Command::new(f).args(["-e", "-q"]).stdin(Stdio::null()).stderr(Stdio::null()).output().ok()
    });
    let text = out.map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
    model_from(&text)
}

/// Picks the device's name out of FBInk's answer, and gives it as KUAL names it.
pub fn model_from(fbink: &str) -> String {
    let name = fbink
        .split([';', '\n'])
        .find_map(|part| part.trim().strip_prefix("deviceName="))
        .map(|v| v.trim_matches(['\'', '"']).trim().trim_start_matches("Kindle ").to_string());
    // The longer names first, so that "PaperWhite 5" isn't taken for "PaperWhite".
    const NAMES: [(&str, &str); 21] = [
        ("PaperWhite 6", "KindlePaperWhite6"),
        ("PaperWhite 5", "KindlePaperWhite5"),
        ("PaperWhite 4", "KindlePaperWhite4"),
        ("PaperWhite 3", "KindlePaperWhite3"),
        ("PaperWhite 2", "KindlePaperWhite2"),
        ("PaperWhite", "KindlePaperWhite"),
        ("Basic 5", "KindleBasic5"),
        ("Basic 4", "KindleBasic4"),
        ("Basic 3", "KindleBasic3"),
        ("Basic 2", "KindleBasic2"),
        ("Basic", "KindleBasic"),
        ("Oasis 3", "KindleOasis3"),
        ("Oasis 2", "KindleOasis2"),
        ("Oasis", "KindleOasis"),
        ("Scribe ColorSoft", "KindleScribeColorSoft"),
        ("Scribe 3", "KindleScribe3"),
        ("Scribe 2", "KindleScribe2"),
        ("Scribe", "KindleScribe"),
        ("ColorSoft", "KindleColorSoft"),
        ("Voyage", "KindleVoyage"),
        ("Touch", "KindleTouch"),
    ];
    name.and_then(|n| NAMES.iter().find(|(f, _)| n.eq_ignore_ascii_case(f)).map(|(_, k)| k.to_string()))
        .unwrap_or_else(|| "Unknown".into())
}

/// Seconds since 1970.
pub fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// A time in words, by the Kindle's own clock.
#[allow(deprecated)] // time_t is what localtime_r takes, whatever its size.
pub fn clock(t: i64) -> String {
    // SAFETY: both are valid for the call, and `tm` is plain data.
    let parts = |t: i64| unsafe {
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&(t as libc::time_t), &mut tm);
        tm
    };
    let (then, today) = (parts(t), parts(now()));
    let hour = format!("{}:{:02}", then.tm_hour, then.tm_min);
    if (then.tm_year, then.tm_yday) == (today.tm_year, today.tm_yday) {
        return format!("today at {hour}");
    }
    const MONTHS: [&str; 12] =
        ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    format!("on {} {} at {hour}", then.tm_mday, MONTHS[then.tm_mon.clamp(0, 11) as usize])
}

#[cfg(test)]
mod tests {
    use super::{Next, Watch};

    const ME: &str = super::LAUNCHER;
    const HOME: &str = "com.lab126.booklet.home";

    fn looks(w: &mut Watch, seen: &[(&str, usize, Option<u32>)]) -> Vec<Next> {
        seen.iter().map(|(a, live, ended)| w.saw(a, *live, *ended)).collect()
    }

    #[test]
    fn comes_back_after_an_app_takes_over() {
        // Jobman: its script ends at once, the browser comes up, and closing it goes home.
        let mut w = Watch::new(ME.into());
        let seen = [(ME, 1, None), (ME, 0, Some(0)), (ME, 0, Some(20)), ("com.lab126.webview", 0, Some(21))];
        assert!(looks(&mut w, &seen).iter().all(|n| *n == Next::Wait));
        assert_eq!(w.saw("com.lab126.webview", 0, Some(300)), Next::Wait);
        assert_eq!(w.saw(HOME, 0, Some(301)), Next::Reopen);
    }

    #[test]
    fn comes_back_when_what_it_ran_goes_home() {
        // Jellied Eel's window covers Kelpie's, and it sends the Kindle home as it closes.
        let mut w = Watch::new(ME.into());
        assert_eq!(
            looks(&mut w, &[(ME, 1, None), (HOME, 1, None), (HOME, 1, None)]),
            [Next::Wait, Next::Wait, Next::Wait]
        );
        assert_eq!(w.saw("com.lab126.KPPMainApp", 0, Some(1)), Next::Reopen);
        let mut w = Watch::new(ME.into());
        assert_eq!(w.saw(HOME, 0, Some(2)), Next::Reopen);
    }

    #[test]
    fn stays_away_when_one_goes_home_oneself() {
        // Something long runs in the background, and the user goes home.
        let mut w = Watch::new(ME.into());
        let seen = [(HOME, 1, None); 6];
        assert_eq!(looks(&mut w, &seen).last(), Some(&Next::Stop));
        // Something ended a while ago.
        let mut w = Watch::new(ME.into());
        assert_eq!(w.saw(HOME, 0, Some(30)), Next::Stop);
        // Nothing took over in time.
        let mut w = Watch::new(ME.into());
        let n = (0..=Watch::GRACE + 1).map(|_| w.saw(ME, 0, Some(9))).last();
        assert_eq!(n, Some(Next::Stop));
        // The Kindle didn't say.
        assert_eq!(Watch::new(ME.into()).saw("", 0, Some(0)), Next::Wait);
    }

    #[test]
    fn opens_scriptlets_as_the_library_does() {
        assert_eq!(
            super::scriptlet_uri(std::path::Path::new("/mnt/us/documents/Kelpie.sh")),
            "app://tech.hackerdude.shell_integration.launcher/mnt/us/documents/Kelpie.sh"
        );
        assert!(super::scriptlet_uri(std::path::Path::new("/a b?.sh")).ends_with("/a%20b%3F.sh"));
    }

    #[test]
    fn names_models_as_kual_does() {
        assert_eq!(
            super::model_from("viewWidth=1072;deviceName='Kindle PaperWhite 5';"),
            "KindlePaperWhite5"
        );
        assert_eq!(super::model_from("deviceName='Basic 4'\n"), "KindleBasic4");
        assert_eq!(super::model_from(""), "Unknown");
    }
}
