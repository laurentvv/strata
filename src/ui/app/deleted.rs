//! The "Deleted files" view: what the NTFS Master File Table of a drive still says about the files
//! deleted from it, whether their data is still free, and a copy of them to a folder on another
//! drive. Strata writes nothing to the drive it reads.

use super::*;
use crate::scan::deleted::{self, DataState, DeletedFile, DeletedMsg, DeletedScan, RecoverError, RecoverMsg, RecoverSummary};
use crate::scan::mft::FastScanError;
use crate::ui::theme::{DANGER, RISK_CHECK, RISK_SAFE};
use std::collections::HashSet;
use std::path::Path;

const INTRO: &str = "Files deleted from the drive that its file system still describes, and the state of their data. Strata writes nothing to the drive: recovering copies the ticked files to a folder on another drive.";
const TRIM: &str = "On a solid-state drive, deleted data is erased within seconds (TRIM). Stop using the drive now to keep a chance of recovering anything.";

/// One file of a recovery: where it was written, and what came out.
type Line = (PathBuf, Result<deleted::Recovered, RecoverError>);

pub(super) struct DeletedRun {
    pub(super) handle: deleted::DeletedHandle,
}

pub(super) struct RecoverRun {
    pub(super) handle: deleted::RecoverHandle,
    pub(super) dest: PathBuf,
    pub(super) total: usize,
    pub(super) report: Vec<Line>,
}

/// How a recovery ended: its summary, or why it could not start.
pub(super) struct RecoverOutcome {
    pub(super) dest: PathBuf,
    pub(super) summary: Option<RecoverSummary>,
    pub(super) refused: Option<String>,
    pub(super) report: Vec<Line>,
}

/// State of the view between frames.
#[derive(Default)]
pub(super) struct DeletedView {
    /// The drive searched, as a scan root (`D:\`).
    pub(super) drive: Option<String>,
    run: Option<DeletedRun>,
    pub(super) result: Option<Box<DeletedScan>>,
    /// Why the last search could not run: nothing starts again until asked.
    pub(super) refusal: Option<FastScanError>,
    /// Rows of the result matching the filter, biggest first (indices into its `files`).
    shown: Vec<usize>,
    filter: String,
    /// Records of the ticked files.
    pub(super) ticked: HashSet<u64>,
    pub(super) recover: Option<RecoverRun>,
    pub(super) outcome: Option<RecoverOutcome>,
    /// Why the last recovery could not start (the folder chosen lies on the drive being read).
    pub(super) problem: Option<String>,
}

impl DeletedView {
    /// A search or a recovery is running: the view asks to be drawn again.
    pub(super) fn busy(&self) -> bool {
        self.run.is_some() || self.recover.is_some()
    }

    /// Nothing to wait for any more: the last answer is on screen.
    pub(super) fn settled(&self) -> bool {
        !self.busy()
    }

    /// Keep the result `scan` and its rows for the filter, biggest first.
    pub(super) fn show(&mut self, scan: Box<DeletedScan>) {
        self.result = Some(scan);
        self.refusal = None;
        self.ticked.clear();
        self.refilter();
    }

    /// The rows of the result that match the filter, biggest first (equal sizes keep the order of the table).
    fn refilter(&mut self) {
        let needle = self.filter.trim().to_lowercase();
        let mut shown: Vec<usize> = self
            .result
            .iter()
            .flat_map(|s| s.files.iter().enumerate())
            .filter(|(_, f)| needle.is_empty() || path_of(f).to_lowercase().contains(&needle))
            .map(|(i, _)| i)
            .collect();
        if let Some(scan) = &self.result {
            shown.sort_by(|&a, &b| scan.files[b].size.cmp(&scan.files[a].size));
        }
        self.shown = shown;
    }

    /// The file drawn at `row`.
    fn file_at(&self, row: usize) -> Option<&DeletedFile> {
        let scan = self.result.as_deref()?;
        scan.files.get(*self.shown.get(row)?)
    }

