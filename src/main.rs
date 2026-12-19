//! Kelpie: KUAL extensions and scriptlets in one launcher, for jailbroken Kindles.

mod app;
mod kindle;
mod kual;
mod run;
mod scriptlet;
mod settings;

use std::path::Path;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let result = match args[..] {
        [] | ["app"] => app::run(),
        ["stop"] => {
            app::stop();
            Ok(())
        }
        ["version"] => {
            println!("{}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        // What Kelpie finds, for checking a Kindle's extensions without the screen.
        ["list"] => {
            list();
            Ok(())
        }
        ["mockups", folder] => app::mockups(Path::new(folder), (600, 744)),
        ["icon", file] => app::icon(Path::new(file)),
        _ => Err("usage: kelpie [app | stop | version | list | mockups FOLDER | icon FILE]".into()),
    };
    if let Err(e) = result {
        eprintln!("{e}");
        std::process::exit(1);
    }
}

fn list() {
    let places = kindle::Places::find();
    for s in scriptlet::scan(&places) {
        println!("{:<40} {}  {}", s.name(), s.place.words(), s.rel.display());
        for (what, why) in [("stays", &s.stays), ("doubt", &s.doubt)] {
            if let Some(w) = why {
                println!("    {what}: {}", w.long);
            }
        }
    }
    let menu = kual::load(&places.extensions, &kindle::model());
    fn show(items: &[kual::Entry], depth: usize) {
        for e in items {
            let what = e.command.as_deref().unwrap_or("");
            println!("{}{} {}  {what}", "  ".repeat(depth), if e.is_menu() { ">" } else { "-" }, e.name);
            show(&e.children, depth + 1);
        }
    }
    show(&menu.items, 0);
    for (file, why) in &menu.problems {
        println!("! {file}: {why}");
    }
}
