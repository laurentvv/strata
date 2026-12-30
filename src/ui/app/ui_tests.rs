//! Windowless UI tests. The real `App::draw` runs inside an `egui_kittest` harness and is driven with
//! pointer and keyboard events at the screen position of real widgets, so they cover what only manual
//! clicks used to catch: row selection from every column, right-click, Enter in the name dialogs,
//! keyboard navigation and the clickable lists.
//!
//! Nothing is written to the user's data: persistence is switched off and every scan targets a
//! temporary folder.

use super::*;
use egui::{Event, Key, PointerButton, Pos2};
use egui_kittest::{kittest::Queryable, Harness};
use std::path::Path;

/// The UI language, units and decimals are process-wide: UI tests run one at a time.
fn lock() -> std::sync::MutexGuard<'static, ()> {
    crate::i18n::LANG_LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

struct Fixture {
    _dir: tempfile::TempDir,
    root: PathBuf,
}

/// root/d1 .. d8, each holding one file `f.bin` of a distinct size.
fn fixture() -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_path_buf();
    for i in 1..=8u32 {
        let d = root.join(format!("d{i}"));
        std::fs::create_dir(&d).unwrap();
        std::fs::write(d.join("f.bin"), vec![1u8; (i * 3000) as usize]).unwrap();
    }
    Fixture { _dir: dir, root }
}