    /// The ticked files, as much as the result still describes them.
    fn ticked<'a>(&'a self, scan: &'a DeletedScan) -> impl Iterator<Item = &'a DeletedFile> + 'a {
        scan.files.iter().filter(move |f| self.ticked.contains(&f.record))
    }
}

/// The path of a deleted file as it was on the drive.
pub(super) fn path_of(file: &DeletedFile) -> String {
    if file.folder.is_empty() {
        file.name.clone()
    } else {
        format!("{}\\{}", file.folder, file.name)
    }
}

fn state_text(state: DataState) -> String {
    match state {
        DataState::Free => tr("still there"),
        DataState::PartlyReused => tr("partly reused"),
        DataState::Reused => tr("reused"),
        DataState::Unknown => tr("unknown"),
    }
}

/// The length of a search, short: "830 ms", "1.2 s", "2 min 05 s".
fn elapsed_text(d: Duration) -> String {
    let secs = d.as_secs_f64();
    if secs < 1.0 {
        let ms = secs * 1000.0;
        let decimals = if ms >= 100.0 { 0 } else { 1 };
        format!("{} ms", fmt::decimal_in(ms, decimals, fmt::loc()))
    } else if secs < 60.0 {
        format!("{} s", fmt::decimal_in(secs, 1, fmt::loc()))
    } else {
        format!("{} min {:02} s", d.as_secs() / 60, d.as_secs() % 60)
    }
}

fn state_colour(state: DataState) -> Color32 {
    match state {
        DataState::Free => RISK_SAFE,
        DataState::PartlyReused => RISK_CHECK,
        DataState::Reused => DANGER,
        DataState::Unknown => Color32::GRAY,
    }
}

/// The data of a file whose clusters are all in use again is gone: copying it would copy other files.
fn tickable(file: &DeletedFile) -> bool {
    file.state != DataState::Reused
}

fn error_text(e: &RecoverError) -> String {
    match e {
        RecoverError::Reused => tr("the record was reused by another file"),
        RecoverError::Unreadable(what) => format!("{} {what}", tr("unreadable:")),
        RecoverError::Write(what) => format!("{} {what}", tr("cannot write:")),
        RecoverError::Cancelled => tr("cancelled"),
    }
}

/// Why the search for deleted files could not run, in the language of the interface (the scan
/// threads speak English to the command line; the wording is decided here).
pub(super) fn refusal_text(e: &FastScanError) -> String {
    match e {
        FastScanError::OnlyWindows => tr("Deleted files can only be listed on Windows."),
        FastScanError::NeedsDrive => tr("Choose a whole drive (C:, D:...)."),
        FastScanError::NeedsAdmin => tr("Listing deleted files needs administrator rights."),
        FastScanError::Volume(what) => format!("{} ({what})", tr("The deleted files of this drive could not be read")),
    }
}

/// The reason of a refusal met by a worker, in the words of the drive.
fn refusal_of(notice: &Notice) -> FastScanError {
    match notice {
        Notice::FastScan(e) => e.clone(),
        Notice::WorkerFailed(detail) => FastScanError::Volume(detail.clone()),
    }
}

/// `D:\` for any path on drive D (`D:\Users`, `\\?\E:\a`), else `None`.
fn drive_root(path: &str) -> Option<String> {
    use std::path::{Component, Prefix};
    Path::new(path).components().find_map(|c| match c {
        Component::Prefix(p) => match p.kind() {
            Prefix::Disk(b) | Prefix::VerbatimDisk(b) => Some(format!("{}:\\", (b as char).to_ascii_uppercase())),
            _ => None,
        },
        _ => None,
    })
}

/// The drive the view starts with: that of the last scan (or of the path field) when it is a whole
/// drive, else the first one Windows lists, else `C:\`.
pub(super) fn default_drive(current: &str, root: Option<&Path>, drives: &[String]) -> String {
    let listed = |p: &str| drives.iter().find(|d| d.eq_ignore_ascii_case(p)).cloned().or_else(|| drive_root(p));
    root.and_then(|r| listed(&r.to_string_lossy())).or_else(|| listed(current.trim())).or_else(|| drives.first().cloned()).unwrap_or_else(|| "C:\\".to_string())
}

