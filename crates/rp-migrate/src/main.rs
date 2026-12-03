//! VPX 10.9 Table Migrator: lists Popper's VPX 10.8 tables and copies or
//! moves the chosen ones, with every companion file, into the VPX 10.9
//! folder-per-table layout.

#![cfg_attr(not(test), windows_subsystem = "windows")]

mod b2s;
mod exec;
mod pac;
mod plan;
mod popper;
mod scan;

use eframe::egui;
use exec::{Conflict, Mode, Msg, RunOpts};
use plan::{Options, Owner, Plan};
use popper::{Env, Game};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;

fn main() -> eframe::Result<()> {
    // `vpx-migrate --report <file>`: write every table's plan to a text file
    // (no GUI, nothing changed).
    let args: Vec<String> = std::env::args().collect();
    // `vpx-migrate --convert-pac <folder> [<DmdDevice.ini>]`: write
    // pin2dmd.pal/.vni next to the .pac in a colorization folder.
    if args.get(1).map(String::as_str) == Some("--convert-pac") {
        let dir = PathBuf::from(args.get(2).cloned().unwrap_or_default());
        let ini = args.get(3).map(PathBuf::from).unwrap_or_else(|| PathBuf::from(r"C:\vPinball\VisualPinball\VPinMAME\DmdDevice.ini"));
        let msg = match pac::key_from_dmddevice(&ini) {
            None => format!("no vni.key in {}", ini.display()),
            Some(key) => match pac::convert_folder(&dir, &key) {
                Ok(pac::FolderOutcome::Converted { pac, vni }) => format!("converted {pac} -> pin2dmd.pal{}", if vni { " + pin2dmd.vni" } else { "" }),
                Ok(pac::FolderOutcome::HasPal) => "the folder already has a .pal; nothing done".into(),
                Ok(pac::FolderOutcome::NoPac) => "no .pac in the folder".into(),
                Err(e) => format!("error: {e:#}"),
            },
        };
        let backups = PathBuf::from(popper::DEFAULT_BACKUPS);
        let _ = std::fs::create_dir_all(&backups);
        let _ = std::fs::write(backups.join("vpx-migrate-convert.log"), format!("{}: {msg}", dir.display()));
        return Ok(());
    }
    if args.get(1).map(String::as_str) == Some("--report") {
        let out = args
            .get(2)
            .cloned()
            .unwrap_or_else(|| "vpx-migrate-report.txt".into());
        let db = args
            .get(3)
            .cloned()
            .unwrap_or_else(|| popper::DEFAULT_DB.into());
        let text = match report(&db) {
            Ok(t) => t,
            Err(e) => format!("error: {e:#}"),
        };
        let _ = std::fs::write(out, text);
        return Ok(());
    }
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1400.0, 860.0])
            .with_title("VPX 10.9 Table Migrator"),
        ..Default::default()
    };
    eframe::run_native(
        "VPX 10.9 Table Migrator",
        opts,
        Box::new(|_cc| Ok(Box::new(App::new()))),
    )
}

fn report(db: &str) -> anyhow::Result<String> {
    let (env, games) = popper::load(std::path::Path::new(db))?;
    let opts = Options {
        bundle_pinmame: true,
        medias: true,
    };
    let mut out = format!(
        "{env:#?}

"
    );
    for g in &games {
        let p = plan::build(&env, g, &opts);
        out += &format!(
            "{} (GameID {}) roms={:?} exists={} {}
",
            g.display,
            g.id,
            p.roms,
            p.exists,
            human(p.bytes(true))
        );
        for i in &p.items {
            let to = i
                .dst
                .strip_prefix(&p.dst_dir)
                .map(|r| r.display().to_string())
                .unwrap_or_default();
            out += &format!(
                "    [{}] {} -> {} ({})
",
                i.kind.label(),
                i.src.display(),
                to,
                human(i.bytes)
            );
        }
        for w in &p.warnings {
            out += &format!(
                "    ! {w}
"
            );
        }
    }
    Ok(out)
}

