//! A game session: launching, what is drawn while the game loads, runs and
//! closes, the exit button, and coming back to the menu.

use super::*;
use crate::render::face_player;

impl App {
    /// One tick while a game is loading, running or closing: follow the
    /// worker, watch the exit button, and redraw when it's time.
    pub(crate) fn frame_playing(&mut self, el: &ActiveEventLoop) -> Result<()> {
        self.game_audio.tick(None, |_| None);
        use rp_launch::Phase;
        let Some(p) = self.playing.as_mut() else { return Ok(()) };
        match p.rx.try_recv() {
            Ok(result) => {
                // After a game that ran (or was closed by the player) the menu
                // takes the focus back; if nothing ever started, whatever the
                // player switched to meanwhile keeps it.
                let ran = p.ctl.stop_requested() || matches!(result, Ok(rp_launch::Outcome::Finished { .. }));
                let failed = !p.ctl.stop_requested() && !matches!(result, Ok(rp_launch::Outcome::Finished { .. }));
                // Not when the player closed it: they meant to.
                let quick = !p.ctl.stop_requested() && matches!(result, Ok(rp_launch::Outcome::Finished { secs }) if secs < QUICK_EXIT_SECS);
                let (index, launched_at) = (p.index, std::mem::take(&mut p.launched_at));
                match result {
                    Ok(outcome) => log::info!("Back from game ({outcome:?})"),
                    Err(e) => log::error!("Launch failed: {e:#}"),
                }
                self.return_from_game(el, ran);
                // A VPX 10.9 table that didn't start, or stopped soon after: its log may say why.
                // A table that ran a little while only for a script error (it may have been quit on purpose).
                let reason = (failed || quick).then(|| self.vpx_failure(index, &launched_at, !failed)).flatten();
                match reason {
                    Some(why) => self.table_problem(index, failed, why),
                    None if failed => self.launch_failed(index),
                    None => {}
                }
                return Ok(());
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                log::error!("The game thread ended without a result");
                let (index, closing) = (p.index, p.ctl.stop_requested());
                self.return_from_game(el, true);
                if !closing {
                    self.launch_failed(index);
                }
                return Ok(());
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
        }
        let mut phase = p.ctl.phase();
        // The emulator's process shows up long before the table does. Until
        // a window of the game covers one of our screens, this is still
        // "Launching": the other screens keep their media. (Other programs'
        // windows don't count: VPin Studio's overlay, say, takes the focus for
        // a moment at every launch.)
        if phase == Phase::Playing && !p.game_up {
            let seen = *p.process_since.get_or_insert_with(Instant::now);
            let rects: Vec<(i32, i32, i32, i32)> = self.screens.iter().map(|s| (s.x, s.y, s.width, s.height)).collect();
            let (fg, pid) = win::foreground_of(&rects);
            let pids = p.ctl.game_pids();
            let game_window = fg == win::Foreground::Other && (pids.is_empty() || pids.contains(&pid));
            if game_window || seen.elapsed() >= GAME_UP_TIMEOUT {
                log::info!("Game on screen after {:.1}s", p.since.elapsed().as_secs_f32());
                p.game_up = true;
            } else {
                phase = Phase::Launching;
            }
        }
        // The playfield keeps saying "Launching" until the game's window
        // covers the playfield itself. While a table loads, its backglass or
        // DMD window (B2S, PinMAME, FlexDMD; often inside the emulator's own
        // process) can fill the backglass or DMD screen and take the focus
        // well before the table is drawn.
        if phase == Phase::Playing && !p.table_up {
            let seen = p.process_since.unwrap_or(p.since);
            let pf = self.screens.iter().find(|s| s.slot == Slot::PlayField).map(|s| (s.x, s.y, s.width, s.height));
            let pids = p.ctl.game_pids();
            let table_window = pf.and_then(win::foreground_covering).filter(|(pid, _)| pids.is_empty() || pids.contains(pid));
            if let Some((_, window)) = &table_window {
                log::info!("Table on the playfield after {:.1}s ({window})", p.since.elapsed().as_secs_f32());
                p.table_up = true;
            } else if seen.elapsed() >= TABLE_UP_TIMEOUT {
                log::info!("Table counted as on the playfield after {:.1}s (no game window seen there)", p.since.elapsed().as_secs_f32());
                p.table_up = true;
            }
        }
        let launching = phase == Phase::Launching || (phase == Phase::Playing && !p.table_up);
        let state = match phase {
            Phase::Exiting => remote::EXITING,
            _ if launching => remote::LAUNCHING,
            _ => remote::PLAYING,
        };
        let (index, since) = (p.index, p.since);
        self.publish_remote(state, Some(index), Some(since), None);
        // A restart or shutdown from the phone doesn't wait forever on a game
        // that won't close: its processes are ended (as a second Exit press
        // would), and a while later the cabinet goes down anyway.
        let Some(p) = self.playing.as_mut() else { return Ok(()) };
        if let Some((flag, at)) = self.pending_power {
            if at.elapsed() >= POWER_WAIT && !p.ctl.force_requested() {
                log::warn!("The game didn't close in time: force-closing it before {flag}");
                p.ctl.request_force();
            } else if at.elapsed() >= POWER_WAIT + POWER_FORCE_WAIT {
                log::warn!("The game still hasn't closed: {flag} anyway");
                self.pending_power = None;
                let _ = self.power_off(el, flag);
                return Ok(());
            }
        }
        let Some(p) = self.playing.as_mut() else { return Ok(()) };
        if let Some(g) = self.gfx.as_mut() {
            // Popper's "Exit Emulators" button closes the game, whichever
            // window has the focus (ignored for a moment after Start).
            let pressed = g.joysticks.exit_pressed(&self.bindings);
            if pressed && p.since.elapsed() >= Duration::from_secs(1) {
                match p.stop_pressed {
                    None if !p.ctl.stop_requested() => {
                        log::info!("Exit button pressed: closing the game");
                        p.ctl.request_stop();
                        p.stop_pressed = Some(Instant::now());
                    }
                    // Pressed again (a moment later, so not a bounce): the
                    // table is stuck, end it now.
                    Some(t) if !p.ctl.force_requested() && t.elapsed() >= FORCE_AFTER => {
                        log::info!("Exit button pressed again: force-closing the game");
                        p.ctl.request_force();
                    }
                    _ => {}
                }
            }
        }
        if phase == Phase::Exiting && p.exiting_since.is_none() {
            p.exiting_since = Some(Instant::now());
        }
        let t = p.exiting_since.unwrap_or(p.since).elapsed().as_secs_f32();
        let want_paused = phase == Phase::Playing;
        if want_paused != p.others_paused {
            p.others_paused = want_paused;
            if let Some(g) = self.gfx.as_mut() {
                let keep = self.lib.items[p.index].keep_displays();
                for o in g.outs.iter().filter(|o| !keep.contains(&(o.screen.slot as u32))) {
                    let _ = o.player.set_pause(want_paused);
                }
                // The game is up: hand it the video memory the wheel logos use
                // (all but this game's, which the Exiting screen shows).
                if want_paused && !p.logos_released {
                    p.logos_released = true;
                    g.release_logos(Some(p.index));
                }
            }
        }
        // Behind the table, look now and then whether the game's own windows
        // cover the screens it keeps (then those needn't be drawn either).
        let behind_table = phase == Phase::Playing && p.table_up;
        let any_kept = p.kept_video.contains(&true);
        if behind_table && any_kept && p.hidden_checked.is_none_or(|at| at.elapsed() >= HIDDEN_CHECK_EVERY) {
            p.hidden_checked = Some(Instant::now());
            if let Some(g) = self.gfx.as_ref() {
                let pids = p.ctl.game_pids();
                for (i, o) in g.outs.iter().enumerate() {
                    if !p.kept_video[i] {
                        continue;
                    }
                    let s = &o.screen;
                    let hidden = win::covered_by(hwnd_of(&o.window), &pids, (s.x, s.y, s.width, s.height));
                    if hidden != p.hidden[i] {
                        log::info!("{:?}: {} the game's window", s.slot, if hidden { "hidden behind" } else { "no longer hidden behind" });
                        p.hidden[i] = hidden;
                    }
                }
            }
        }
        let shown = (phase, launching);
        let changed = p.drawn != Some(shown);
        let which = screens_to_draw(behind_table, changed, &p.kept_video, &p.hidden);
        // Animate while the table loads or closes, and while a screen the
        // emulator keeps is playing video; otherwise barely tick behind the game.
        let render_every = match phase {
            Phase::Playing if behind_table && which.is_empty() => Duration::from_secs(1),
            Phase::Playing if !any_kept => Duration::from_secs(1),
            _ => Duration::from_millis(33),
        };
        el.set_control_flow(ControlFlow::WaitUntil(Instant::now() + render_every.min(PLAY_POLL)));
        if which.is_empty() || p.last_render.is_some_and(|at| at.elapsed() + Duration::from_millis(5) < render_every) {
            if let Some(g) = self.gfx.as_mut() {
                for o in g.outs.iter_mut() {
                    o.pump_events();
                }
            }
            return Ok(());
        }
        p.last_render = Some(Instant::now());
        p.drawn = Some(shown);
        let index = p.index;
        self.render_launching(index, phase, launching, t, &which, changed)
    }


    /// Shows the launch screen and runs the selected game's emulator scripts
    /// on a worker thread.
    pub(crate) fn launch(&mut self, index: usize) {
        if self.playing.is_none() {
            // A trial's own view that couldn't be put back when it closed.
            crate::fit::end_trial(&crate::exe_dir().join("backups"));
            crate::tableopts::settle(&crate::exe_dir().join("backups"));
        }
        self.start_game(index);
    }

    /// `launch`, with the table's settings file as it is (a trial's, maybe).
    fn start_game(&mut self, index: usize) {
        if self.playing.is_some() {
            return;
        }
        // The phone's Restart Table is over, whichever table starts.
        self.restart_table = None;
        let item = &self.lib.items[index];
        let Kind::Game { game, emu } = &item.kind else { return };
        // RP_NO_LAUNCH=1: log instead of starting a table (for automated tests).
        if std::env::var_os("RP_NO_LAUNCH").is_some() {
            log::info!("(RP_NO_LAUNCH) would launch {}", item.title);
            return;
        }
        let Some(g) = self.gfx.as_mut() else { return };
        // Keys held now are the game's from here on.
        self.key_repeat.clear();
        // The table's own DOF needs the hardware: end ours (as Popper does).
        let dof_done = self.dof.suspend_for_game();
        let job = rp_launch::LaunchJob { popper_dir: self.popper_dir.clone(), emulator: (**emu).clone(), game: (**game).clone(), ignore: self.ignore_processes.clone() };
        // Make sure every screen shows this game's media while it loads.
        if g.shown != index {
            g.shown = index;
            for o in g.outs.iter_mut() {
                o.slide = None;
                o.show(item.media(o.screen.slot).as_deref());
            }
        }
        let kept_video: Vec<bool> = g.outs.iter().map(|o| emu.keep_displays.contains(&(o.screen.slot as u32)) && item.media(o.screen.slot).is_some_and(|m| is_video(&m))).collect();
        let hidden = vec![false; kept_video.len()];
        g.joysticks.arm_exit(&self.bindings);
        // Logos still being loaded would only pile up while the game runs.
        g.logos = assets::idle();
        let (tx, rx) = std::sync::mpsc::channel();
        let ctl = Arc::new(rp_launch::Control::default());
        let worker_ctl = ctl.clone();
        let stats = self.stats.clone();
        let game_id = game.id;
        let waker = self.waker.clone();
        let spawned = std::thread::Builder::new().name("game".into()).spawn(move || {
            // Our DOF session must be over before the table opens its own
            // (it may still be starting up: Init takes a second or two).
            if let Some(done) = dof_done {
                if done.recv_timeout(dof::FINISH_WAIT).is_err() {
                    log::warn!("DOF: the menu's session didn't end in time; starting the game anyway");
                }
            }
            // Popper's scripts tell VPin Studio themselves; VPX 10.9's own tables have none.
            let studio_table = (game_id < 0).then(|| studio::Table {
                path: job.game.file_name.clone(),
                emu_dir: job.emulator.launch_dir.as_ref().map(|d| d.display().to_string()).unwrap_or_default(),
            });
            if let Some(t) = &studio_table {
                studio::started(t.clone());
            }
            let result = job.run(&worker_ctl);
            if let Some(t) = studio_table {
                studio::ended(t);
            }
            match &result {
                // VPX 10.9 keeps its own play statistics (in the table's .info).
                Ok(rp_launch::Outcome::Finished { .. }) if game_id < 0 => {}
                Ok(rp_launch::Outcome::Finished { secs }) if *secs >= MIN_PLAY_SECS => {
                    let recorded = stats.lock().map_err(|_| anyhow!("stats lock poisoned")).and_then(|mut s| s.record_play(game_id, *secs));
                    match recorded {
                        Ok(()) => log::info!("Recorded play of game {game_id} ({secs}s)"),
                        Err(e) => log::warn!("Couldn't record play stats: {e:#}"),
                    }
                }
                Ok(rp_launch::Outcome::Finished { secs }) => log::info!("Not counting a {secs}s play of game {game_id}"),
                _ => {}
            }
            let _ = tx.send(result);
            // Back to the menu now, not at its next look.
            waker.wake();
        });
        if let Err(e) = spawned {
            // Nothing is running: undo what was set up for the game.
            log::error!("Couldn't start the game thread: {e}");
            self.dof.suspend(false);
            if let Some(g) = self.gfx.as_mut() {
                g.load_logos(&self.lib.items);
            }
            self.launch_failed(index);
            return;
        }
        // The launch screen covers the playfield video: stop decoding it so
        // the table loads faster (its audio keeps playing).
        if let Some(pf) = self.gfx.as_ref().map(|g| &g.outs[0]).filter(|o| !emu.keep_displays.contains(&(o.screen.slot as u32))) {
            if pf.player.command_async(&["set", "vid", "no"]).is_ok() {
                pf.vid_off.set(true);
            }
        }
        // Behind the table the loop keeps its own slow beat.
        self.waker.wake_on_frames(false);
        // The last table's problem is old news now.
        self.problem = None;
        self.playing = Some(Playing {
            rx,
            ctl,
            index,
            since: Instant::now(),
            launched_at: jiff::ZonedDateTime::now().strftime("%Y-%m-%d %H:%M:%S").to_string(),
            process_since: None,
            game_up: false,
            table_up: false,
            exiting_since: None,
            others_paused: false,
            kept_video,
            hidden,
            hidden_checked: None,
            logos_released: false,
            last_render: None,
            stop_pressed: None,
            drawn: None,
        });
    }

    /// Restarts (`/r`) or shuts down (`/s`) the cabinet and exits, or, if
    /// Windows wouldn't take the request, says so on the wheel and stays.
    pub(crate) fn power_off(&mut self, el: &ActiveEventLoop, flag: &str) -> Result<(), String> {
        // Popper's close script runs before Windows starts closing programs
        // (and only once: not again as the menu exits).
        let close = std::mem::take(&mut self.lib.global_scripts.1);
        rp_launch::run_global_script(&self.popper_dir, "close", &close, Some(crate::CLOSE_SCRIPT_LIMIT));
        match power(flag) {
            Ok(()) => {
                el.exit();
                Ok(())
            }
            Err(e) => {
                log::error!("{e:#}");
                let what = if flag == "/r" { "Couldn't restart the cabinet" } else { "Couldn't shut down the cabinet" };
                self.notice = Some((what.into(), Instant::now()));
                Err(what.into())
            }
        }
    }

    /// The phone remote's Table Buttons: presses `button` in the running
    /// table, if it's the window in front.
    pub(crate) fn press_table_button(&mut self, button: crate::tablekeys::TableButton) -> Result<(), String> {
        let key = self.table_key(button)?;
        log::info!("Phone remote: {} ({key:?})", button.label());
        crate::tablekeys::press(key, button.hold_ms());
        Ok(())
    }

    /// The phone remote's Flipper, ROM Volume and ROM Service Menu buttons: puts `button`'s key down in the
    /// running table (`Press`), keeps it down (`Refresh`, sent every moment
    /// while the finger stays on it) or lets it up (`Release`). A refresh
    /// for a flipper the cabinet already let go is refused, so a late one
    /// never flips it again: the page lets go too.
    pub(crate) fn hold_table_button(&mut self, button: crate::tablekeys::TableButton, op: crate::remote::HoldOp) -> Result<(), String> {
        use crate::remote::HoldOp;
        let now = Instant::now();
        if let Some(h) = self.remote_holds.iter_mut().find(|h| h.button == button) {
            match op {
                // Its key-up was refused and is being retried: the key is
                // still down, so a new press just keeps it.
                HoldOp::Refresh if h.letting_go.is_some() => return Err(format!("{} was let go", button.label())),
                HoldOp::Press | HoldOp::Refresh => {
                    h.at = now;
                    h.letting_go = None;
                }
                HoldOp::Release => {
                    log::info!("Phone remote: {} up", button.label());
                    if crate::tablekeys::send(h.key, true) {
                        self.remote_holds.retain(|h| h.button != button);
                    } else {
                        h.letting_go = Some(now);
                    }
                }
            }
            return Ok(());
        }
        match op {
            HoldOp::Release => return Ok(()),
            HoldOp::Refresh => return Err(format!("{} was let go", button.label())),
            HoldOp::Press => {}
        }
        let key = self.table_key(button)?;
        log::info!("Phone remote: {} down ({key:?})", button.label());
        if !crate::tablekeys::send(key, false) {
            return Err("Windows didn't take the key press".into());
        }
        self.remote_holds.push(PhoneHold { button, key, at: now, letting_go: None });
        Ok(())
    }

    /// Lets go of buttons the phone stopped holding (no word for a moment)
    /// or whose game has ended; all of them with `all`. A key-up Windows
    /// refuses (a UAC prompt in front, say) is tried again every tick for a
    /// while, so the key isn't left down.
    pub(crate) fn release_holds(&mut self, all: bool) {
        if self.remote_holds.is_empty() {
            return;
        }
        let game_gone = self.playing.as_ref().is_none_or(|p| p.exiting_since.is_some() || p.ctl.stop_requested());
        let now = Instant::now();
        self.remote_holds.retain_mut(|h| {
            if h.letting_go.is_none() {
                if !all && !game_gone && now.duration_since(h.at) < HOLD_TIMEOUT {
                    return true;
                }
                log::info!("Phone remote: letting go of {}", h.button.label());
                h.letting_go = Some(now);
            }
            if crate::tablekeys::send(h.key, true) {
                return false;
            }
            let since = h.letting_go.unwrap_or(now);
            if now.duration_since(since) >= RELEASE_RETRY_FOR {
                log::warn!("Phone remote: Windows kept refusing to let go of {}", h.button.label());
                return false;
            }
            true
        });
    }

    /// The key for Table Button `button`, if the table is up and its window
    /// is in front.
    fn table_key(&self, button: crate::tablekeys::TableButton) -> Result<crate::tablekeys::Key, String> {
        let Some(p) = self.playing.as_ref() else { return Err("No game is running".into()) };
        if !p.game_up || p.exiting_since.is_some() || p.ctl.stop_requested() {
            return Err("The table isn't up yet".into());
        }
        let rects: Vec<(i32, i32, i32, i32)> = self.screens.iter().map(|s| (s.x, s.y, s.width, s.height)).collect();
        let (fg, pid) = win::foreground_of(&rects);
        // Only into the game's own window (never another program's dialog).
        if fg != win::Foreground::Other || !p.ctl.game_pids().contains(&pid) {
            return Err("The table's window isn't in front".into());
        }
        // VPX 10.9's own tables use its key setup; others VPX's standard keys.
        let vpx_table = matches!(&self.lib.items[p.index].kind, Kind::Game { emu, .. } if emu.id == library::VPX_EMU_ID);
        let ini = self.source.vpx.as_ref().filter(|_| vpx_table).map(|v| &v.ini);
        button.key(ini)
    }

    /// The phone remote's Exit (Table Buttons): the cabinet's Exit button,
    /// so the table closes properly and saves its scores. Pressed again a
    /// few seconds later, as with the real button, a stuck table is ended.
    pub(crate) fn exit_game_from_remote(&mut self) -> Result<(), String> {
        let Some(p) = self.playing.as_mut() else { return Err("No game is running".into()) };
        match p.stop_pressed {
            None if !p.ctl.stop_requested() => {
                log::info!("Phone remote: Exit pressed, closing the game");
                p.ctl.request_stop();
                p.stop_pressed = Some(Instant::now());
            }
            Some(t) if !p.ctl.force_requested() && t.elapsed() >= crate::FORCE_AFTER => {
                log::info!("Phone remote: Exit pressed again, force-closing the game");
                p.ctl.request_force();
            }
            _ => {}
        }
        Ok(())
    }

    /// The phone remote's Restart Table (Playfield Size & Position): closes the running
    /// table as Exit does, and starts it again once the menu is back. With
    /// `smaller` it starts 10% smaller, for that run only. `other` names
    /// another table to start instead (the page's picker).
    pub(crate) fn restart_table_from_remote(&mut self, other: Option<&str>, smaller: bool) -> Result<(), String> {
        if self.pending_power.is_some() || self.exit_after_game {
            return Err("The cabinet is closing".into());
        }
        if self.aside.is_some() {
            return Err("A table is running".into());
        }
        let playing = self.playing.as_ref().ok_or("No game is running")?;
        let id = match other {
            None => self.lib.items[playing.index].game_id(),
            Some(table) => self.view.iter().map(|&i| &self.lib.items[i]).find(|it| it.table.as_ref().is_some_and(|t| crate::tableopts::number(&t.path) == table)).and_then(|it| it.game_id()),
        };
        let id = id.ok_or("That table isn't on the cabinet's wheel now")?;
        if smaller && self.fit_table(id).is_none() {
            return Err("Only VPX 10.8 and 10.9 tables can be fitted".into());
        }
        // Already closing: just start it again after.
        if self.playing.as_ref().is_some_and(|p| p.stop_pressed.is_none()) {
            self.exit_game_from_remote()?;
        }
        self.restart_table = Some((id, Instant::now(), smaller));
        Ok(())
    }

    /// Table `id`'s file, if its edges can be fitted.
    fn fit_table(&self, id: i64) -> Option<crate::tableopts::TableFile> {
        self.lib.items.iter().find(|it| it.game_id() == Some(id)).and_then(|it| it.table.clone())
    }

    /// Turns the wheel to the table the phone names by its number,
    /// leaving attract mode; returns which item it is.
    pub(crate) fn show_table(&mut self, table: &str) -> Result<usize, String> {
        if self.menu.is_some() {
            return Err("A menu is open on the cabinet. Close it first".into());
        }
        self.last_input = Instant::now();
        let shown = self.playlist;
        if self.attract_on {
            self.end_attract();
        }
        self.close_card();
        let find = |app: &Self| app.view.iter().position(|&i| app.lib.items[i].table.as_ref().is_some_and(|t| crate::tableopts::number(&t.path) == table));
        let mut pos = find(self);
        // Attract mode was showing another playlist, and the phone with it.
        let there = |i: &usize| self.lib.items[*i].table.as_ref().is_some_and(|t| crate::tableopts::number(&t.path) == table);
        if pos.is_none() && self.playlist != shown && self.lib.view(shown).iter().any(there) {
            self.open_playlist(shown);
            pos = find(self);
        }
        let (Some(pos), Some(g)) = (pos, self.gfx.as_mut()) else { return Err("That table isn't on the cabinet's wheel now".into()) };
        let steps = library::shortest_steps(g.wheel.selected(), pos, self.view.len());
        if steps != 0 {
            g.wheel.step(steps);
            self.sounds.play(sfx::Sfx::Move(steps.signum()));
        }
        Ok(self.view[pos])
    }

    /// The phone remote's Start Table: the one its page shows, 10% smaller
    /// for this run if so asked.
    pub(crate) fn start_table_from_remote(&mut self, table: &str, smaller: bool) -> Result<(), String> {
        if self.pending_power.is_some() || self.exit_after_game {
            return Err("The cabinet is closing".into());
        }
        if self.playing.is_some() || self.aside.is_some() {
            return Err("A table is running".into());
        }
        if smaller && self.reload.is_some() {
            return Err("The cabinet is reading its game list. Try again in a moment".into());
        }
        let index = self.show_table(table)?;
        if smaller {
            crate::tableopts::settle(&crate::exe_dir().join("backups"));
            self.start_smaller(index)?;
        } else {
            self.launch(index);
        }
        if self.playing.is_none() {
            return Err("The table didn't start".into());
        }
        self.sounds.play(sfx::Sfx::Launch);
        Ok(())
    }

    /// Starts table `index` 10% smaller, for this run only.
    fn start_smaller(&mut self, index: usize) -> Result<(), String> {
        let backups = crate::exe_dir().join("backups");
        let table = self.lib.items[index].table.clone().ok_or("Only VPX 10.8 and 10.9 tables can be fitted")?;
        let target = crate::fit::Target { title: self.lib.items[index].title.clone(), main_ini: table.main_ini(), table };
        crate::fit::start_trial(&backups, &target).inspect_err(|why| log::warn!("Playfield Size & Position: {}: {why}", target.table.path.display()))?;
        self.start_game(index);
        if self.playing.is_none() {
            crate::fit::end_trial(&backups);
        }
        Ok(())
    }

    /// Starts the table the phone asked to restart, once it has closed and
    /// the menu has settled (its library re-read, nothing else on screen).
    pub(crate) fn restart_table_when_closed(&mut self) {
        let Some((id, at, smaller)) = self.restart_table else { return };
        if at.elapsed() >= crate::RESTART_WITHIN || self.pending_power.is_some() || self.exit_after_game {
            log::warn!("Phone remote: the table took too long to close; not starting it again");
            self.restart_table = None;
        } else if self.playing.is_none() && self.reload.is_none() && self.aside.is_none() {
            self.restart_table = None;
            let Some(index) = self.lib.items.iter().position(|it| it.game_id() == Some(id)) else { return };
            // Another table than the one that closed: the wheel goes to it.
            if let Some(pos) = self.view.iter().position(|&i| i == index) {
                if let Some(g) = self.gfx.as_mut() {
                    let steps = library::shortest_steps(g.wheel.selected(), pos, self.view.len());
                    if steps != 0 {
                        g.wheel.step(steps);
                    }
                }
            }
            if !smaller {
                self.start_game(index);
            } else if let Err(why) = self.start_smaller(index) {
                self.problem = Some((why.clone(), Instant::now()));
                self.notice = Some((why, Instant::now()));
            }
        }
    }

    /// Why VPX 10.9 table `index` stopped, from `vpinball.log` since it was
    /// launched (`None` for other tables, or when it logged no error).
    fn vpx_failure(&self, index: usize, launched_at: &str, script_only: bool) -> Option<String> {
        let Kind::Game { emu, .. } = &self.lib.items.get(index)?.kind else { return None };
        let v = self.source.vpx.as_ref().filter(|_| emu.id == library::VPX_EMU_ID)?;
        let path = rp_config::vpx::log_path(v.ini_path.as_deref(), &v.root);
        let why = rp_config::vpx::log_failure(&rp_config::vpx::read_log_tail(&path)?, launched_at, script_only)?;
        log::warn!("VPX 10.9's log ({}) says: {why}", path.display());
        Some(why)
    }

    /// Says on the wheel (for longer than a plain notice) and on the phone
    /// remote why a VPX 10.9 table didn't start or stopped.
    fn table_problem(&mut self, index: usize, failed: bool, why: String) {
        let title = self.lib.items.get(index).map_or("the game", |it| it.title.as_str());
        let text = if failed { format!("Couldn't start {title}\n{why}") } else { format!("{title} stopped\n{why}") };
        let now = Instant::now();
        self.problem = Some((text.replacen('\n', ": ", 1), now));
        self.notice = Some((text, now));
    }

    /// Tells the player on the wheel that a game didn't start (instead of a
    /// silent return to the wheel).
    pub(crate) fn launch_failed(&mut self, index: usize) {
        let title = self.lib.items.get(index).map_or("the game", |it| it.title.as_str());
        self.notice = Some((format!("Couldn't start {title}"), Instant::now()));
    }

    /// Brings the menu back after a game: screens, video, logos and (when
    /// `take_focus`) the keyboard focus, even from another program.
    pub(crate) fn return_from_game(&mut self, el: &ActiveEventLoop, take_focus: bool) {
        self.playing = None;
        // A table started smaller for this run gets its own view back.
        crate::fit::end_trial(&crate::exe_dir().join("backups"));
        // Options saved from the phone while it ran stay saved.
        crate::tableopts::settle(&crate::exe_dir().join("backups"));
        // Flippers held from the phone go up with the game.
        self.release_holds(true);
        self.waker.wake_on_frames(true);
        // Play statistics recorded without a backup of Popper's database: say so once.
        if let Some(why) = self.stats.lock().ok().and_then(|mut s| s.take_warning()) {
            self.notice = Some((why, Instant::now()));
        }
        self.dof.suspend(false);
        self.dof_shown = None;
        el.set_control_flow(ControlFlow::Poll);
        let now = Instant::now();
        // Time in the game isn't idle time: attract mode waits its full delay again.
        self.last_input = now;
        if take_focus {
            self.reclaim_until = now + RECLAIM_AFTER_GAME;
        }
        // Our own statistics write changed the file; pick up anything else
        // that changed while the game ran, too.
        self.db_seen = self.source.stamp();
        self.db_dirty_since = None;
        self.last_db_check = now;
        // A re-read begun before the statistics were written would be stale.
        self.reload = None;
        self.start_reload();
        self.lib.forget_media();
        let Some(g) = self.gfx.as_mut() else { return };
        let item = &self.lib.items[g.shown];
        for o in g.outs.iter_mut() {
            o.slide = None;
            let _ = o.player.set_pause(false);
            let media = item.media(o.screen.slot);
            if o.vid_off.replace(false) {
                let _ = o.player.command_async(&["set", "vid", "auto"]);
                o.show(media.as_deref());
            } else {
                // Still open and paused behind the game: just carry on.
                o.resume(media.as_deref());
            }
        }
        g.load_logos(&self.lib.items);
        if take_focus {
            win::force_foreground(g.pf_hwnd);
        } else {
            win::request_foreground(g.pf_hwnd);
        }
        self.last_reclaim = now;
        // Buttons still held from the game (e.g. Exit) must not fire in the menu.
        g.joysticks.swallow_held(&self.bindings);
        self.key_repeat.clear();
        self.joy_blocked = false;
        g.last = now;
        // The phone remote asked for a restart or shutdown during the game,
        // or Windows asked the menu to close.
        if let Some((flag, _)) = self.pending_power.take() {
            let _ = self.power_off(el, flag);
        } else if self.exit_after_game {
            el.exit();
        }
    }

    /// One frame while a game is loading, running or closing: the launch /
    /// exit screen on the playfield and the game's media (or black) elsewhere.
    /// `launching` picks the playfield's text: "Launching" until the table
    /// is on the playfield, "Exiting" after. Only the screens in `which` (see
    /// [`screens_to_draw`]) are drawn; unless `all`, a screen with no new
    /// video frame since it was last drawn is skipped too.
    pub(crate) fn render_launching(&mut self, index: usize, phase: rp_launch::Phase, launching: bool, t: f32, which: &[usize], all: bool) -> Result<()> {
        let ui_rotation = self.ui_rotation();
        let Some(g) = self.gfx.as_mut() else { return Ok(()) };
        // This screen's swaps leave the swap interval as it was set last.
        g.vsync_on = None;
        let item = &self.lib.items[index];
        let keep = item.keep_displays();
        for o in g.outs.iter_mut() {
            o.pump_events();
        }
        let draw = |i: usize, o: &ScreenOut| {
            which.contains(&i) && (all || o.dirty.get() || o.drawn_at.get().elapsed() >= REDRAW_EVERY || o.player.has_new_frame())
        };
        // While loading and exiting every screen shows the game's media; while
        // the game runs, screens it doesn't keep go black behind it.
        // mpv draws first: femtovg leaves GL state that mpv's renderer trips on.
        let black = |o: &ScreenOut| phase == rp_launch::Phase::Playing && !keep.contains(&(o.screen.slot as u32));
        let mut blacks = Vec::new();
        for (i, o) in g.outs.iter().enumerate().skip(1) {
            if !draw(i, o) {
                continue;
            }
            if black(o) {
                blacks.push(i);
                continue;
            }
            g.context.make_current(&o.surface)?;
            video::reset_for_mpv(&g.gl);
            o.player.render(o.screen.width, o.screen.height);
            o.surface.swap_buffers(&g.context)?;
            o.dirty.set(false);
            o.drawn_at.set(Instant::now());
        }
        for &i in &blacks {
            let o = &g.outs[i];
            g.context.make_current(&o.surface)?;
            wheel::clear_black(&mut g.canvas, o.screen.width as u32, o.screen.height as u32);
            o.surface.swap_buffers(&g.context)?;
            o.drawn_at.set(Instant::now());
        }
        if !which.contains(&0) {
            return Ok(());
        }
        let pf = &g.outs[0];
        g.context.make_current(&pf.surface)?;
        let (w, h) = (pf.screen.width, pf.screen.height);
        g.canvas.set_size(w as u32, h as u32, 1.0);
        g.canvas.save();
        let (lw, lh) = face_player(&mut g.canvas, w, h, (pf.screen.rotation + ui_rotation).rem_euclid(360));
        // Once the table is on the playfield, the screen behind it already
        // reads "Exiting", so that's what shows the moment the table closes
        // (not a stale "Launching").
        let verb = if launching { "Launching" } else { "Exiting" };
        wheel::draw_launch(&mut g.canvas, lw, lh, &g.entries[index], verb, item.emu_name(), t, &g.fonts);
        g.canvas.restore();
        g.fonts.text.borrow_mut().end_frame(&mut g.canvas);
        g.canvas.flush();
        pf.surface.swap_buffers(&g.context)?;
        Ok(())
    }
}

/// Which screens one tick behind a game draws, by index (0 is the playfield).
/// Everything is drawn until the table covers the playfield, and once more
/// whenever what the playfield says changes (`changed`: the phase, or
/// "Launching" turning into "Exiting"), so the "Exiting" screen is up the
/// moment the table closes. In between, nothing behind the table changes
/// but the screens the emulator keeps that play video (`kept_video`): only
/// those are drawn, and not while a window of the game covers them (`hidden`).
pub(crate) fn screens_to_draw(behind_table: bool, changed: bool, kept_video: &[bool], hidden: &[bool]) -> Vec<usize> {
    if !behind_table || changed {
        return (0..kept_video.len()).collect();
    }
    // The playfield is under the table, whatever the emulator keeps.
    (1..kept_video.len()).filter(|&i| kept_video[i] && !hidden.get(i).copied().unwrap_or(false)).collect()
}

#[cfg(test)]
mod tests {
    use super::screens_to_draw;

