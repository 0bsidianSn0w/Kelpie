//! Pictures of every page, from a made-up Kindle, to check how they look without one.

use super::{
    look::{INK, PAPER, SOFT, outline, wave_band},
    *,
};
use std::{fs, path::Path, sync::mpsc::channel};

/// Draws the pages in each look, at a size such as 600 by 744.
pub fn mockups(folder: &Path, size: (u32, u32)) -> Result<(), String> {
    let home = std::env::temp_dir().join(format!("kelpie-mockups-{}", std::process::id()));
    let result = draw_all(folder, size, &home);
    let _ = fs::remove_dir_all(&home);
    result
}

/// A made-up cover: stripes, rings or a checker, in greys.
fn cover(kind: u8) -> Vec<u8> {
    let (w, h) = (90u32, 120u32);
    let img = image::GrayImage::from_fn(w, h, |x, y| {
        let (fx, fy) = (x as f32 - 45.0, y as f32 - 60.0);
        let v = match kind {
            0 => ((x + y) / 12 % 2) as u8 * 200 + 30,
            1 => (((fx * fx + fy * fy).sqrt() / 9.0) as u32 % 2) as u8 * 180 + 40,
            2 => ((x / 15 + y / 15) % 2) as u8 * 150 + 70,
            _ => (y * 255 / h) as u8,
        };
        image::Luma([v])
    });
    let mut bytes = std::io::Cursor::new(vec![]);
    img.write_to(&mut bytes, image::ImageFormat::Png).expect("writing to memory");
    bytes.into_inner()
}

fn put(path: &Path, text: &str) -> Result<(), String> {
    fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
    fs::write(path, text).map_err(|e| e.to_string())
}

/// Scriptlets and KUAL extensions such as a Kindle might have.
pub fn kindle(places: &Places) -> Result<(), String> {
    use base64::Engine;
    let b64 = |k| base64::engine::general_purpose::STANDARD.encode(cover(k));
    let sh = |rel: &str, name: &str, author: &str, icon: Option<String>, more: &str| {
        let icon = icon.map_or(String::new(), |i| format!("# Icon: {i}\n"));
        let body = format!("#!/bin/sh\n# Name: {name}\n# Author: {author}\n{icon}{more}echo {name}\n");
        put(&places.documents.join(rel), &body)
    };
    sh("jobman.sh", "Jobman", "notmarek", Some(format!("data:image/png;base64,{}", b64(0))), "")?;
    sh(
        "KOReader.sh",
        "KOReader",
        "koreader",
        Some(format!("data:image/png;base64,{}", b64(1))),
        "# DontUseFBInk\n",
    )?;
    sh("tools/wifi.sh", "Wi-Fi reset", "", None, "")?;
    // One that keeps its tools beside it, which Kelpie warns about before hiding.
    sh(
        "tools/fonts.sh",
        "Install fonts",
        "",
        None,
        "cd \"$(dirname \"$0\")\" && cp fonts/* /mnt/us/fonts\n",
    )?;
    sh("tools/battery.sh", "Battery report", "", None, "")?;
    sh(
        "Hotfix.sh",
        "Hotfix",
        "KindleModding",
        Some(format!("data:image/png;base64,{}", b64(2))),
        "# UseHooks\n",
    )?;
    sh("screensaver.sh", "Screensaver switcher", "", Some(format!("data:image/png;base64,{}", b64(3))), "")?;
    put(&places.hidden.join("ssh.sh"), "# Name: Start SSH\n# Author: NiLuJe\necho ssh\n")?;
    put(&places.off.join("old.sh"), "# Name: Old backup\necho old\n")?;
    let ext = |dir: &str, id: &str, menu: &str| -> Result<(), String> {
        let d = places.extensions.join(dir);
        put(
            &d.join("config.xml"),
            &format!(
                "<?xml version=\"1.0\"?><extension><information><id>{id}</id></information>\
                 <menus><menu type=\"json\">menu.json</menu></menus></extension>"
            ),
        )?;
        put(&d.join("menu.json"), menu)
    };
    ext(
        "helper",
        "helper",
        r#"{"items":[{"name":"Helper","priority":1,"items":[
            {"name":"Restart framework","action":"./bin/restart.sh","exitmenu":true},
            {"name":"Show free space","action":"df -h /mnt/us","exitmenu":false},
            {"name":"Rotate screen","action":"./rotate.sh","exitmenu":false},
            {"name":"USB","items":[{"name":"USB network on","action":"./usbnet on","exitmenu":false},
                                    {"name":"USB network off","action":"./usbnet off","exitmenu":false}]}]}]}"#,
    )?;
    ext(
        "renameotron",
        "renameotron",
        r#"{"items":[{"name":"Rename-o-tron","items":[
            {"name":"Rename books","action":"./rename.sh","exitmenu":false},
            {"name":"Undo","action":"./undo.sh","exitmenu":false}]}]}"#,
    )?;
    ext(
        "fontsize",
        "fontsize",
        r#"{"items":[{"name":"Font size tweak","action":"./tweak.sh","exitmenu":false}]}"#,
    )?;
    Ok(())
}