/// What the user asked for while the view was drawn.
#[derive(Default)]
struct Asked {
    drive: Option<String>,
    search: bool,
    refilter: bool,
    tick_all: bool,
    untick: bool,
    copy: bool,
    open: bool,
    restart: bool,
    toggles: Vec<u64>,
}


impl App {
    /// Search the deleted files of the chosen drive on a worker thread.
    fn start_deleted(&mut self) {
        let Some(drive) = self.deleted.drive.clone() else { return };
        self.deleted.refusal = None;
        self.deleted.outcome = None;
        self.deleted.problem = None;
        self.deleted.result = None;
        self.deleted.shown.clear();
        self.deleted.ticked.clear();
        let handle = deleted::spawn_deleted(Path::new(&drive));
        self.deleted.run = Some(DeletedRun { handle });
    }

    /// Take the answers of the search and of a recovery as they come.
    pub(super) fn poll_deleted(&mut self) {
        let answer = self.deleted.run.as_ref().and_then(|run| run.handle.rx.try_recv().ok());
        if let Some(msg) = answer {
            self.deleted.run = None;
            // A cancelled search keeps what was found before it.
            match msg {
                DeletedMsg::Done(scan) => self.deleted.show(scan),
                DeletedMsg::Refused(notice) => self.deleted.refusal = Some(refusal_of(&notice)),
                DeletedMsg::Failed(detail) => self.deleted.refusal = Some(FastScanError::Volume(detail)),
            }
        }
        let mut end: Option<RecoverMsg> = None;
        if let Some(run) = self.deleted.recover.as_mut() {
            while let Ok(msg) = run.handle.rx.try_recv() {
                match msg {
                    RecoverMsg::Item(path, outcome) => run.report.push((path, outcome)),
                    last => {
                        end = Some(last);
                        break;
                    }
                }
            }
        }
        let Some(msg) = end else { return };
        let Some(run) = self.deleted.recover.take() else { return };
        let stopped = tr("The recovery stopped on an internal error; start it again.");
        let mut report = run.report;
        let (summary, refused) = match msg {
            RecoverMsg::Done(summary) => (Some(*summary), None),
            RecoverMsg::Refused(notice) => (None, Some(refusal_text(&refusal_of(&notice)))),
            RecoverMsg::Failed(detail) => (None, Some(format!("{stopped} ({detail})"))),
            // The channel closes on a message that ends the recovery: an item is never the last one.
            RecoverMsg::Item(path, outcome) => {
                report.push((path, outcome));
                (None, Some(stopped))
            }
        };
        self.deleted.outcome = Some(RecoverOutcome { dest: run.dest, summary, refused, report });
    }

    /// Copy the ticked files of the result to `dest`, a folder on another drive.
    pub(super) fn recover_ticked_to(&mut self, dest: PathBuf) {
        let root = PathBuf::from(self.deleted.drive.clone().unwrap_or_default());
        if deleted::destination_problem(&root, &dest).is_err() {
            self.deleted.problem = Some(tr("Choose a folder on another drive: recovering onto the drive being read could overwrite the very files to recover."));
            return;
        }
        let files: Vec<DeletedFile> = self.deleted.result.as_deref().map(|scan| self.deleted.ticked(scan).filter(|f| tickable(f)).cloned().collect()).unwrap_or_default();
        if files.is_empty() {
            return;
        }
        self.deleted.problem = None;
        self.deleted.outcome = None;
        let total = files.len();
        let handle = deleted::spawn_recover(&root, files, dest.clone());
        self.deleted.recover = Some(RecoverRun { handle, dest, total, report: Vec::new() });
    }

