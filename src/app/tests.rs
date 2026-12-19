use super::*;
use std::fs;
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

fn app() -> (App, Receiver<Msg>, tempfile::TempDir) {
    let t = tempfile::tempdir().unwrap();
    let places = Places::under(&t.path().join("usb"), t.path().join("data"));
    mock::kindle(&places).unwrap();
    let (tx, rx) = channel();
    let mut app = App::new(places, (600, 744), tx);
    app.draw();
    (app, rx, t)
}

fn id(app: &App, name: &str) -> String {
    app.all().into_iter().find(|(_, n)| n == name).map(|(id, _)| id).unwrap()
}

/// Deals with what comes back until `until` holds.
fn wait(app: &mut App, rx: &Receiver<Msg>, until: impl Fn(&App) -> bool) {
    while !until(app) {
        let m = rx.recv_timeout(Duration::from_secs(10)).expect("an answer");
        app.handle(m);
    }
    app.draw();
}

#[test]
fn offers_to_tidy_at_first_and_not_again() {
    let (mut app, _rx, _t) = app();
    let Some(Page::Tidy(chosen)) = app.top() else { panic!("no tidy page") };
    // A scriptlet that sets itself up isn't offered.
    assert!(!chosen.iter().any(|i| i.contains("Hotfix")));
    assert!(chosen.is_empty());
    app.draw();
    // Tick every row that can be ticked.
    let rows: Vec<usize> = app
        .targets
        .iter()
        .enumerate()
        .filter(|(_, t)| matches!(t, Target::Toggle(_)))
        .map(|(i, _)| i)
        .collect();
    // Not Hotfix, which sets itself up, nor Jobman, which only works from the library.
    assert_eq!(rows.len(), 5);
    for i in rows {
        app.tap(Tap::Item(i));
    }
    app.tap(Tap::TidyYes);
    assert!(app.stack.is_empty());
    assert_eq!(app.scriptlets.iter().filter(|s| s.place == Where::Kelpie).count(), 6);
    assert!(app.places.hidden.join("KOReader.sh").exists());
    assert!(app.places.documents.join("jobman.sh").exists());
    let again = App::new(app.places.clone(), (600, 744), channel().0);
    assert!(again.stack.is_empty());
}

#[test]
fn shows_output_as_it_comes() {
    let (mut app, rx, _t) = app();
    app.tap(Tap::TidyNo);
    let jobman = id(&app, "Jobman");
    app.start(&jobman, false);
    assert_eq!(app.top(), Some(&Page::Output(0)));
    wait(&mut app, &rx, |a| a.runs[0].ended.is_some());
    assert_eq!(app.runs[0].lines, ["Jobman"]);
    assert_eq!(app.settings.recent[0].code, Some(0));
    assert_eq!(app.settings.recent[0].tail, ["Jobman"]);
}