fn draw_all(folder: &Path, size: (u32, u32), home: &Path) -> Result<(), String> {
    let places = Places::under(&home.join("usb"), home.join("data"));
    kindle(&places)?;
    let mut app = App::new(places, size, channel().0);
    // Pictures load on another thread on the Kindle: here they're wanted now.
    for s in app.scriptlets.clone() {
        let art = scriptlet::icon_bytes(&s, &app.places).and_then(|b| picture(&b)).map(Arc::new);
        app.icons.insert(s.id(), art);
    }
    fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    let shoot = |app: &mut App, name: &str| {
        for look in Look::ALL {
            app.look = look;
            app.draw();
            let file = folder.join(format!("{}-{name}.png", look.key()));
            app.c.map.save_png(&file).map_err(|e| e.to_string())?;
        }
        Ok::<_, String>(())
    };
    app.draw();
    for i in [0, 2, 3] {
        app.tap(Tap::Item(i));
    }
    shoot(&mut app, "tidy")?;
    app.tap(Tap::TidyNo);
    let id =
        |app: &App, name: &str| app.all().into_iter().find(|(_, n)| n == name).map(|(id, _)| id).unwrap();
    for (name, shelf) in [("Jobman", "Reading"), ("KOReader", "Reading"), ("Screensaver switcher", "Reading")]
    {
        let i = id(&app, name);
        app.settings.put(&i, Some(shelf));
    }
    for name in ["Jobman", "KOReader", "Helper", "Battery report"] {
        let i = id(&app, name);
        app.settings.pin(&i, true);
    }
    shoot(&mut app, "home")?;
    app.tab = 1;
    shoot(&mut app, "all")?;
    app.tab = 3;
    shoot(&mut app, "library")?;
    app.filter = 2;
    shoot(&mut app, "library-kelpie")?;
    app.filter = 0;
    app.tab = 0;
    app.stack = vec![Page::Shelf(Shelf::Named("Reading".into()))];
    shoot(&mut app, "shelf")?;
    let helper = id(&app, "Helper");
    app.stack = vec![Page::Menu(helper)];
    shoot(&mut app, "menu")?;
    let jobman = id(&app, "Jobman");
    app.stack = vec![Page::Item(jobman.clone())];
    shoot(&mut app, "item")?;
    let hotfix = id(&app, "Hotfix");
    app.stack = vec![Page::Item(hotfix)];
    shoot(&mut app, "item-hooks")?;
    let df = app.menu.items.iter().find(|e| e.name == "Helper").unwrap().children[1].id.clone();
    app.stack = vec![Page::Item(df)];
    shoot(&mut app, "item-kual")?;
    // A run, part way through.
    app.runs.push(Running {
        id: jobman.clone(),
        name: "Jobman".into(),
        when: kindle::now(),
        lines: [
            "Jobman 1.4 starting",
            "Looking for jobs in /mnt/us/documents/jobs",
            "Found 3 jobs: sync-notes, backup-clippings, fetch-news",
            "[sync-notes] Copying 12 files to /mnt/us/notes-backup/2026-12-19/highlights-and-notes",
            "[sync-notes] Done in 2.1 s",
            "[backup-clippings] My Clippings.txt is 482 KB",
        ]
        .map(String::from)
        .into(),
        line: "[backup-clippings] 64%".into(),
        ended: None,
        job: None,
        shown: true,
        kual: false,
        refresh: false,
    });
    app.stack = vec![Page::Output(0)];
    shoot(&mut app, "running")?;
    app.runs[0].ended = Some(Some(0));
    app.runs[0].lines.push("[backup-clippings] Done".into());
    app.runs[0].line.clear();
    app.say("Jobman has finished.");
    shoot(&mut app, "finished")?;
    app.notice = None;
    app.settings.ran(Ran {
        id: jobman,
        name: "Jobman".into(),
        when: kindle::now() - 600,
        code: Some(0),
        tail: vec!["Done".into()],
    });
    let df = id(&app, "Battery report");
    app.settings.ran(Ran {
        id: df,
        name: "Battery report".into(),
        when: kindle::now() - 7200,
        code: Some(1),
        tail: vec![],
    });
    app.stack.clear();
    app.tab = 2;
    shoot(&mut app, "recent")?;
    app.tab = 0;
    app.stack = vec![Page::Search("re".into())];
    shoot(&mut app, "search")?;
    app.stack = vec![Page::Typing(Purpose::Search)];
    app.text = "rena".into();
    shoot(&mut app, "typing")?;
    app.stack = vec![Page::MoveTo(id(&app, "KOReader"))];
    shoot(&mut app, "move-to")?;
    app.stack = vec![Page::Settings];
    shoot(&mut app, "settings")?;
    let fonts = id(&app, "Install fonts");
    app.stack = vec![Page::Item(fonts.clone())];
    shoot(&mut app, "item-doubt")?;
    app.stack = vec![Page::Doubt(fonts, Where::Kelpie)];
    shoot(&mut app, "doubt")?;
    app.stack = vec![Page::Ask(id(&app, "Wi-Fi reset"))];
    shoot(&mut app, "ask")
}