fn harness(root: &Path) -> Harness<'static, App> {
    let ctx = egui::Context::default();
    let st = Settings { language: "en".into(), ..Settings::default() };
    let mut app = App::new(&ctx, st, &RunOptions::default());
    app.persist_enabled = false;
    app.settings_path = None;
    app.path_text = root.to_string_lossy().into_owned();
    app.start_scan();
    let mut h = Harness::builder().with_size(egui::vec2(1200.0, 800.0)).with_step_dt(0.05).build_ui_state(|ui, app: &mut App| app.draw(ui), app);
    for _ in 0..600 {
        h.step();
        if h.state().handle.is_none() {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(h.state().handle.is_none(), "the scan did not finish");
    h.run_steps(4);
    h
}

fn click_at(h: &mut Harness<'_, App>, pos: Pos2, button: PointerButton) {
    h.event(Event::PointerMoved(pos));
    h.run_steps(2);
    for pressed in [true, false] {
        h.event(Event::PointerButton { pos, button, pressed, modifiers: egui::Modifiers::NONE });
    }
    h.run_steps(3);
}

fn center_of(h: &Harness<'_, App>, label: &str) -> Pos2 {
    h.get_by_label(label).rect().center()
}

/// x of the column header `caption` that sits above `below_y` (the ribbon has buttons with the
/// same texts higher up, so the nearest match above the row wins).
fn header_x(h: &Harness<'_, App>, caption: &str, below_y: f32) -> f32 {
    h.get_all_by_label(caption)
        .filter(|n| n.rect().center().y < below_y)
        .max_by(|a, b| a.rect().center().y.total_cmp(&b.rect().center().y))
        .unwrap_or_else(|| panic!("no header '{caption}'"))
        .rect()
        .center()
        .x
}

/// A context-menu entry: the lowest match on screen (the ribbon repeats some captions at the top).
fn menu_item_pos(h: &Harness<'_, App>, label: &str) -> Pos2 {
    h.get_all_by_label(label)
        .max_by(|a, b| a.rect().center().y.total_cmp(&b.rect().center().y))
        .unwrap_or_else(|| panic!("no menu entry '{label}'"))
        .rect()
        .center()
}

fn node_named(h: &Harness<'_, App>, name: &str) -> NodeId {
    h.state().loaded.as_ref().unwrap().tree.find_child(Tree::ROOT, name).unwrap()
}

/// Right-click the row of folder `name` and choose `entry` in the menu.
fn row_menu(h: &mut Harness<'_, App>, name: &str, entry: &str) {
    let p = center_of(h, name);
    click_at(h, p, PointerButton::Secondary);
    let item = menu_item_pos(h, entry);
    click_at(h, item, PointerButton::Primary);
}

#[test]
fn a_click_in_any_column_selects_the_row() {
    let _g = lock();
    let fx = fixture();
    let mut h = harness(&fx.root);
    let cols = h.state().tree_columns();
    assert!(cols.len() >= 6, "{cols:?}");
    for (i, &col) in cols.iter().enumerate() {
        let name = format!("d{}", i % 8 + 1);
        let id = node_named(&h, &name);
        h.state_mut().selected = None;
        h.run_steps(2);
        let name_pos = center_of(&h, &name);
        let x = if col == SortCol::Name { name_pos.x } else { header_x(&h, &h.state().column_caption(col), name_pos.y) };
        click_at(&mut h, Pos2::new(x, name_pos.y), PointerButton::Primary);
        assert_eq!(h.state().selected, Some(id), "left click in column {col:?}");
    }
}

#[test]
fn a_right_click_in_any_column_selects_the_row_and_opens_the_menu() {
    let _g = lock();
    let fx = fixture();
    let mut h = harness(&fx.root);
    let cols = h.state().tree_columns();
    for (i, &col) in cols.iter().enumerate() {
        let name = format!("d{}", i % 8 + 1);
        let id = node_named(&h, &name);
        h.state_mut().selected = None;
        h.run_steps(2);
        let name_pos = center_of(&h, &name);
        let x = if col == SortCol::Name { name_pos.x } else { header_x(&h, &h.state().column_caption(col), name_pos.y) };
        click_at(&mut h, Pos2::new(x, name_pos.y), PointerButton::Secondary);
        assert_eq!(h.state().selected, Some(id), "right click in column {col:?}");
        assert!(h.query_by_label("Copy path").is_some(), "context menu in column {col:?}");
        h.key_press(Key::Escape);
        h.run_steps(3);
        assert!(h.query_by_label("Copy path").is_none(), "Escape closes the menu (column {col:?})");
    }
}

#[test]
fn enter_confirms_rename_and_escape_cancels() {
    let _g = lock();
    let fx = fixture();
    let mut h = harness(&fx.root);
    let id = node_named(&h, "d2");

    row_menu(&mut h, "d2", "Rename");
    assert!(h.state().name_dialog.is_some(), "Rename opens the dialog");
    h.key_press(Key::Escape);
    h.run_steps(3);
    assert!(h.state().name_dialog.is_none(), "Escape cancels");
    assert!(fx.root.join("d2").is_dir());

    row_menu(&mut h, "d2", "Rename");
    h.event(Event::Text("Z".into()));
    h.run_steps(2);
    assert!(h.state().name_dialog.as_ref().unwrap().text.contains('Z'), "typing reaches the field");
    h.state_mut().name_dialog.as_mut().unwrap().text = "renamed".into();
    h.run_steps(2);
    h.key_press(Key::Enter);
    h.run_steps(4);
    assert!(h.state().name_dialog.is_none(), "Enter closes the dialog");
    assert!(fx.root.join("renamed").is_dir() && !fx.root.join("d2").exists(), "folder renamed on disk");
    assert_eq!(h.state().loaded.as_ref().unwrap().tree.name(id), "renamed");
}

#[test]
fn enter_creates_a_new_folder_and_rejects_bad_names() {
    let _g = lock();
    let fx = fixture();
    let mut h = harness(&fx.root);

    row_menu(&mut h, "d3", "New folder");
    assert!(h.state().name_dialog.as_ref().is_some_and(|d| d.new_folder));
    h.state_mut().name_dialog.as_mut().unwrap().text = "bad/name".into();
    h.run_steps(2);
    h.key_press(Key::Enter);
    h.run_steps(3);
    let d = h.state().name_dialog.as_ref().expect("the dialog stays open on a bad name");
    assert!(!d.err.is_empty(), "an error is shown");
    assert!(!fx.root.join("d3").join("bad").exists());

    h.state_mut().name_dialog.as_mut().unwrap().text = "made".into();
    h.run_steps(2);
    h.key_press(Key::Enter);
    h.run_steps(4);
    assert!(h.state().name_dialog.is_none());
    assert!(fx.root.join("d3").join("made").is_dir(), "folder created on disk");
}

#[test]
fn arrow_keys_move_the_selection_through_the_rows() {
    let _g = lock();
    let fx = fixture();
    let mut h = harness(&fx.root);
    let p = center_of(&h, "d4");
    click_at(&mut h, p, PointerButton::Primary);
    let ids = |h: &Harness<'_, App>| -> Vec<Option<NodeId>> { h.state().rows.iter().map(|r| if let RowKind::Node(i) = r.kind { Some(i) } else { None }).collect() };
    let start = ids(&h).iter().position(|&i| i == h.state().selected).expect("the clicked row is selected");
    h.key_press(Key::ArrowDown);
    h.run_steps(3);
    assert_eq!(h.state().selected, ids(&h)[start + 1], "Down selects the next row");
    h.key_press(Key::ArrowUp);
    h.run_steps(3);
    assert_eq!(h.state().selected, ids(&h)[start], "Up goes back");
    h.key_press(Key::End);
    h.run_steps(3);
    assert_eq!(h.state().selected, *ids(&h).last().unwrap(), "End selects the last row");
    h.key_press(Key::Home);
    h.run_steps(3);
    assert_eq!(h.state().selected, ids(&h)[0], "Home selects the first row");
}

#[test]
fn a_click_in_any_column_of_the_largest_list_selects_the_file() {
    let _g = lock();
    let fx = fixture();
    let mut h = harness(&fx.root);
    h.state_mut().view = ViewKind::Largest;
    h.run_steps(4);
    let file = h.state().loaded.as_ref().unwrap().tree.resolve_path(&["d8", "f.bin"]).unwrap();
    let path = h.state().loaded.as_ref().unwrap().tree.path_of(file).to_string_lossy().into_owned();
    for (i, caption) in ["#", "Path", "Size", "Last Modified"].into_iter().enumerate() {
        h.state_mut().selected = None;
        h.run_steps(2);
        let row = center_of(&h, &path);
        let x = if i == 1 { row.x } else { header_x(&h, caption, row.y) };
        click_at(&mut h, Pos2::new(x, row.y), PointerButton::Primary);
        assert_eq!(h.state().selected, Some(file), "click in list column '{caption}'");
    }
}

#[test]
fn a_double_click_on_a_file_type_shows_only_those_files_in_the_tree() {
    let _g = lock();
    let fx = fixture();
    let mut h = harness(&fx.root);
    h.state_mut().view = ViewKind::Types;
    h.run_steps(4);
    let row = center_of(&h, ".bin");
    h.event(Event::PointerMoved(row));
    h.run_steps(2);
    // Two clicks one frame apart (well inside the double-click delay).
    for _ in 0..2 {
        for pressed in [true, false] {
            h.event(Event::PointerButton { pos: row, button: PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE });
        }
        h.run_steps(1);
    }
    h.run_steps(4);
    assert_eq!(h.state().view, ViewKind::Tree, "back to the tree");
    assert_eq!(h.state().filter.exts, vec!["bin".to_string()]);
    assert!(h.state().show_filters, "the filter bar is shown");
    assert!(h.state().filter_set.is_some(), "the tree is filtered");
}

/// Texts that were drawn partly outside the rectangle they are clipped to (cut off on screen).
fn clipped_texts(output: &egui::FullOutput) -> Vec<String> {
    fn walk(shape: &egui::epaint::Shape, clip: egui::Rect, out: &mut Vec<String>) {
        match shape {
            egui::epaint::Shape::Vec(v) => v.iter().for_each(|s| walk(s, clip, out)),
            egui::epaint::Shape::Text(t) => {
                let bounds = t.galley.rect.translate(t.pos.to_vec2());
                let tolerance = 1.0;
                if !t.galley.text().trim().is_empty() && !clip.expand(tolerance).contains_rect(bounds) {
                    out.push(format!("{:?} (text {:?}, clip {:?})", t.galley.text(), bounds, clip));
                }
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    for clipped in &output.shapes {
        walk(&clipped.shape, clipped.clip_rect, &mut out);
    }
    out
}

/// Every text drawn in the frame, each as it was laid out (a wrapped sentence keeps its line breaks).
fn drawn_texts(output: &egui::FullOutput) -> Vec<String> {
    fn walk(shape: &egui::epaint::Shape, out: &mut Vec<String>) {
        match shape {
            egui::epaint::Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
            egui::epaint::Shape::Text(t) => out.push(t.galley.text().to_string()),
            _ => {}
        }
    }
    let mut out = Vec::new();
    for clipped in &output.shapes {
        walk(&clipped.shape, &mut out);
    }
    out
}

/// Run a few frames of a fresh app in `language` at `size` and return the last frame's output.
fn frames(language: &str, size: egui::Vec2, setup: impl FnOnce(&mut App)) -> egui::FullOutput {
    let ctx = egui::Context::default();
    let st = Settings { language: language.into(), show_map: false, ..Settings::default() };
    let mut app = App::new(&ctx, st, &RunOptions::default());
    app.persist_enabled = false;
    app.settings_path = None;
    setup(&mut app);
    let mut last = None;
    for i in 0..4 {
        let raw = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, size)), time: Some(i as f64 * 0.1), ..Default::default() };
        let mut out = ctx.run_ui(raw, |ui| app.draw(ui));
        out.textures_delta.clear(); // nothing renders these frames: drop the texture uploads on purpose
        last = Some(out);
    }
    last.unwrap()
}

/// Like `frames`, but for an app that has scanned `root` first; `after` runs once the scan is done.
fn frames_after_scan(root: &Path, language: &str, size: egui::Vec2, after: impl FnOnce(&mut App)) -> egui::FullOutput {
    let ctx = egui::Context::default();
    let st = Settings { language: language.into(), show_map: false, ..Settings::default() };
    let mut app = App::new(&ctx, st, &RunOptions::default());
    app.persist_enabled = false;
    app.settings_path = None;
    app.path_text = root.to_string_lossy().into_owned();
    app.start_scan();
    let run = |app: &mut App, i: usize| {
        let raw = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, size)), time: Some(i as f64 * 0.1), ..Default::default() };
        let mut out = ctx.run_ui(raw, |ui| app.draw(ui));
        out.textures_delta.clear();
        out
    };
    let mut i = 0;
    while (app.handle.is_some() || app.loaded.is_none()) && i < 600 {
        run(&mut app, i);
        i += 1;
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(app.handle.is_none() && app.loaded.is_some(), "the scan did not finish");
    after(&mut app);
    let mut last = None;
    for k in 0..4 {
        last = Some(run(&mut app, i + k));
    }
    last.unwrap()
}