fn human(b: u64) -> String {
    const U: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut v = b as f64;
    let mut i = 0;
    while v >= 1024.0 && i < U.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    if i == 0 {
        format!("{b} B")
    } else {
        format!("{v:.1} {}", U[i])
    }
}

type ScanResult = Result<(Env, Vec<Plan>), String>;

struct App {
    db_path: String,
    /// The 10.9 tables folder; empty until Popper's 10.9 emulator fills it in.
    dst_tables: String,
    env: Option<Env>,
    plans: Vec<Plan>,
    load_error: Option<String>,
    scan_rx: Option<Receiver<ScanResult>>,

    filter: String,
    selected: HashSet<i64>,
    focused: Option<i64>,

    mode: Mode,
    conflict: Conflict,
    popper: bool,
    info: bool,
    b2s_fix: bool,
    convert_pac: bool,
    bundle_pinmame: bool,
    medias: bool,

    run_rx: Option<Receiver<Msg>>,
    cancel: Arc<AtomicBool>,
    log: Vec<String>,
    progress: (u64, u64, String),
    results: HashMap<i64, bool>,
    last_log: Option<PathBuf>,
    confirm: Option<RunOpts>,
}

impl App {
    fn new() -> Self {
        let mut a = App {
            db_path: popper::DEFAULT_DB.to_string(),
            dst_tables: String::new(),
            env: None,
            plans: Vec::new(),
            load_error: None,
            scan_rx: None,
            filter: String::new(),
            selected: HashSet::new(),
            focused: None,
            mode: Mode::Copy,
            conflict: Conflict::Skip,
            popper: false,
            info: true,
            b2s_fix: true,
            convert_pac: true,
            bundle_pinmame: true,
            medias: true,
            run_rx: None,
            cancel: Arc::new(AtomicBool::new(false)),
            log: Vec::new(),
            progress: (0, 0, String::new()),
            results: HashMap::new(),
            last_log: None,
            confirm: None,
        };
        a.rescan();
        a
    }

    fn plan_opts(&self) -> Options {
        Options {
            bundle_pinmame: self.bundle_pinmame,
            medias: self.medias,
        }
    }