    // Screens: playfield, backglass, DMD, FullDMD (kept, with video).
    const KEPT: [bool; 4] = [false, false, false, true];
    const SHOWN: [bool; 4] = [false; 4];

    #[test]
    fn every_screen_is_drawn_while_the_table_loads_or_closes() {
        assert_eq!(screens_to_draw(false, false, &KEPT, &SHOWN), vec![0, 1, 2, 3]);
        assert_eq!(screens_to_draw(false, true, &KEPT, &SHOWN), vec![0, 1, 2, 3]);
    }

    #[test]
    fn every_screen_is_drawn_once_when_the_table_comes_up() {
        assert_eq!(screens_to_draw(true, true, &KEPT, &SHOWN), vec![0, 1, 2, 3]);
    }

    #[test]
    fn behind_the_table_only_kept_video_screens_are_drawn() {
        assert_eq!(screens_to_draw(true, false, &KEPT, &SHOWN), vec![3]);
        assert_eq!(screens_to_draw(true, false, &[false, true, false, true], &SHOWN), vec![1, 3]);
    }

    #[test]
    fn nothing_is_drawn_behind_the_table_without_kept_video() {
        assert!(screens_to_draw(true, false, &[false; 4], &SHOWN).is_empty());
    }

    #[test]
    fn the_playfield_is_not_drawn_behind_the_table_even_when_kept() {
        assert_eq!(screens_to_draw(true, false, &[true, false, false, true], &SHOWN), vec![3]);
    }

    #[test]
    fn a_kept_screen_the_game_covers_is_skipped() {
        assert!(screens_to_draw(true, false, &KEPT, &[false, false, false, true]).is_empty());
        // ...but the table closing still redraws it with the rest.
        assert_eq!(screens_to_draw(true, true, &KEPT, &[false, false, false, true]), vec![0, 1, 2, 3]);
    }
}