    /// The "Deleted files" view: a drive, its deleted files, and a copy of the ticked ones elsewhere.
    pub(super) fn deleted_view(&mut self, ui: &mut egui::Ui) {
        if self.deleted.drive.is_none() {
            self.deleted.drive = Some(default_drive(&self.path_text, self.loaded.as_ref().map(|l| l.root.as_path()), &self.drives));
        }
        // Opening the view searches the drive; after a refusal nothing starts again until asked.
        if !self.deleted.busy() && self.deleted.result.is_none() && self.deleted.refusal.is_none() {
            self.start_deleted();
        }
        let mut asked = Asked::default();
        ui.add_space(4.0);
        ui.label(RichText::new(tr(INTRO)).weak());
        ui.label(RichText::new(tr(TRIM)).color(RISK_CHECK));
        ui.add_space(6.0);

        ui.horizontal(|ui| {
            ui.label(tr("Drive"));
            let chosen = self.deleted.drive.clone().unwrap_or_default();
            egui::ComboBox::from_id_salt("deleted-drive").selected_text(&chosen).show_ui(ui, |ui| {
                for drive in self.drives.clone() {
                    if ui.selectable_label(drive.eq_ignore_ascii_case(&chosen), &drive).clicked() {
                        asked.drive = Some(drive);
                        ui.close();
                    }
                }
            });
            if let Some(run) = &self.deleted.run {
                ui.spinner();
                let (found, records) = (run.handle.progress.files.load(Ordering::Relaxed), run.handle.progress.dirs.load(Ordering::Relaxed));
                ui.label(format!("{} {} - {} {}", fmt::group_int(found), tr("deleted files found"), fmt::group_int(records), tr("records read")));
                if ui.button(tr("Cancel")).clicked() {
                    run.handle.cancel.store(true, Ordering::Relaxed);
                }
            } else {
                let again = self.deleted.result.is_some() || self.deleted.refusal.is_some();
                let button = ui.button(if again { tr("Search again") } else { tr("Search deleted files") });
                asked.search = button.clicked();
            }
        });

        if let Some(e) = self.deleted.refusal.as_ref() {
            let text = refusal_text(e);
            ui.horizontal(|ui| {
                ui.label(RichText::new(text).color(DANGER));
                if matches!(e, FastScanError::NeedsAdmin) && self.not_admin {
                    asked.restart = ui.button(tr("Restart as Administrator")).clicked();
                }
            });
        }
        if let Some(text) = self.deleted.problem.clone() {
            ui.label(RichText::new(text).color(DANGER));
        }

        // (headline, nothing found, cut at the bound, cancelled, word on the states)
        let summary = self.deleted.result.as_deref().map(|scan| {
            let data: u64 = scan.files.iter().map(|f| f.size).sum();
            let head = tr("Deleted files: {count} ({size} of data) in {time}.")
                .replace("{count}", &fmt::group_int(scan.files.len() as u64))
                .replace("{size}", &format_bytes(data))
                .replace("{time}", &elapsed_text(scan.elapsed));
            let states = if scan.bitmap { tr("The states come from the allocation bitmap of the drive.") } else { tr("The allocation bitmap could not be read: the states of the data are unknown.") };
            (head, scan.files.is_empty(), scan.truncated, scan.cancelled, states)
        });
        if let Some((head, empty, cut, cancelled, states)) = &summary {
            if *empty {
                ui.label(tr("No deleted file is described on this drive."));
            } else {
                ui.label(RichText::new(head).strong());
            }
            if *cut {
                let text = tr("Only the first {count} deleted files are listed; the drive holds more.").replace("{count}", &fmt::group_int(deleted::MAX_DELETED as u64));
                ui.label(RichText::new(text).color(RISK_CHECK));
            }
            if *cancelled {
                ui.label(RichText::new(tr("Cancelled: the drive was not read to its end.")).color(RISK_CHECK));
            }
            ui.label(RichText::new(states).weak());
        }
        if summary.as_ref().is_some_and(|s| !s.1) {
            self.deleted_toolbar(ui, &mut asked);
            self.deleted_table(ui, &mut asked);
        }

        if let Some(run) = &self.deleted.recover {
            let (done, bytes) = (run.handle.progress.files.load(Ordering::Relaxed), run.handle.progress.bytes.load(Ordering::Relaxed));
            let text = tr("Copying {done} / {total} files ({bytes})...")
                .replace("{done}", &fmt::group_int(done))
                .replace("{total}", &fmt::group_int(run.total as u64))
                .replace("{bytes}", &format_bytes(bytes));
            ui.horizontal(|ui| {
                ui.label(text);
                ui.add(egui::ProgressBar::new(done as f32 / run.total.max(1) as f32).desired_width(160.0));
                if ui.button(tr("Cancel")).clicked() {
                    run.handle.cancel.store(true, Ordering::Relaxed);
                }
            });
        }
        if let Some(out) = self.deleted.outcome.as_ref() {
            let mut lines: String = out
                .report
                .iter()
                .filter_map(|(path, res)| match res {
                    Ok(r) if r.zero_filled => Some(format!("{} - {}", path.display(), tr("zeros"))),
                    Err(e) => Some(format!("{} - {}", path.display(), error_text(e))),
                    _ => None,
                })
                .take(40)
                .collect::<Vec<_>>()
                .join("\n");
            egui::Frame::new().fill(ui.visuals().faint_bg_color).inner_margin(6.0).show(ui, |ui| {
                ui.set_width(ui.available_width());
                if let Some(s) = &out.summary {
                    let head = tr(if s.recovered == 1 { "One file ({size}) copied to {dest}." } else { "{count} files ({size}) copied to {dest}." })
                        .replace("{count}", &fmt::group_int(s.recovered as u64))
                        .replace("{size}", &format_bytes(s.bytes))
                        .replace("{dest}", &out.dest.display().to_string());
                    ui.label(RichText::new(head).strong());
                    if s.zero_filled > 0 {
                        ui.label(RichText::new(tr("{count} came out as zeros: erased by the drive, or overwritten.").replace("{count}", &fmt::group_int(s.zero_filled as u64))).color(RISK_CHECK));
                    }
                    if s.reused > 0 {
                        ui.label(tr("{count} had been reused by another file: nothing was copied.").replace("{count}", &fmt::group_int(s.reused as u64)));
                    }
                    if s.failed > 0 {
                        ui.label(RichText::new(tr("{count} could not be copied.").replace("{count}", &fmt::group_int(s.failed as u64))).color(DANGER));
                    }
                    if s.cancelled {
                        ui.label(tr("Cancelled: the files copied so far are kept."));
                    }
                } else if let Some(text) = &out.refused {
                    ui.label(RichText::new(text.clone()).color(DANGER));
                }
                if !lines.is_empty() {
                    ui.add(egui::TextEdit::multiline(&mut lines).desired_width(f32::INFINITY).interactive(false));
                }
                asked.open = ui.button(tr("Open the folder")).clicked();
            });
            ui.add_space(4.0);
        }

        if asked.drive.is_some() || asked.search {
            if let Some(drive) = asked.drive.take() {
                self.deleted.drive = Some(drive);
            }
            self.start_deleted();
        }
        if asked.refilter {
            self.deleted.refilter();
        }
        if asked.tick_all {
            let records: Vec<u64> = (0..self.deleted.shown.len()).filter_map(|row| self.deleted.file_at(row)).filter(|f| tickable(f)).map(|f| f.record).collect();
            self.deleted.ticked.extend(records);
        }
        if asked.untick {
            self.deleted.ticked.clear();
        }
        for record in asked.toggles {
            if !self.deleted.ticked.remove(&record) {
                self.deleted.ticked.insert(record);
            }
        }
        if asked.copy {
            if let Some(dest) = rfd::FileDialog::new().pick_folder() {
                self.recover_ticked_to(dest);
            }
        }
        if asked.open {
            if let Some(dest) = self.deleted.outcome.as_ref().map(|o| o.dest.clone()) {
                open_in_explorer(&dest);
            }
        }
        if asked.restart {
            let ctx = ui.ctx().clone();
            self.run_cmd(&ctx, Cmd::RestartAdmin);
        }
    }