    fn rescan(&mut self) {
        let db = PathBuf::from(self.db_path.trim());
        let dst = self.dst_tables.trim().to_string();
        let opts = self.plan_opts();
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let res = popper::load(&db).map_err(|e| format!("{e:#}")).map(
                |(mut env, games): (Env, Vec<Game>)| {
                    if !dst.is_empty() {
                        env.dst_tables = PathBuf::from(dst);
                    }
                    let plans = games.iter().map(|g| plan::build(&env, g, &opts)).collect();
                    (env, plans)
                },
            );
            let _ = tx.send(res);
        });
        self.scan_rx = Some(rx);
    }

    fn busy(&self) -> bool {
        self.scan_rx.is_some() || self.run_rx.is_some()
    }

    fn start(&mut self, opts: RunOpts) {
        let Some(env) = self.env.clone() else { return };
        let plans: Vec<Plan> = self
            .plans
            .iter()
            .filter(|p| self.selected.contains(&p.game.id))
            .cloned()
            .collect();
        let (tx, rx) = channel();
        self.cancel = Arc::new(AtomicBool::new(false));
        let cancel = self.cancel.clone();
        self.log.clear();
        self.progress = (0, 0, String::new());
        self.last_log = None;
        std::thread::spawn(move || exec::run(env, plans, opts, tx, cancel));
        self.run_rx = Some(rx);
    }

    fn poll(&mut self) {
        if let Some(rx) = &self.scan_rx {
            if let Ok(res) = rx.try_recv() {
                self.scan_rx = None;
                match res {
                    Ok((env, plans)) => {
                        self.load_error = None;
                        let ids: HashSet<i64> = plans.iter().map(|p| p.game.id).collect();
                        self.selected.retain(|id| ids.contains(id));
                        if self.dst_tables.trim().is_empty() {
                            self.dst_tables = env.dst_tables.display().to_string();
                        }
                        if !self.dst_is_popper_folder_of(&env) {
                            self.popper = false;
                        }
                        self.env = Some(env);
                        self.plans = plans;
                    }
                    Err(e) => {
                        self.load_error = Some(e);
                        self.env = None;
                        self.plans.clear();
                    }
                }
            }
        }
        let mut finished = false;
        if let Some(rx) = &self.run_rx {
            while let Ok(m) = rx.try_recv() {
                match m {
                    Msg::Log(s) => self.log.push(s),
                    Msg::Progress {
                        done,
                        total,
                        current,
                    } => self.progress = (done, total, current),
                    Msg::TableDone { game_id, ok } => {
                        self.results.insert(game_id, ok);
                    }
                    Msg::Finished { log } => {
                        self.last_log = log;
                        finished = true;
                    }
                }
            }
        }
        if finished {
            self.run_rx = None;
            // Files and the DB changed: rebuild the list.
            self.rescan();
        }
    }

    fn visible(&self) -> Vec<usize> {
        let f = self.filter.to_lowercase();
        self.plans
            .iter()
            .enumerate()
            .filter(|(_, p)| {
                f.is_empty()
                    || p.game.display.to_lowercase().contains(&f)
                    || p.roms.iter().any(|r| r.to_lowercase().contains(&f))
                    || p.game
                        .manufacturer
                        .as_deref()
                        .unwrap_or("")
                        .to_lowercase()
                        .contains(&f)
            })
            .map(|(i, _)| i)
            .collect()
    }

    fn run_opts(&self, dry_run: bool) -> RunOpts {
        RunOpts {
            mode: self.mode,
            conflict: self.conflict,
            popper: self.popper,
            info: self.info,
            b2s_fix: self.b2s_fix,
            convert_pac: self.convert_pac,
            dry_run,
        }
    }

    /// Popper's GameFileName is relative to the 10.9 emulator's folder, so
    /// the Popper update only makes sense when tables go there.
    fn dst_is_popper_folder_of(&self, env: &Env) -> bool {
        let norm = |p: &std::path::Path| p.to_string_lossy().trim_end_matches(['\\', '/']).to_lowercase();
        norm(&env.dst_tables) == norm(&env.dst_emu_games)
    }

    fn top(&mut self, ui: &mut egui::Ui) {
        let busy = self.busy();
        let mut reload = false;
        // Path rows: label column, then a text box that fills the width
        // left of the Browse button.
        let label_w = 160.0;
        let browse_w = 80.0;
        ui.horizontal(|ui| {
            ui.add_sized([label_w, 20.0], egui::Label::new("Popper DB:"));
            let w = (ui.available_width() - browse_w - 8.0).max(200.0);
            ui.add_sized([w, 20.0], egui::TextEdit::singleline(&mut self.db_path));
            if ui.add_enabled(!busy, egui::Button::new("Browse...")).clicked() {
                if let Some(f) = rfd::FileDialog::new()
                    .add_filter("Popper database", &["db"])
                    .set_directory(
                        PathBuf::from(self.db_path.trim())
                            .parent()
                            .unwrap_or(std::path::Path::new("C:\\")),
                    )
                    .pick_file()
                {
                    self.db_path = f.display().to_string();
                    reload = true;
                }
            }
        });
        ui.horizontal(|ui| {
            ui.add_sized([label_w, 20.0], egui::Label::new("VPX 10.9 tables folder:"));
            let w = (ui.available_width() - browse_w - 8.0).max(200.0);
            let r = ui.add_sized([w, 20.0], egui::TextEdit::singleline(&mut self.dst_tables));
            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                reload = true;
            }
            if ui.add_enabled(!busy, egui::Button::new("Browse...")).clicked() {
                let mut d = rfd::FileDialog::new();
                if std::path::Path::new(self.dst_tables.trim()).is_dir() {
                    d = d.set_directory(self.dst_tables.trim());
                }
                if let Some(f) = d.pick_folder() {
                    self.dst_tables = f.display().to_string();
                    reload = true;
                }
            }
        });
        ui.horizontal(|ui| {
            if ui.add_enabled(!busy, egui::Button::new("Reload")).clicked() {
                reload = true;
            }
            if let Some(env) = &self.env {
                ui.label(format!(
                    "From Popper's \"Visual Pinball X\" (EMUID {}): {}",
                    env.src_emu,
                    env.src_tables.display()
                ));
            }
            if self.scan_rx.is_some() {
                ui.spinner();
                ui.label("Reading tables...");
            }
        });
        if reload && !busy {
            self.rescan();
        }
        if let Some(e) = &self.load_error {
            ui.colored_label(egui::Color32::LIGHT_RED, e);
        }
    }

    fn table_list(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label("Filter:");
            ui.text_edit_singleline(&mut self.filter);
        });
        let vis = self.visible();
        ui.horizontal(|ui| {
            if ui.button("Select shown").clicked() {
                for &i in &vis {
                    self.selected.insert(self.plans[i].game.id);
                }
            }
            if ui.button("Select shown not in 10.9").clicked() {
                for &i in &vis {
                    if !self.plans[i].exists {
                        self.selected.insert(self.plans[i].game.id);
                    }
                }
            }
            if ui.button("Clear").clicked() {
                self.selected.clear();
            }
            ui.label(format!(
                "{} of {} selected",
                self.selected.len(),
                self.plans.len()
            ));
        });
        ui.separator();
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                egui::Grid::new("tables")
                    .striped(true)
                    .num_columns(5)
                    .show(ui, |ui| {
                        ui.strong("");
                        ui.strong("Table");
                        ui.strong("ROM");
                        ui.strong("Size");
                        ui.strong("Status");
                        ui.end_row();
                        for &i in &vis {
                            let p = &self.plans[i];
                            let id = p.game.id;
                            let mut on = self.selected.contains(&id);
                            if ui.checkbox(&mut on, "").changed() {
                                if on {
                                    self.selected.insert(id);
                                } else {
                                    self.selected.remove(&id);
                                }
                            }
                            let focused = self.focused == Some(id);
                            if ui.selectable_label(focused, &p.game.display).clicked() {
                                self.focused = Some(id);
                            }
                            ui.label(p.roms.join(", "));
                            ui.label(human(p.bytes(self.popper)));
                            let (text, color) = match self.results.get(&id) {
                                Some(true) => ("done".to_string(), egui::Color32::LIGHT_GREEN),
                                Some(false) => ("failed".to_string(), egui::Color32::LIGHT_RED),
                                None if p.exists => ("in 10.9".to_string(), egui::Color32::KHAKI),
                                None if !p.warnings.is_empty() => (
                                    format!("{} warning(s)", p.warnings.len()),
                                    egui::Color32::GOLD,
                                ),
                                None => ("ready".to_string(), ui.visuals().weak_text_color()),
                            };
                            ui.colored_label(color, text);
                            ui.end_row();
                        }
                    });
            });
    }

    fn details(&self, ui: &mut egui::Ui) {
        let Some(p) = self
            .focused
            .and_then(|id| self.plans.iter().find(|p| p.game.id == id))
        else {
            ui.label("Click a table to see what goes where.");
            return;
        };
        ui.heading(&p.game.display);
        ui.label(format!(
            "GameID {}  ->  {}  (folder \"{}\")",
            p.game.id,
            p.dst_dir.display(),
            p.folder_name
        ));
        if p.exists {
            ui.colored_label(
                egui::Color32::KHAKI,
                "The 10.9 folder already exists (see Conflicts).",
            );
        }
        for w in &p.warnings {
            ui.colored_label(egui::Color32::GOLD, format!("! {w}"));
        }
        ui.separator();
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                egui::Grid::new("items")
                    .striped(true)
                    .num_columns(5)
                    .show(ui, |ui| {
                        ui.strong("What");
                        ui.strong("From");
                        ui.strong("To (in the 10.9 folder)");
                        ui.strong("Size");
                        ui.strong("On move");
                        ui.end_row();
                        let row = |ui: &mut egui::Ui, i: &plan::Item, to: String, on_move: &str| {
                            ui.label(i.kind.label());
                            ui.label(i.src.display().to_string());
                            ui.label(to);
                            ui.label(if i.is_dir {
                                format!("{} ({} files)", human(i.bytes), i.files)
                            } else {
                                human(i.bytes)
                            });
                            ui.label(on_move);
                            ui.end_row();
                        };
                        for i in &p.items {
                            let to = i
                                .dst
                                .strip_prefix(&p.dst_dir)
                                .map(|r| r.display().to_string())
                                .unwrap_or_else(|_| i.dst.display().to_string());
                            row(
                                ui,
                                i,
                                to,
                                if i.owner == Owner::Table {
                                    "recycled"
                                } else {
                                    "kept (shared)"
                                },
                            );
                        }
                        if self.popper {
                            for i in &p.popper_media {
                                row(
                                    ui,
                                    i,
                                    i.dst.display().to_string(),
                                    if self.mode == Mode::Move {
                                        "recycled"
                                    } else {
                                        "kept"
                                    },
                                );
                            }
                        }
                    });
                if self.info {
                    ui.add_space(8.0);
                    ui.label(format!(
                        "{}:",
                        p.info_path
                            .file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                    ));
                    ui.code(
                        serde_json::to_string_pretty(&plan::info_json(&p.game)).unwrap_or_default(),
                    );
                }
            });
    }

    fn bottom(&mut self, ui: &mut egui::Ui) {
        let busy = self.busy();
        ui.add_enabled_ui(!busy, |ui| {
            ui.horizontal(|ui| {
                ui.label("Action:");
                let before = self.mode;
                ui.radio_value(&mut self.mode, Mode::Copy, "Copy");
                ui.radio_value(&mut self.mode, Mode::Move, "Move (copy, verify, then recycle the 10.8 table files)");
                if self.mode != before {
                    self.popper = self.mode == Mode::Move;
                }
                ui.separator();
                ui.label("If the 10.9 folder exists:");
                ui.radio_value(&mut self.conflict, Conflict::Skip, "skip the table");
                ui.radio_value(&mut self.conflict, Conflict::Merge, "add missing files");
                ui.radio_value(&mut self.conflict, Conflict::Overwrite, "overwrite");
            });
            ui.horizontal(|ui| {
                let label = if self.mode == Mode::Move {
                    "Repoint the Popper game to 10.9 (keeps stats and playlists; DB backed up first)"
                } else {
                    "Also add the game to Popper's 10.9 emulator (DB backed up first)"
                };
                let popper_ok = self.env.as_ref().map(|e| self.dst_is_popper_folder_of(e)).unwrap_or(false);
                if !popper_ok {
                    self.popper = false;
                }
                ui.add_enabled(popper_ok, egui::Checkbox::new(&mut self.popper, label))
                    .on_disabled_hover_text("Only when the 10.9 tables folder is the one Popper's 10.9 emulator uses");
                ui.checkbox(&mut self.info, "Write .info (title, maker, year, rating, tags, play stats)");
                ui.checkbox(&mut self.convert_pac, "Convert .pac colorization")
                    .on_hover_text("10.9 can't read PIN2DMD .pac files. Decodes them with the vni.key in your DmdDevice.ini into pin2dmd.pal/.vni in the 10.9 copy (the .pac is kept).");
                ui.checkbox(&mut self.b2s_fix, "B2S FullDMD fix")
                    .on_hover_text("For a backglass with FullDMD art: [ScoreView] Priority.B2S = 1 in the table .ini, and the DMD position from DmdDevice.ini (scaled to the art) in the .directb2s. Only the 10.9 copies are changed.");
                let (b, m) = (self.bundle_pinmame, self.medias);
                ui.checkbox(&mut self.bundle_pinmame, "Bundle ROM/NVRAM/cfg in pinmame\\");
                ui.checkbox(&mut self.medias, "Copy Popper media to medias\\");
                if (b, m) != (self.bundle_pinmame, self.medias) {
                    self.rescan();
                }
            });
            if self.mode == Mode::Move && !self.popper {
                ui.colored_label(egui::Color32::GOLD, "Moving without repointing leaves Popper's 10.8 entries pointing at missing files.");
            }
        });
        ui.horizontal(|ui| {
            let n = self.selected.len();
            let can = !busy && n > 0 && self.env.is_some();
            if ui
                .add_enabled(can, egui::Button::new("Dry run (log only)"))
                .clicked()
            {
                self.start(self.run_opts(true));
            }
            let verb = if self.mode == Mode::Move {
                "Move"
            } else {
                "Copy"
            };
            if ui
                .add_enabled(can, egui::Button::new(format!("{verb} {n} table(s)")))
                .clicked()
            {
                self.confirm = Some(self.run_opts(false));
            }
            if self.run_rx.is_some() && ui.button("Cancel").clicked() {
                self.cancel.store(true, Ordering::Relaxed);
            }
            let (done, total, cur) = &self.progress;
            if *total > 0 {
                let f = *done as f32 / *total as f32;
                ui.add(egui::ProgressBar::new(f).desired_width(300.0).text(format!(
                    "{} / {}",
                    human(*done),
                    human(*total)
                )));
                if self.run_rx.is_some() {
                    ui.label(egui::RichText::new(cur).small());
                }
            }
            if let Some(l) = &self.last_log {
                ui.label(format!("Log: {}", l.display()));
            }
        });
        egui::ScrollArea::vertical()
            .max_height(180.0)
            .auto_shrink([false, false])
            .stick_to_bottom(true)
            .show(ui, |ui| {
                for l in &self.log {
                    ui.monospace(l);
                }
            });
    }

    fn confirm_window(&mut self, ctx: &egui::Context) {
        let Some(opts) = self.confirm.clone() else {
            return;
        };
        let n = self.selected.len();
        let mut go = false;
        let mut close = false;
        egui::Window::new("Confirm").collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
            match opts.mode {
                Mode::Move => {
                    ui.label(format!("Move {n} table(s) to VPX 10.9?"));
                    ui.label("Each file is copied and checked byte for byte. Only then do the table's own 10.8 files");
                    ui.label("(.vpx and same-name companions) go to the Recycle Bin. ROMs, NVRAM, PUP packs,");
                    ui.label("music and DMD folders are copied and left in place.");
                }
                Mode::Copy => {
                    ui.label(format!("Copy {n} table(s) to VPX 10.9? Nothing in the 10.8 install is changed."));
                }
            }
            if opts.popper {
                ui.label("The live Popper DB is backed up (VACUUM INTO) before it is changed.");
            }
            ui.horizontal(|ui| {
                if ui.button("Go").clicked() {
                    go = true;
                }
                if ui.button("Cancel").clicked() {
                    close = true;
                }
            });
        });
        if go {
            self.confirm = None;
            self.start(opts);
        } else if close {
            self.confirm = None;
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.poll();
        let ctx = ui.ctx().clone();
        if self.busy() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        egui::Panel::top("top").show(ui, |ui| self.top(ui));
        egui::Panel::bottom("bottom")
            .resizable(true)
            .show(ui, |ui| self.bottom(ui));
        egui::Panel::left("list")
            .resizable(true)
            .default_size(720.0)
            .show(ui, |ui| self.table_list(ui));
        egui::CentralPanel::default().show(ui, |ui| self.details(ui));
        self.confirm_window(&ctx);
    }
}