/// Every item of the System space view, as if a whole drive had been scanned by a normal user.
fn all_system_items() -> Vec<crate::analysis::system_space::Found> {
    use crate::analysis::system_space::{Found, Item, Presence};
    Item::ALL.iter().map(|&item| Found { item, size: 12 << 30, presence: if item == Item::RestorePoints { Presence::Unreadable } else { Presence::Found } }).collect()
}

/// A result of the "Deleted files" view, as a drive with three deleted files gives it.
fn deleted_result() -> Box<crate::scan::deleted::DeletedScan> {
    use crate::scan::deleted::{DataState, DeletedData, DeletedFile, DeletedScan};
    let file = |record: u64, folder: &str, name: &str, size: u64, state| DeletedFile {
        record,
        sequence: 2,
        parent: 5,
        parent_sequence: 5,
        name: name.to_string(),
        folder: folder.to_string(),
        size,
        modified: 1_700_000_000,
        data: DeletedData::Resident(Vec::new()),
        state,
    };
    Box::new(DeletedScan {
        files: vec![file(1, "lost\\docs", "notes.txt", 300, DataState::Free), file(2, "", "big.bin", 5_000_000, DataState::PartlyReused), file(3, "…", "photo.jpg", 40_000, DataState::Reused)],
        bitmap: true,
        records: 256,
        ..Default::default()
    })
}

/// The end of a recovery: two files copied (one as zeros), one that could not be written.
fn recover_outcome() -> deleted::RecoverOutcome {
    use crate::scan::deleted::{RecoverError, RecoverSummary};
    deleted::RecoverOutcome {
        dest: PathBuf::from("E:\\rec"),
        summary: Some(RecoverSummary { recovered: 2, zero_filled: 1, reused: 0, failed: 1, bytes: 1_234_567, cancelled: false }),
        refused: None,
        report: vec![
            (PathBuf::from("lost/a.bin"), Ok(crate::scan::deleted::Recovered { record: 1, size: 1, zero_filled: true })),
            (PathBuf::from("lost/b.bin"), Err(RecoverError::Write("the destination is full".into()))),
        ],
    }
}

#[test]
fn the_deleted_files_view_ticks_rows_and_never_writes_on_the_drive_being_read() {
    let _g = lock();
    let fx = fixture();
    let mut h = harness(&fx.root);
    {
        let a = h.state_mut();
        a.deleted.show(deleted_result());
        a.deleted.drive = Some("C:\\".into());
        a.view = ViewKind::Deleted;
    }
    h.run_steps(3);
    assert!(h.query_by_label("Listing deleted files needs administrator rights.").is_none(), "a result replaced the refusals");
    let rows: Vec<f32> = ["big.bin", "…\\photo.jpg", "lost\\docs\\notes.txt"].iter().map(|n| center_of(&h, n).y).collect();
    assert!(rows[0] < rows[1] && rows[1] < rows[2], "biggest first, with the path of each file: {rows:?}");
    // (the state of the data is checked below, label by label)

    let notes = center_of(&h, "lost\\docs\\notes.txt");
    click_at(&mut h, notes, PointerButton::Primary);
    h.run_steps(2);
    assert!(h.query_by_label_contains("1 file ticked").is_some(), "a click on a row ticks it");
    let big = center_of(&h, "big.bin");
    click_at(&mut h, big, PointerButton::Primary);
    h.run_steps(8);
    assert!(h.query_by_label_contains("2 files ticked").is_some());
    click_at(&mut h, notes, PointerButton::Primary);
    h.run_steps(2);
    assert!(h.query_by_label_contains("1 file ticked").is_some(), "a second click on a row unticks it");

    let tick_all = center_of(&h, "Tick all");
    click_at(&mut h, tick_all, PointerButton::Primary);
    h.run_steps(2);
    assert!(h.query_by_label_contains("2 files ticked").is_some(), "a file whose data is gone is not ticked with the others");
    assert_eq!(h.state().deleted.ticked.len(), 2);

    // The folder chosen lies on the drive being read (Windows volumes): nothing is started, and the
    // view says why.
    if cfg!(windows) {
        let temp = std::env::temp_dir();
        h.state_mut().deleted.drive = Some(format!("{}:\\", temp.to_string_lossy().chars().next().unwrap()));
        h.state_mut().recover_ticked_to(temp.clone());
        h.run_steps(2);
        assert!(h.query_by_label_contains("Choose a folder on another drive").is_some());
        assert!(h.state().deleted.recover.is_none() && !temp.join("lost").exists(), "nothing was written");
    }

    let untick_all = center_of(&h, "Untick all");
    click_at(&mut h, untick_all, PointerButton::Primary);
    h.run_steps(2);
    assert!(h.query_by_label_contains("file ticked").is_none() && h.query_by_label_contains("files ticked").is_none(), "no file is ticked any more");
    assert!(h.state().deleted.ticked.is_empty());
    for state in ["still there", "partly reused", "reused"] {
        h.get_by_label(state);
    }
}

