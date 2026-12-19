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