/// The picture in the Kindle's library, shaped like a book's cover: a water horse in the waves.
pub fn icon(file: &Path) -> Result<(), String> {
    let fonts = Fonts::load();
    let (w, h) = (600.0, 860.0);
    let mut c = Canvas::new(w as u32, h as u32, 167.0);
    c.clear(PAPER);
    outline(&mut c, 16.0, 16.0, w - 32.0, h - 32.0, 5.0, INK);
    outline(&mut c, 28.0, 28.0, w - 56.0, h - 56.0, 2.0, INK);
    // As big as fits inside the border, with room to spare: the library crops covers a little.
    let mut size = 88.0;
    while c.width(&fonts, ty(Font::Cinzel, size).bold().track(4.0), "KELPIE") > w - 150.0 {
        size -= 2.0;
    }
    c.text(&fonts, ty(Font::Cinzel, size).bold().track(4.0), w / 2.0, 170.0, Align::Center, INK, "KELPIE");
    // A horse's head and neck, rising out of the water, mane flying.
    let p = c.path(|p| {
        p.move_to(200.0, 640.0);
        p.cubic_to(190.0, 520.0, 230.0, 420.0, 300.0, 360.0);
        p.cubic_to(320.0, 330.0, 345.0, 300.0, 360.0, 285.0);
        p.line_to(372.0, 250.0);
        p.line_to(388.0, 292.0);
        p.cubic_to(430.0, 320.0, 470.0, 380.0, 470.0, 420.0);
        p.cubic_to(470.0, 445.0, 450.0, 455.0, 430.0, 440.0);
        p.cubic_to(410.0, 425.0, 395.0, 415.0, 380.0, 420.0);
        p.cubic_to(350.0, 470.0, 380.0, 560.0, 400.0, 640.0);
        p.close();
    });
    if let Some(p) = p {
        c.fill(&p, INK);
    }
    c.circle(398.0, 340.0, 8.0, PAPER);
    for i in 0..5 {
        let y = 330.0 + i as f32 * 48.0;
        let x = 268.0 - i as f32 * 14.0;
        let p = c.path(|p| {
            p.move_to(x + 20.0, y);
            p.quad_to(x - 40.0, y + 10.0, x - 70.0, y + 50.0);
            p.quad_to(x - 20.0, y + 30.0, x + 10.0, y + 36.0);
            p.close();
        });
        if let Some(p) = p {
            c.fill(&p, INK);
        }
    }
    wave_band(&mut c, 40.0, 600.0, w - 80.0, 110.0);
    c.text(&fonts, ty(Font::Italic, 44.0), w / 2.0, 775.0, Align::Center, SOFT, "everything you run");
    let grey = image::GrayImage::from_raw(w as u32, h as u32, c.grey()).expect("the canvas's own size");
    image::imageops::resize(&grey, 330, 473, image::imageops::FilterType::Triangle)
        .save(file)
        .map_err(|e| e.to_string())
}