#[test]
fn the_deleted_files_view_offers_the_drives_and_searches_the_one_chosen() {
    let _g = lock();
    let fx = fixture();
    let mut h = harness(&fx.root);
    {
        let a = h.state_mut();
        a.deleted.show(deleted_result());
        a.deleted.drive = Some("C:\\".into());
        a.view = ViewKind::Deleted;
    }
    h.run_steps(3);
    // The view may be the first one shown: it asks for the drives itself.
    assert!(h.state().drive_rx.is_some() || !h.state().drives.is_empty(), "the drives are queried while the view is shown");
    for _ in 0..40 {
        if h.state().drive_rx.is_none() {
            break;
        }
        h.step();
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(!h.state().drives.is_empty(), "the answer of the query fills the list");

    h.state_mut().drives = vec!["C:\\".to_string(), "Z:\\".to_string()];
    // The combo shows its selected text as its value, not as a label; the list items are labels.
    let combo = h.get_by_value("C:\\");
    let combo_at = combo.rect().center();
    click_at(&mut h, combo_at, PointerButton::Primary);
    h.run_steps(2);
    let other = center_of(&h, "Z:\\");
    click_at(&mut h, other, PointerButton::Primary);
    h.run_steps(3);
    assert_eq!(h.state().deleted.drive.as_deref(), Some("Z:\\"), "choosing a drive searches it");
    assert!(h.state().deleted.result.is_none() && h.state().deleted.ticked.is_empty(), "the files of the other drive are not shown any more");
}

#[test]
fn no_ribbon_or_dialog_text_is_cut_off_in_english_or_french() {
    let _g = lock();
    ribbon::MISSING_HINTS.with(|m| m.borrow_mut().clear());
    let mut problems = Vec::new();
    for lang in ["en", "fr"] {
        // The default window width (1200): every ribbon tab must fit without scrolling.
        for tab in 0..=4usize {
            let out = frames(lang, egui::vec2(1200.0, 900.0), |a| a.ribbon_tab = tab);
            problems.extend(clipped_texts(&out).into_iter().map(|t| format!("[{lang}] ribbon tab {tab}: {t}")));
        }
        let out = frames(lang, egui::vec2(1200.0, 900.0), |a| a.not_admin = true);
        problems.extend(clipped_texts(&out).into_iter().map(|t| format!("[{lang}] start page admin notice: {t}")));
        let out = frames(lang, egui::vec2(1200.0, 900.0), |a| {
            a.bin.info = Some((5 << 30, 120));
            a.bin.queried = true;
            a.bin.banner = Some((3, 1 << 30));
            a.bin.confirm = true;
        });
        problems.extend(clipped_texts(&out).into_iter().map(|t| format!("[{lang}] Recycle Bin banner and confirmation: {t}")));
        let fx = fixture();
        let out = frames_after_scan(&fx.root, lang, egui::vec2(1200.0, 2800.0), |a| {
            a.view = ViewKind::System;
            a.system_cache = Some(all_system_items());
            a.bin.info = Some((3 << 30, 10));
            a.bin.queried = true;
        });
        problems.extend(clipped_texts(&out).into_iter().map(|t| format!("[{lang}] System space view: {t}")));
        let out = frames_after_scan(&fx.root, lang, egui::vec2(1200.0, 900.0), |a| {
            a.deleted.show(deleted_result());
            a.view = ViewKind::Deleted;
        });
        problems.extend(clipped_texts(&out).into_iter().map(|t| format!("[{lang}] Deleted files view: {t}")));
        let out = frames(lang, egui::vec2(1200.0, 900.0), |a| {
            a.view = ViewKind::Deleted;
            a.deleted.refusal = Some(FastScanError::NeedsAdmin);
            a.not_admin = true;
        });
        problems.extend(clipped_texts(&out).into_iter().map(|t| format!("[{lang}] Deleted files view, not administrator: {t}")));
        let out = frames_after_scan(&fx.root, lang, egui::vec2(1200.0, 900.0), |a| {
            a.deleted.show(deleted_result());
            a.deleted.outcome = Some(recover_outcome());
            a.view = ViewKind::Deleted;
        });
        problems.extend(clipped_texts(&out).into_iter().map(|t| format!("[{lang}] Deleted files view, after a recovery: {t}")));
        let out = frames(lang, egui::vec2(1200.0, 900.0), |a| a.updates.offer = Some(crate::update::Release { version: "12.34.56".into(), url: "https://github.com/laurentvv/strata/releases/tag/v12.34.56".into() }));
        problems.extend(clipped_texts(&out).into_iter().map(|t| format!("[{lang}] update banner: {t}")));
        let out = frames(lang, egui::vec2(1200.0, 900.0), |a| a.show_options = true);
        problems.extend(clipped_texts(&out).into_iter().map(|t| format!("[{lang}] options window: {t}")));
        let out = frames(lang, egui::vec2(1200.0, 900.0), |a| a.show_about = true);
        problems.extend(clipped_texts(&out).into_iter().map(|t| format!("[{lang}] about window: {t}")));
        for permanently in [false, true] {
            let out = frames(lang, egui::vec2(1200.0, 900.0), |a| {
                a.ask_delete_files(vec![(PathBuf::from("C:/some/folder"), 1234)]);
                a.delete_permanently = permanently;
            });
            problems.extend(clipped_texts(&out).into_iter().map(|t| format!("[{lang}] delete confirmation (permanent {permanently}): {t}")));
        }
    }
    assert!(problems.is_empty(), "cut-off texts:
{}", problems.join("
"));
    let missing = ribbon::MISSING_HINTS.with(|m| m.borrow().clone());
    assert!(missing.is_empty(), "ribbon buttons without an explanation: {missing:?}");
}

#[test]
fn an_excluded_folder_can_be_seen_and_brought_back() {
    let _g = lock();
    let fx = fixture();
    let mut h = harness(&fx.root);
    let p = center_of(&h, "d2");
    click_at(&mut h, p, PointerButton::Primary);
    h.key_press_modifiers(egui::Modifiers { ctrl: true, shift: true, command: true, ..Default::default() }, Key::X);
    h.run_steps(4);
    assert_eq!(h.state().excludes, vec![fx.root.join("d2")], "the folder is excluded");
    assert!(h.query_by_label("d2").is_none(), "and gone from the tree");
    assert!(h.state().notice.contains("d2"), "the status says what happened: {:?}", h.state().notice);

    // The status bar keeps a visible entry that opens the list...
    let link = center_of(&h, "1 Excluded");
    click_at(&mut h, link, PointerButton::Primary);
    assert!(h.state().show_options, "the excluded counter opens the options");
    // ...where the folder can be restored, with a way to scan again.
    let restore = center_of(&h, "Restore");
    click_at(&mut h, restore, PointerButton::Primary);
    assert!(h.state().excludes.is_empty());
    assert!(h.query_by_label("Rescan now").is_some(), "a rescan is offered");
}

#[test]
fn parent_folder_selects_the_parent_in_the_tree() {
    let _g = lock();
    let fx = fixture();
    let mut h = harness(&fx.root);
    let p = center_of(&h, "d3");
    click_at(&mut h, p, PointerButton::Primary);
    let d3 = node_named(&h, "d3");
    assert_eq!(h.state().selected, Some(d3));
    assert!(h.state().can_go_up());
    let ctx = h.ctx.clone();
    h.state_mut().run_cmd(&ctx, Cmd::ParentFolder);
    h.run_steps(2);
    assert_eq!(h.state().selected, Some(Tree::ROOT), "the parent of d3 is the scanned folder");
    assert!(h.state().handle.is_none(), "no new scan was started");
}

#[test]
fn labels_are_not_selectable_so_the_cursor_stays_an_arrow() {
    let _g = lock();
    let ctx = egui::Context::default();
    let _app = App::new(&ctx, Settings { language: "en".into(), ..Settings::default() }, &RunOptions::default());
    assert!(!ctx.style_of(egui::Theme::Dark).interaction.selectable_labels, "selectable labels show the text-selection cursor");
}

#[test]
fn ribbon_captions_are_only_ever_broken_between_words() {
    let _g = lock();
    let ctx = egui::Context::default();
    for lang in ["en", "fr"] {
        let _app = App::new(&ctx, Settings { language: lang.into(), ..Settings::default() }, &RunOptions::default());
        let font = egui::FontId::proportional(11.0);
        let mut bad = Vec::new();
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            for (caption, _) in ribbon::HINTS {
                let label = tr(caption);
                let lines = ribbon::split_caption(ui, &label, &font, 60.0);
                if lines.len() > 2 || lines.join(" ") != label {
                    bad.push(format!("{label:?} -> {lines:?}"));
                }
            }
        });
        out.textures_delta.clear();
        assert!(bad.is_empty(), "[{lang}] captions broken inside a word or in too many lines: {bad:#?}");
    }
}