    /// Filter, ticks, and the way to a folder on another drive.
    fn deleted_toolbar(&mut self, ui: &mut egui::Ui, asked: &mut Asked) {
        let (count, bytes) = self
            .deleted
            .result
            .as_deref()
            .map(|scan| self.deleted.ticked(scan).fold((0usize, 0u64), |(n, b), f| (n + 1, b + f.size)))
            .unwrap_or_default();
        ui.horizontal(|ui| {
            ui.label(tr("Filter"));
            let edit = ui.add(egui::TextEdit::singleline(&mut self.deleted.filter).desired_width(180.0).hint_text(tr("Part of the path")));
            asked.refilter = edit.changed();
            asked.tick_all = ui.small_button(tr("Tick all")).clicked();
            asked.untick = ui.small_button(tr("Untick all")).clicked();
            if count > 0 {
                let text = format!("{} {}, {}", count, tr(if count == 1 { "file ticked" } else { "files ticked" }), format_bytes(bytes));
                ui.label(RichText::new(text).strong());
            }
            let running = self.deleted.recover.is_some();
            if ui.add_enabled(count > 0 && !running, egui::Button::new(tr("Copy to another drive..."))).clicked() {
                asked.copy = true;
            }
        });
    }

    /// Rows of the result, biggest first: a tick, the path, the size, the date and the state of the data.
    fn deleted_table(&self, ui: &mut egui::Ui, asked: &mut Asked) {
        let d = &self.deleted;
        let Some(scan) = d.result.as_deref() else { return };
        let toggles = &mut asked.toggles;
        ui.push_id("deleted-table", |ui| {
            ui.style_mut().interaction.selectable_labels = false;
            TableBuilder::new(ui)
                .striped(true)
                .resizable(true)
                .sense(Sense::click())
                .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
                .column(Column::initial(30.0).at_least(24.0))
                .column(Column::initial(560.0).at_least(160.0).clip(true))
                .column(Column::initial(100.0).at_least(60.0))
                .column(Column::initial(130.0).at_least(100.0))
                .column(Column::remainder().at_least(110.0))
                .header(22.0, |mut h| {
                    for caption in ["", "Path", "Size", "Last Modified", "Data"] {
                        h.col(|ui| {
                            ui.label(RichText::new(tr(caption)).strong());
                        });
                    }
                })
                .body(|body| {
                    body.rows(20.0, d.shown.len(), |mut row| {
                        let Some(&i) = d.shown.get(row.index()) else { return };
                        let file = &scan.files[i];
                        let record = file.record;
                        let on = d.ticked.contains(&record);
                        row.set_selected(on);
                        let mut tick_clicked = false;
                        row.col(|ui| {
                            let mut tick = on;
                            tick_clicked = ui.add_enabled(tickable(file), egui::Checkbox::new(&mut tick, "")).clicked();
                        });
                        if tick_clicked {
                            toggles.push(record);
                        }
                        row.col(|ui| {
                            ui.add(egui::Label::new(path_of(file)).truncate());
                        });
                        row.col(|ui| {
                            ui.label(format_bytes(file.size));
                        });
                        row.col(|ui| {
                            ui.label(format_time(file.modified));
                        });
                        row.col(|ui| {
                            ui.label(RichText::new(state_text(file.state)).color(state_colour(file.state)));
                        });
                        // A click on the tick is its own: the row must not undo it.
                        if !tick_clicked && row.response().clicked() && tickable(file) {
                            toggles.push(record);
                        }
                    });
                });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every text the view can draw.
    const TEXTS: &[&str] = &[
        INTRO,
        TRIM,
        "Deleted files",
        "Files deleted from a drive that the file system still describes, with a copy of them to another drive.",
        "deleted files found",
        "records read",
        "Search again",
        "Search deleted files",
        "Deleted files can only be listed on Windows.",
        "Choose a whole drive (C:, D:...).",
        "Listing deleted files needs administrator rights.",
        "The deleted files of this drive could not be read",
        "Deleted files: {count} ({size} of data) in {time}.",
        "No deleted file is described on this drive.",
        "Only the first {count} deleted files are listed; the drive holds more.",
        "Cancelled: the drive was not read to its end.",
        "The states come from the allocation bitmap of the drive.",
        "The allocation bitmap could not be read: the states of the data are unknown.",
        "Part of the path",
        "Tick all",
        "Untick all",
        "file ticked",
        "files ticked",
        "Copy to another drive...",
        "Data",
        "still there",
        "partly reused",
        "reused",
        "unknown",
        "Copying {done} / {total} files ({bytes})...",
        "One file ({size}) copied to {dest}.",
        "{count} files ({size}) copied to {dest}.",
        "{count} came out as zeros: erased by the drive, or overwritten.",
        "{count} had been reused by another file: nothing was copied.",
        "{count} could not be copied.",
        "Cancelled: the files copied so far are kept.",
        "zeros",
        "Open the folder",
        "Choose a folder on another drive: recovering onto the drive being read could overwrite the very files to recover.",
        "the record was reused by another file",
        "unreadable:",
        "cannot write:",
        "cancelled",
        "The recovery stopped on an internal error; start it again.",
    ];

    #[test]
    fn every_text_of_the_view_has_a_french_translation() {
        let missing: Vec<&&str> = TEXTS.iter().filter(|t| !crate::i18n::is_translated("fr", t)).collect();
        assert!(missing.is_empty(), "no French for: {missing:#?}");
    }

    #[test]
    fn the_length_of_a_search_is_short_and_in_the_right_unit() {
        assert_eq!(elapsed_text(Duration::from_micros(795_100)), "795 ms");
        assert!(elapsed_text(Duration::from_micros(830)).ends_with(" ms"), "under ten milliseconds keeps a decimal");
        assert_eq!(elapsed_text(Duration::from_millis(1400)), format!("{} s", fmt::decimal_in(1.4, 1, fmt::loc())));
        assert_eq!(elapsed_text(Duration::from_secs(125)), "2 min 05 s");
    }

    #[cfg(windows)]
    #[test]
    fn the_view_starts_on_the_drive_of_the_last_scan() {
        let drives = vec!["C:\\".to_string(), "D:\\".to_string()];
        assert_eq!(default_drive("", Some(Path::new(r"D:\Users")), &drives), "D:\\");
        assert_eq!(default_drive("C:\\Users\\me", Some(Path::new(r"C:\Users\me")), &drives), "C:\\");
        assert_eq!(default_drive("E:\\", None, &drives), "E:\\", "the path field names a whole drive");
        assert_eq!(default_drive("", None, &drives), "C:\\", "nothing scanned: the first drive");
        assert_eq!(default_drive("relative\\folder", None, &[]), "C:\\", "no drive to be found");
    }

    #[test]
    fn rows_follow_the_filter_biggest_first_and_reused_data_is_not_offered() {
        let file = |record: u64, name: &str, size: u64, state: DataState| DeletedFile {
            record,
            sequence: 1,
            parent: 5,
            parent_sequence: 5,
            name: name.to_string(),
            folder: "lost".to_string(),
            size,
            modified: 0,
            data: deleted::DeletedData::Extents(Vec::new()),
            state,
        };
        let mut view = DeletedView::default();
        view.show(Box::new(DeletedScan { files: vec![file(1, "small.txt", 10, DataState::Free), file(2, "big.bin", 5000, DataState::Reused), file(3, "photo.jpg", 300, DataState::PartlyReused)], ..Default::default() }));
        let names: Vec<&str> = (0..3).filter_map(|r| view.file_at(r)).map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["big.bin", "photo.jpg", "small.txt"]);
        view.filter = "PHOTO".to_string();
        view.refilter();
        assert_eq!(view.shown, [2]);
        assert!(!tickable(&view.result.as_deref().unwrap().files[1]), "clusters in use again hold other files");
    }
}