#[test]
fn a_quiet_kual_item_goes_back_by_itself() {
    let (mut app, rx, _t) = app();
    app.tap(Tap::TidyNo);
    let restart = app.menu.items.iter().find(|e| e.name == "Font size tweak").unwrap().id.clone();
    let tweak = app.places.extensions.join("fontsize/tweak.sh");
    fs::write(&tweak, "#!/bin/sh\nexit 0\n").unwrap();
    fs::set_permissions(&tweak, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    app.start(&restart, false);
    wait(&mut app, &rx, |a| a.runs[0].ended.is_some());
    assert!(app.stack.is_empty());
    assert_eq!(app.notice.as_deref(), Some("Font size tweak: done."));
}

#[test]
fn stopping_and_exit() {
    let (mut app, rx, _t) = app();
    app.tap(Tap::TidyNo);
    let path = app.places.documents.join("tools/wifi.sh");
    fs::write(&path, "# Name: Wi-Fi reset\necho waiting; sleep 30\n").unwrap();
    app.reload();
    app.start(&id(&app, "Wi-Fi reset"), false);
    wait(&mut app, &rx, |a| !a.runs[0].lines.is_empty());
    app.tap(Tap::Exit);
    assert_eq!(app.top(), Some(&Page::Exit));
    app.tap(Tap::Back);
    app.tap(Tap::Stop);
    wait(&mut app, &rx, |a| a.runs[0].ended.is_some());
    assert_eq!(app.runs[0].ended, Some(None));
    app.tap(Tap::Exit);
    assert!(app.quit);
}

#[test]
fn kual_items_that_leave_hand_over() {
    let (mut app, _rx, _t) = app();
    app.tap(Tap::TidyNo);
    let helper = app.menu.items.iter().find(|e| e.name == "Helper").unwrap();
    let restart = helper.children[0].id.clone();
    let helper = helper.id.clone();
    app.start(&helper, false);
    assert_eq!(app.top(), Some(&Page::Menu(helper)));
    app.start(&restart, false);
    assert!(app.quit);
    assert_eq!(app.handover.as_ref().unwrap().command, "./bin/restart.sh");
}

#[test]
fn moves_scriptlets_but_not_ones_that_must_stay() {
    let (mut app, _rx, _t) = app();
    app.tap(Tap::TidyNo);
    let hotfix = id(&app, "Hotfix");
    app.push(Page::Item(hotfix.clone()));
    app.tap(Tap::Place(1));
    assert!(app.places.documents.join("Hotfix.sh").exists());
    assert!(app.notice.is_some());
    let wifi = id(&app, "Wi-Fi reset");
    app.stack = vec![Page::Item(wifi.clone())];
    app.tap(Tap::Place(2));
    assert!(app.places.off.join("tools/wifi.sh").exists());
    assert!(!app.all().iter().any(|(i, _)| *i == wifi));
    app.tap(Tap::Place(0));
    assert!(app.places.documents.join("tools/wifi.sh").exists());
    // Jobman is known not to work anywhere else.
    let jobman = id(&app, "Jobman");
    app.stack = vec![Page::Item(jobman)];
    app.tap(Tap::Place(1));
    assert!(app.places.documents.join("jobman.sh").exists());
    assert!(app.notice.as_deref().unwrap().contains("documents/jobman.sh"));
}

#[test]
fn warns_before_hiding_one_that_may_not_work() {
    let (mut app, _rx, _t) = app();
    app.tap(Tap::TidyNo);
    let fonts = id(&app, "Install fonts");
    app.stack = vec![Page::Item(fonts.clone())];
    app.tap(Tap::Place(1));
    assert_eq!(app.top(), Some(&Page::Doubt(fonts.clone(), Where::Kelpie)));
    app.draw();
    app.tap(Tap::Back);
    assert!(app.places.documents.join("tools/fonts.sh").exists());
    app.tap(Tap::Place(1));
    app.tap(Tap::PlaceAnyway);
    assert_eq!(app.top(), Some(&Page::Item(fonts)));
    assert!(app.places.hidden.join("tools/fonts.sh").exists());
    // Back into the library needs no asking.
    app.tap(Tap::Place(0));
    assert!(app.places.documents.join("tools/fonts.sh").exists());
}

#[test]
fn shelves_pins_and_asking() {
    let (mut app, _rx, _t) = app();
    app.tap(Tap::TidyNo);
    let ko = id(&app, "KOReader");
    app.push(Page::Item(ko.clone()));
    app.tap(Tap::ChooseShelf);
    app.tap(Tap::NewShelf);
    for c in "Reading".chars() {
        app.tap(Tap::Key(c));
    }
    app.tap(Tap::Done);
    assert_eq!(app.top(), Some(&Page::Item(ko.clone())));
    assert_eq!(app.settings.shelf_of(&ko), Some("Reading"));
    app.tap(Tap::PinIt);
    app.tap(Tap::AskFirst);
    assert_eq!(app.pins(), vec![ko.clone()]);
    app.stack.clear();
    app.tap(Tap::Pin(0));
    assert_eq!(app.top(), Some(&Page::Ask(ko.clone())));
    app.stack = vec![Page::Shelf(Shelf::Named("Reading".into()))];
    app.tap(Tap::RenameShelf);
    app.text = "Books".into();
    app.tap(Tap::Done);
    assert_eq!(app.top(), Some(&Page::Shelf(Shelf::Named("Books".into()))));
    app.tap(Tap::RemoveShelf);
    app.tap(Tap::RemoveShelfYes);
    assert!(app.settings.shelves.is_empty() && app.stack.is_empty());
}

#[test]
fn holding_a_row_opens_its_page() {
    let (mut app, _rx, _t) = app();
    app.tap(Tap::TidyNo);
    app.tab = 1;
    app.draw();
    let (r, _) = app.holds[0];
    app.handle(Msg::Hold(r[0] + 10.0, r[1] + 10.0));
    assert!(matches!(app.top(), Some(Page::Item(_))));
}

#[test]
fn every_page_draws() {
    let t = tempfile::tempdir().unwrap();
    mockups(t.path(), (600, 744)).unwrap();
    mockups(t.path(), (1072, 1448 - 100)).unwrap();
}

#[test]
fn tidy_says_why_one_must_stay() {
    let (mut app, _rx, _t) = app();
    app.draw();
    let i = app
        .targets
        .iter()
        .position(|t| matches!(t, Target::Explain(id, _) if id.contains("jobman")))
        .unwrap();
    app.tap(Tap::Item(i));
    assert!(app.notice.as_deref().unwrap().contains("documents/jobman.sh"));
    assert!(matches!(app.top(), Some(Page::Tidy(c)) if c.is_empty()));
    app.tap(Tap::Details(i));
    assert!(matches!(app.top(), Some(Page::Item(id)) if id.contains("jobman")));
}

#[test]
fn coming_back_skips_a_page_of_nothing() {
    let (mut app, rx, _t) = app();
    app.tap(Tap::TidyNo);
    let jobman = id(&app, "Jobman");
    let path = app.places.documents.join("jobman.sh");
    fs::write(&path, "# Name: Jobman\nexit 0\n").unwrap();
    app.start(&jobman, false);
    wait(&mut app, &rx, |a| a.runs[0].ended.is_some());
    assert_eq!(app.watch.live.load(Ordering::SeqCst), 0);
    app.came_back();
    assert!(app.stack.is_empty());
    // One that printed something stays to be read.
    app.start(&jobman, false);
    app.runs[1].lines.push("Done".into());
    wait(&mut app, &rx, |a| a.runs[1].ended.is_some());
    app.came_back();
    assert_eq!(app.top(), Some(&Page::Output(1)));
}