/// Click the labelled button and let a few frames pass.
fn click_label(h: &mut Harness<'_, App>, label: &str) {
    let p = center_of(h, label);
    click_at(h, p, PointerButton::Primary);
}

fn wait_for_delete(h: &mut Harness<'_, App>) {
    for _ in 0..300 {
        h.step();
        if h.state().delete_job.is_none() {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(h.state().delete_job.is_none(), "the deletion did not finish");
    h.run_steps(3);
}

#[test]
fn the_cleanup_list_ticks_the_safe_rows_and_deletes_them_permanently() {
    let _g = lock();
    let dir = tempfile::tempdir().unwrap();
    let r = dir.path();
    let put = |p: &str, n: usize| {
        let f = r.join(p);
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(f, vec![1u8; n]).unwrap();
    };
    put("web/package.json", 10);
    put("web/package-lock.json", 10);
    put("web/node_modules/dep/index.js", 9000); // safe: lock file next to it
    put("crate/Cargo.toml", 10);
    put("crate/target/debug/a.bin", 8000); // safe
    put("loose/package.json", 10);
    put("loose/node_modules/x/i.js", 7000); // check first: no lock file
    let mut h = harness(r);
    h.state_mut().view = ViewKind::Cleanup;
    h.run_steps(4);
    assert_eq!((h.get_all_by_label("Safe").count(), h.get_all_by_label("Check first").count()), (2, 1), "both safety levels are listed");

    click_label(&mut h, "Tick the safe ones");
    assert_eq!(h.state().cleanup_checked.len(), 2, "only the two safe folders are ticked");
    let safe_paths: Vec<_> = ["web/node_modules", "crate/target"].iter().map(|p| r.join(p)).collect();

    let button = h.get_by_label_contains("Delete ticked").rect().center();
    click_at(&mut h, button, PointerButton::Primary);
    assert!(h.state().confirm.is_some(), "a confirmation is asked first");
    assert!(safe_paths.iter().all(|p| p.exists()), "nothing is deleted before the confirmation");

    click_label(&mut h, "Delete permanently (skip the Recycle Bin)");
    assert!(h.state().delete_permanently);
    click_label(&mut h, "Delete");
    wait_for_delete(&mut h);

    assert!(safe_paths.iter().all(|p| !p.exists()), "the safe folders are gone from the disk");
    assert!(r.join("loose/node_modules/x/i.js").exists(), "the check-first folder is untouched");
    assert!(r.join("web/package.json").exists() && r.join("crate/Cargo.toml").exists(), "project files stay");
    assert!(h.state().cleanup_checked.is_empty());
    assert!(h.state().notice.starts_with("Deleted: 2 - 16.6"), "two folders, 17,000 bytes: {:?}", h.state().notice);
    assert!(h.state().delete_error.is_none());
}

#[test]
fn permanent_deletion_refuses_the_profile_folder_and_leaves_it_alone() {
    let _g = lock();
    let fx = fixture();
    let mut h = harness(&fx.root);
    let home = std::path::PathBuf::from(std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).expect("a home folder"));
    h.state_mut().ask_delete_files(vec![(home.clone(), 0)]);
    h.run_steps(3);
    assert!(h.state().confirm.is_some());
    click_label(&mut h, "Delete permanently (skip the Recycle Bin)");
    click_label(&mut h, "Delete");
    wait_for_delete(&mut h);
    assert!(home.exists(), "the folder is still there");
    assert!(h.state().delete_error.as_ref().is_some_and(|e| e.contains("protected")), "{:?}", h.state().delete_error);
}

/// A start page (no scan) of an app that believes it runs without administrator rights.
fn start_harness(not_admin: bool) -> Harness<'static, App> {
    start_harness_with(|a| a.not_admin = not_admin)
}

fn start_harness_with(setup: impl FnOnce(&mut App)) -> Harness<'static, App> {
    let ctx = egui::Context::default();
    let st = Settings { language: "en".into(), ..Settings::default() };
    let mut app = App::new(&ctx, st, &RunOptions::default());
    app.persist_enabled = false;
    app.settings_path = None;
    setup(&mut app);
    let mut h = Harness::builder().with_size(egui::vec2(1200.0, 800.0)).with_step_dt(0.05).build_ui_state(|ui, app: &mut App| app.draw(ui), app);
    h.run_steps(4);
    h
}

#[test]
fn the_start_page_warns_once_when_not_running_as_administrator() {
    let _g = lock();
    let h = start_harness(false);
    assert!(h.query_by_label_contains("without administrator rights").is_none(), "an administrator run has nothing to warn about");
    let mut h = start_harness(true);
    assert!(h.query_by_label_contains("without administrator rights").is_some());
    assert!(h.query_by_label_contains("fast NTFS scan").is_some(), "says what administrator mode brings");
    let p = center_of(&h, "Don't show again");
    click_at(&mut h, p, PointerButton::Primary);
    assert!(!h.state().settings.warn_not_admin, "the choice is kept in the settings");
    assert!(h.query_by_label_contains("without administrator rights").is_none(), "and the notice goes away");
}

#[test]
fn the_after_scan_banner_says_what_is_missing_and_can_open_the_list() {
    let _g = lock();
    let fx = fixture();
    let mut h = harness(&fx.root);
    h.state_mut().admin_hint = Some(AdminHint { denied: 1234, missing: Some((800 << 30, 700 << 30)) });
    h.run_steps(3);
    assert!(h.query_by_label_contains("may be incomplete").is_some());
    assert!(h.query_by_label_contains("1,234").is_some(), "the number of unreadable folders");
    assert!(h.query_by_label_contains("The drive reports").is_some(), "the gap between the drive and the scan");
    assert!(h.query_by_label_contains("800").is_some() && h.query_by_label_contains("700").is_some(), "both figures are shown");
    let right = h.get_by_label_contains("may be incomplete").rect().right();
    assert!(right <= 1200.0, "the banner fits the window ({right})");
    let p = center_of(&h, "Show the folders");
    click_at(&mut h, p, PointerButton::Primary);
    assert!(h.state().show_errors, "the list of folders opens");
    let p = center_of(&h, "What is this?");
    click_at(&mut h, p, PointerButton::Primary);
    assert_eq!(h.state().view, ViewKind::System, "the gap is explained in the System space view");
    let p = center_of(&h, "Dismiss");
    click_at(&mut h, p, PointerButton::Primary);
    assert!(h.state().admin_hint.is_none());
    assert!(h.query_by_label_contains("may be incomplete").is_none());
}

#[test]
fn the_administrator_notice_texts_are_translated() {
    for t in [
        "This result may be incomplete: Strata is not running as administrator.",
        "The drive reports {used} in use, but only {found} was found.",
        "Show the folders",
        "Strata is running without administrator rights.",
        "Some folders (other users' profiles, System Volume Information, parts of Windows) cannot be read, so sizes can be lower than what the drive really holds. Administrator mode also allows the fast NTFS scan.",
        "Don't show again",
        "You can turn this reminder back on in Options.",
        "Warn when not running as administrator",
    ] {
        assert!(crate::i18n::is_translated("fr", t), "no French for: {t}");
    }
}

#[test]
fn the_about_window_copies_the_diagnostics_and_says_so() {
    let _g = lock();
    let mut h = start_harness(false);
    h.state_mut().show_about = true;
    h.run_steps(4);
    assert!(h.query_by_label("Copied").is_none());
    let p = center_of(&h, "Copy diagnostics");
    click_at(&mut h, p, PointerButton::Primary);
    assert!(h.state().about_copied);
    assert!(h.query_by_label("Copied").is_some(), "the click is acknowledged");
    h.state_mut().show_about = false;
    h.run_steps(3);
    assert!(!h.state().about_copied, "closing the window forgets it");
}

#[test]
fn the_recycle_bin_can_be_emptied_only_after_a_confirmation_that_can_be_cancelled() {
    let _g = lock();
    let fx = fixture();
    let mut h = harness(&fx.root);
    h.state_mut().bin.info = Some((5 << 30, 120));
    h.state_mut().bin.queried = true;
    h.state_mut().view = ViewKind::Cleanup;
    h.run_steps(4);
    let p = center_of(&h, "Empty the Recycle Bin (5.0 GB)");
    click_at(&mut h, p, PointerButton::Primary);
    assert!(h.state().bin.confirm, "the click asks first");
    assert!(h.query_by_label_contains("cannot be undone").is_some(), "the window says it is irreversible and total");
    assert!(h.query_by_label_contains("120 items").is_some());
    let p = center_of(&h, "Cancel");
    click_at(&mut h, p, PointerButton::Primary);
    assert!(!h.state().bin.confirm);
    assert!(h.query_by_label_contains("cannot be undone").is_none());
    assert!(h.state().bin.info.is_some(), "nothing was emptied");
}

#[test]
fn after_a_deletion_to_the_recycle_bin_a_banner_explains_the_space_is_not_free_yet() {
    let _g = lock();
    let fx = fixture();
    let mut h = harness(&fx.root);
    h.state_mut().bin.info = Some((2 << 30, 7));
    h.state_mut().bin.queried = true;
    h.state_mut().bin.banner = Some((3, 1 << 30));
    h.run_steps(3);
    assert!(h.query_by_label_contains("Moved to the Recycle Bin: 3").is_some());
    assert!(h.query_by_label_contains("only freed once the Recycle Bin is emptied").is_some());
    assert!(h.query_by_label_contains("Empty the Recycle Bin (2.0 GB)").is_some(), "the way to free it, with the size of the bin");
    let p = center_of(&h, "Dismiss");
    click_at(&mut h, p, PointerButton::Primary);
    assert!(h.state().bin.banner.is_none());
    assert!(h.query_by_label_contains("only freed once the Recycle Bin is emptied").is_none());
}

#[test]
fn the_recycle_bin_texts_are_translated() {
    for t in [
        "Empty the Recycle Bin",
        "Free the space of what was moved to the Recycle Bin.",
        "The space is only freed once the Recycle Bin is emptied.",
        "This empties the whole Recycle Bin, including what was not deleted with Strata. It cannot be undone.",
        "Recycle Bin emptied",
        "The Recycle Bin could not be emptied",
        "Emptying the Recycle Bin...",
        "items",
    ] {
        assert!(crate::i18n::is_translated("fr", t), "no French for: {t}");
    }
}

#[test]
fn a_common_folder_on_the_start_page_starts_its_scan() {
    let _g = lock();
    let fx = fixture();
    let root = fx.root.clone();
    let mut h = start_harness_with(|a| a.quick_folders = Some(vec![("Downloads", root), ("Your user folder", std::env::temp_dir())]));
    assert!(h.query_by_label("Common folders").is_some());
    assert!(h.query_by_label("Your user folder").is_some());
    let p = center_of(&h, "Downloads");
    click_at(&mut h, p, PointerButton::Primary);
    assert_eq!(h.state().path_text, fx.root.to_string_lossy(), "the folder is put in the path box");
    for _ in 0..600 {
        h.step();
        if h.state().handle.is_none() && h.state().loaded.is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(h.state().loaded.is_some(), "and scanned");
}

#[test]
fn the_common_folder_names_are_translated() {
    for t in ["Common folders", "Your user folder", "Downloads", "Desktop", "Documents", "App data", "All users", "Temporary files"] {
        assert!(crate::i18n::is_translated("fr", t), "no French for: {t}");
    }
}

#[test]
fn the_system_space_view_lists_what_was_found_and_copies_the_commands() {
    use crate::analysis::system_space::{Found, Item, Presence};
    let _g = lock();
    let fx = fixture();
    let mut h = harness(&fx.root);
    h.state_mut().system_cache = Some(vec![
        Found { item: Item::Hibernation, size: 8 << 30, presence: Presence::Found },
        Found { item: Item::RestorePoints, size: 0, presence: Presence::Unreadable },
        Found { item: Item::ComponentStore, size: 18 << 30, presence: Presence::Found },
        Found { item: Item::DriverStore, size: 0, presence: Presence::Absent },
        Found { item: Item::RecycleBin, size: 0, presence: Presence::Absent },
    ]);
    h.state_mut().bin.info = Some((3 << 30, 10));
    h.state_mut().bin.queried = true;
    h.state_mut().view = ViewKind::System;
    h.run_steps(4);
    for t in ["Hibernation file (hiberfil.sys)", "Windows component store (WinSxS)", "Restore points and shadow copies", "Recycle Bin", "8.0 GB", "18.0 GB", "3.0 GB"] {
        assert!(h.query_by_label(t).is_some(), "{t}");
    }
    assert!(h.query_by_label_contains("Not readable without administrator rights").is_some(), "what could not be sized says so");
    assert!(h.query_by_label_contains("Not found in this scan:").is_some());
    assert!(h.query_by_label_contains("Driver store").is_some(), "absent items are named in the last line");
    assert!(h.query_by_label_contains("Scan a whole drive").is_some(), "a scan of a folder says it is partial");
    assert!(h.query_by_label("Empty the Recycle Bin (3.0 GB)").is_some(), "the bin can be emptied from here");
    // The topmost "Copy" belongs to the first card (what could not be sized comes first).
    let copy = h.get_all_by_label("Copy").min_by(|a, b| a.rect().center().y.total_cmp(&b.rect().center().y)).unwrap().rect().center();
    click_at(&mut h, copy, PointerButton::Primary);
    assert_eq!(h.state().system_copied.as_deref(), Some("vssadmin list shadowstorage"));
    assert!(h.query_by_label("Copied").is_some(), "the click is acknowledged");
}

#[test]
fn a_scan_never_starts_in_a_view_that_waits_for_the_scan_to_end() {
    let _g = lock();
    let fx = fixture();
    let ctx = egui::Context::default();
    // The last session ended in the Clean-up view: the next launch opens on the tree.
    let st = Settings { language: "en".into(), view: ViewKind::Cleanup, ..Settings::default() };
    let app = App::new(&ctx, st.clone(), &RunOptions::default());
    assert_eq!(app.view, ViewKind::Tree);
    // A view that works while scanning is remembered as before.
    let app = App::new(&ctx, Settings { view: ViewKind::Treemap, ..st.clone() }, &RunOptions::default());
    assert_eq!(app.view, ViewKind::Treemap);
    // Asked for on the command line, it is honoured.
    let app = App::new(&ctx, st, &RunOptions { view: Some(ViewKind::Cleanup), ..RunOptions::default() });
    assert_eq!(app.view, ViewKind::Cleanup);
    // Starting a scan from such a view switches to the tree; the others stay put.
    for (from, to) in [(ViewKind::Cleanup, ViewKind::Tree), (ViewKind::System, ViewKind::Tree), (ViewKind::Age, ViewKind::Tree), (ViewKind::Duplicates, ViewKind::Tree), (ViewKind::Chart, ViewKind::Chart)] {
        let mut app = App::new(&ctx, Settings { language: "en".into(), ..Settings::default() }, &RunOptions::default());
        app.persist_enabled = false;
        app.settings_path = None;
        app.path_text = fx.root.to_string_lossy().into_owned();
        app.view = from;
        app.start_scan();
        assert_eq!(app.view, to, "starting a scan from {from:?}");
    }
    // A screenshot keeps the view it was asked for.
    let opts = RunOptions { screenshot: Some(PathBuf::from("never-written.png")), view: Some(ViewKind::Cleanup), ..RunOptions::default() };
    let mut app = App::new(&ctx, Settings::default(), &opts);
    app.path_text = fx.root.to_string_lossy().into_owned();
    app.start_scan();
    assert_eq!(app.view, ViewKind::Cleanup);
}

fn release(version: &str) -> crate::update::Release {
    crate::update::Release { version: version.into(), url: format!("https://github.com/laurentvv/strata/releases/tag/v{version}") }
}

#[test]
fn the_update_check_never_asks_the_network_unless_it_is_on_and_the_app_persists() {
    let _g = lock();
    let ctx = egui::Context::default();
    for (on, persist) in [(false, true), (true, false), (false, false)] {
        let mut app = App::new(&ctx, Settings { language: "en".into(), check_updates: on, ..Settings::default() }, &RunOptions::default());
        app.persist_enabled = persist;
        app.settings_path = None;
        app.maybe_check_for_update();
        assert!(app.updates.rx.is_none(), "check_updates {on}, persistence {persist}");
    }
}

#[test]
fn a_newer_release_is_offered_unless_skipped_and_a_failure_changes_nothing() {
    let _g = lock();
    let ctx = egui::Context::default();
    let answer = |r: Result<crate::update::Outcome, String>| {
        let (tx, rx) = crossbeam_channel::bounded(1);
        tx.send(r).unwrap();
        rx
    };
    let mut app = App::new(&ctx, Settings { language: "en".into(), skip_update_version: "0.3.0".into(), ..Settings::default() }, &RunOptions::default());
    app.updates.rx = Some(answer(Err("offline".into())));
    app.poll_update(&ctx);
    assert!(app.updates.offer.is_none() && app.settings.last_update_check == 0, "a failure is silent and retried at the next launch");
    app.updates.rx = Some(answer(Ok(crate::update::Outcome::Available(release("0.3.0")))));
    app.poll_update(&ctx);
    assert!(app.updates.offer.is_none(), "a skipped version is not offered again");
    assert!(app.settings.last_update_check > 0, "but the check counts as done");
    app.updates.rx = Some(answer(Ok(crate::update::Outcome::Available(release("0.4.0")))));
    app.poll_update(&ctx);
    assert_eq!(app.updates.offer, Some(release("0.4.0")));
    app.updates.offer = None;
    app.updates.rx = Some(answer(Ok(crate::update::Outcome::UpToDate)));
    app.poll_update(&ctx);
    assert!(app.updates.offer.is_none());
}

#[test]
fn the_update_banner_names_the_version_and_can_skip_or_dismiss_it() {
    let _g = lock();
    let mut h = start_harness_with(|a| a.updates.offer = Some(release("0.9.0")));
    assert!(h.query_by_label_contains("0.9.0").is_some());
    assert!(h.query_by_label("Open the download page").is_some());
    let p = center_of(&h, "Dismiss");
    click_at(&mut h, p, PointerButton::Primary);
    assert!(h.state().updates.offer.is_none());
    assert!(h.state().settings.skip_update_version.is_empty(), "dismissing is for this run only");
    let mut h = start_harness_with(|a| a.updates.offer = Some(release("0.9.0")));
    let p = center_of(&h, "Skip this version");
    click_at(&mut h, p, PointerButton::Primary);
    assert!(h.state().updates.offer.is_none());
    assert_eq!(h.state().settings.skip_update_version, "0.9.0", "skipping is remembered");
}

#[test]
fn the_options_window_offers_the_update_check_and_says_what_it_sends() {
    let _g = lock();
    let mut h = start_harness_with(|a| a.show_options = true);
    assert!(h.query_by_label("Updates").is_some());
    assert!(!h.state().settings.check_updates);
    let p = center_of(&h, "Check for a newer version when Strata starts");
    click_at(&mut h, p, PointerButton::Primary);
    assert!(h.state().settings.check_updates, "ticking turns it on");
    assert!(h.query_by_label_contains("sees your IP address").is_some(), "the note says what the request reveals");
}

#[test]
fn the_update_texts_are_translated() {
    for t in [
        "A newer version is available: {version} (you have {current}).",
        "Open the download page",
        "Skip this version",
        "Updates",
        "Check for a newer version when Strata starts",
        "Asks GitHub for the latest release at most once a day (GitHub sees your IP address, as for any web request). No information about your files is sent, and nothing is downloaded or installed.",
    ] {
        assert!(crate::i18n::is_translated("fr", t), "no French for: {t}");
    }
}

#[test]
fn a_cleanup_item_can_be_ignored_and_shown_again() {
    let _g = lock();
    let dir = tempfile::tempdir().unwrap();
    let r = dir.path();
    let put = |p: &str, n: usize| {
        let f = r.join(p);
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(f, vec![1u8; n]).unwrap();
    };
    put("crate/Cargo.toml", 10);
    put("crate/target/debug/a.bin", 8000);
    let mut h = harness(r);
    h.state_mut().view = ViewKind::Cleanup;
    h.run_steps(4);
    assert!(h.query_by_label("Rust build output").is_some());

    let p = center_of(&h, "Rust build output");
    click_at(&mut h, p, PointerButton::Secondary);
    let ignore_pos = menu_item_pos(&h, "Ignore in Clean-up");
    click_at(&mut h, ignore_pos, PointerButton::Primary);
    h.run_steps(4);
    assert!(h.query_by_label("Rust build output").is_none(), "ignored folder disappears from Clean-up");
    assert_eq!(h.state().settings.cleanup_ignored.len(), 1);

    let reset_pos = h.get_by_label_contains("Show ignored again").rect().center();
    click_at(&mut h, reset_pos, PointerButton::Primary);
    h.run_steps(4);
    assert!(h.state().settings.cleanup_ignored.is_empty());
    assert!(h.query_by_label("Rust build output").is_some(), "restored folder shows up again");
}

#[test]
fn a_dead_scan_worker_is_reported_and_what_was_found_is_kept() {
    let _g = lock();
    let fx = fixture();
    let mut h = harness(&fx.root);
    // A scan in progress whose worker dies: its last message says so, and nothing else ever comes.
    let (tx, rx) = crossbeam_channel::unbounded();
    let _ = tx.send(ScanMsg::Notice(Notice::WorkerFailed("simulated crash".into())));
    drop(tx);
    // The last snapshot of a scan in progress, its root still marked as being worked on.
    h.state_mut().loaded.as_mut().unwrap().tree.nodes[0].scanning = true;
    let before = h.state().loaded.as_ref().unwrap().tree.nodes.len();
    h.state_mut().handle = Some(ScanHandle { progress: Arc::new(Default::default()), cancel: Arc::new(AtomicBool::new(false)), rx });
    h.run_steps(3);
    {
        let app = h.state();
        assert!(app.handle.is_none(), "the wait for the scan ended");
        assert_eq!(app.status, "Scan stopped");
        let note = app.scan_note.as_deref().unwrap_or_default();
        assert!(note.contains("internal error") && note.contains("simulated crash"), "{note}");
        let tree = &app.loaded.as_ref().unwrap().tree;
        assert!(tree.nodes.iter().all(|n| !n.scanning), "no folder is left marked as still scanning");
        assert_eq!(tree.nodes.len(), before, "the tree found until then is still there");
    }
    // A new scan works.
    h.state_mut().path_text = fx.root.to_string_lossy().into_owned();
    h.state_mut().start_scan();
    for _ in 0..600 {
        h.step();
        if h.state().handle.is_none() {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(h.state().handle.is_none());
    assert_eq!(h.state().status, "Scan complete");
}

#[test]
fn a_scan_note_is_written_in_full_above_the_tree_until_it_is_dismissed() {
    let _g = lock();
    // The status line only keeps the beginning of a long sentence: at the default window width the
    // reason of a refused fast scan must still be read in full, on the start page and above a tree.
    let squeeze = |s: &str| s.chars().filter(|c| !c.is_whitespace()).collect::<String>();
    let fx = fixture();
    for lang in ["en", "fr"] {
        crate::i18n::set_language(lang);
        let text = notice_text(&Notice::FastScan(FastScanError::Volume("not an NTFS volume".into())));
        let size = egui::vec2(1200.0, 900.0);
        let start_page = frames(lang, size, |a| a.scan_note = Some(text.clone()));
        let above_tree = frames_after_scan(&fx.root, lang, size, |a| a.scan_note = Some(text.clone()));
        for out in [start_page, above_tree] {
            let drawn = drawn_texts(&out).concat();
            assert!(squeeze(&drawn).contains(&squeeze(&text)), "[{lang}] the note is cut short: {drawn:?}");
        }
    }
    crate::i18n::set_language("en");
    // Dismiss closes it, and a new scan starts without it.
    let mut h = harness(&fx.root);
    h.state_mut().scan_note = Some("refused".into());
    h.run_steps(2);
    let p = center_of(&h, "Dismiss");
    click_at(&mut h, p, PointerButton::Primary);
    h.run_steps(2);
    assert!(h.state().scan_note.is_none(), "Dismiss closes the note");
    h.state_mut().scan_note = Some("refused".into());
    h.state_mut().start_scan();
    assert!(h.state().scan_note.is_none(), "a new scan clears the note");
}

#[test]
fn scan_notices_are_worded_in_the_language_of_the_interface() {
    let _g = lock();
    crate::i18n::set_language("fr");
    assert_eq!(notice_text(&Notice::FastScan(FastScanError::NeedsAdmin)), "L'analyse NTFS rapide demande les droits administrateur ; l'analyse normale est utilisée");
    assert_eq!(notice_text(&Notice::FastScan(FastScanError::Volume("not an NTFS volume".into()))), "Échec de l'analyse NTFS rapide (not an NTFS volume). L'analyse normale est utilisée.");
    assert!(notice_text(&Notice::WorkerFailed("boom".into())).contains("erreur interne"));
    crate::i18n::set_language("en");
    assert_eq!(notice_text(&Notice::FastScan(FastScanError::NeedsDrive)), "Fast NTFS scan needs a whole drive (C:, D:...); using the regular scan");
    assert_eq!(notice_text(&Notice::FastScan(FastScanError::Volume("torn".into()))), "Fast NTFS scan failed (torn). Using the regular scan.");
}

#[test]
fn the_selection_count_agrees_in_number() {
    let _g = lock();
    crate::i18n::set_language("fr");
    assert_eq!(items_selected(1), "élément sélectionné");
    assert_eq!(items_selected(3), "éléments sélectionnés");
    crate::i18n::set_language("en");
    assert_eq!(items_selected(1), "item selected");
    assert_eq!(items_selected(3), "items selected");
}

#[test]
fn a_dead_drive_query_is_asked_again_and_the_drives_show_up() {
    let _g = lock();
    let mut h = start_harness(false);
    // The worker of a drive query is gone: its receiver answers "disconnected".
    let (tx, rx) = std::sync::mpsc::channel::<Vec<(String, scan::DiskInfo)>>();
    drop(tx);
    h.state_mut().drive_rx = Some(rx);
    h.state_mut().drive_infos.clear();
    h.state_mut().drives.clear();
    h.state_mut().drive_checked = None;
    h.run_steps(1);
    assert!(h.state().drive_rx.is_some(), "the drives are asked for again right away");
    for _ in 0..300 {
        if h.state().drive_rx.is_none() {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
        h.run_steps(1);
    }
    assert!(h.state().drive_rx.is_none(), "the new query answered");
    if cfg!(windows) {
        assert!(h.state().drive_infos.iter().any(|(d, _)| d == "C:\\"), "{:?}", h.state().drive_infos);
    }
    assert_eq!(h.state().drives.len(), h.state().drive_infos.len(), "the Drive menu lists the drives of the cards");
}
