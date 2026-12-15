//! What the buttons do in the menu: browsing, playlists, letter jumps, the
//! exit and options menus, and attract mode.

use super::*;

impl App {
    /// Shows playlist `n` with the wheel on position `pos`.
    pub(crate) fn show_playlist(&mut self, n: usize, pos: usize) {
        let view = self.lib.view(n).to_vec();
        let Some(g) = self.gfx.as_mut() else { return };
        let pos = if pos < view.len() { pos } else { 0 };
        self.playlist = if n < self.lib.views.len() { n } else { 0 };
        self.view = view;
        g.wheel = wheel::Wheel::new(self.view.len().max(1), pos);
        g.wheel.info_t = 0.0;
        if let Some(&item) = self.view.get(pos) {
            if item != g.shown {
                g.shown = item;
                for o in &g.outs {
                    o.show(self.lib.items[item].media(o.screen.slot).as_deref());
                }
            }
        }
        log::info!("Playlist: {} ({} entries)", self.lib.playlist_name(self.playlist), self.view.len());
    }

    /// Opens playlist `n` as Popper does: on its first game, every time.
    pub(crate) fn open_playlist(&mut self, n: usize) {
        self.show_playlist(n, self.lib.entry_pos(n));
    }

    /// Popper's Go Back / Menu Return: up one level, onto the playlist we
    /// were in. Home is the top: nothing happens there.
    pub(crate) fn go_back(&mut self) -> bool {
        if self.playlist == 0 {
            return false;
        }
        let from = self.playlist;
        let up = self.lib.parent_of(from);
        let pos = self.lib.view(up).iter().position(|&i| self.lib.items[i].kind == Kind::Playlist(from));
        self.show_playlist(up, pos.unwrap_or_else(|| self.lib.entry_pos(up)));
        true
    }

    /// Moves to the first game of the next (`dir` > 0) or previous letter
    /// group. A playlist that isn't alphabetical moves by a page instead.
    pub(crate) fn jump_letter(&mut self, dir: i64) {
        let Some(g) = self.gfx.as_mut() else { return };
        let n = self.view.len();
        if n == 0 {
            return;
        }
        let cur = g.wheel.selected();
        if !library::is_alphabetical(&self.view, self.lib.game_count) {
            g.wheel.step(dir.signum() * PAGE_STEP.min(n as i64 - 1).max(1));
            return;
        }
        // Playlist entries form one group (shown as a star) after the games.
        let letters: Vec<char> = self
            .view
            .iter()
            .map(|&i| {
                let it = &self.lib.items[i];
                match it.game_id() {
                    None => '*',
                    // VPX 10.9's tables sort with "The" set aside, so they jump that way too.
                    Some(id) if id < 0 => library::letter_of(rp_config::vpx::sort_title(&it.title)),
                    Some(_) => library::letter_of(&it.title),
                }
            })
            .collect();
        let pos = library::letter_jump(&letters, cur, dir);
        g.wheel.step(library::shortest_steps(cur, pos, n));
        self.letter = Some((letters[pos], Instant::now()));
    }

    /// Shows the selected game's info or help card on the screen Popper
    /// assigns it (if that's one of ours and it's showing), else the playfield.
    pub(crate) fn open_card(&mut self, kind: overlay::CardKind) {
        let Some(g) = self.gfx.as_mut() else { return };
        let Some(&item) = self.view.get(g.wheel.selected()) else { return };
        if self.lib.items[item].is_playlist() {
            return;
        }
        let slot = if kind == overlay::CardKind::Info { Slot::GameInfo } else { Slot::GameHelp };
        let rect = if kind == overlay::CardKind::Info { &self.card_screens.0 } else { &self.card_screens.1 };
        let out = rect
            .as_ref()
            .and_then(|r| {
                let (cx, cy) = (r.x + r.width / 2, r.y + r.height / 2);
                g.outs.iter().position(|o| {
                    let s = &o.screen;
                    cx >= s.x && cx < s.x + s.width && cy >= s.y && cy < s.y + s.height && o.window.is_visible() != Some(false)
                })
            })
            .unwrap_or(0);
        // Decoding a big PNG takes a moment: do it off the UI thread so the
        // videos keep playing, and upload it when it arrives.
        let pending = self.lib.items[item].media(slot).filter(|p| !is_video(p)).map(|p| {
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let im = match image::open(&p) {
                    Ok(im) => Some(im.to_rgba8()),
                    Err(e) => {
                        log::warn!("Card {}: {e}", p.display());
                        None
                    }
                };
                let _ = tx.send(im);
            });
            rx
        });
        log::info!("{:?} card for {} on {:?}: {}", kind, self.lib.items[item].title, g.outs[out].screen.slot, if pending.is_some() { "loading" } else { "none" });
        self.sounds.play(sfx::Sfx::Select);
        self.close_card();
        self.card = Some(overlay::Card { kind, image: None, opened: Instant::now(), out, pending });
    }

    /// Uploads a card image once its decode has finished.
    pub(crate) fn poll_card(&mut self) {
        let Some(card) = self.card.as_mut() else { return };
        let Some(rx) = card.pending.as_ref() else { return };
        let im = match rx.try_recv() {
            Ok(im) => im,
            Err(std::sync::mpsc::TryRecvError::Empty) => return,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => None,
        };
        card.pending = None;
        let Some(g) = self.gfx.as_mut() else { return };
        card.image = im.and_then(|im| {
            use femtovg::rgb::FromSlice;
            let (w, h) = im.dimensions();
            g.context.make_current(&g.outs[0].surface).ok()?;
            let id = g
                .canvas
                .create_image(femtovg::imgref::Img::new(im.as_raw().as_rgba(), w as usize, h as usize), femtovg::ImageFlags::empty())
                .ok()?;
            Some((id, w as f32, h as f32))
        });
        // Fade in from now, and give a missing card its full time on screen.
        card.opened = Instant::now();
    }

    pub(crate) fn close_card(&mut self) {
        if let Some(card) = self.card.take() {
            if let (Some((img, _, _)), Some(g)) = (card.image, self.gfx.as_mut()) {
                g.canvas.delete_image(img);
            }
        }
    }

    /// The Options row for updates, describing where things stand.
    pub(crate) fn update_label(&self) -> String {
        update_label_for(&self.updater.status())
    }

    /// Labels for the Options screen, with current values.
    pub(crate) fn option_labels(&self) -> Vec<String> {
        let labels = vec![
            "Layout \u{203a}".to_string(),
            "Attract Mode \u{203a}".to_string(),
            "Sound \u{203a}".to_string(),
            "DOF \u{203a}".to_string(),
            "Phone Remote \u{203a}".to_string(),
            format!("Update Icon: {}", if self.update_icon { "On" } else { "Off" }),
            self.update_label(),
            "Back".to_string(),
        ];
        debug_assert_eq!(labels.len(), OPTION_ROWS);
        labels
    }

    /// Labels for Options → Layout, with current values.
    pub(crate) fn layout_labels(&self) -> Vec<String> {
        let l = self.layout;
        LAYOUT_ROWS
            .iter()
            .map(|row| match row {
                LayoutRow::Style if l != self.style.defaults() => format!("Style: {} (Changed)", self.style.label()),
                LayoutRow::Style => format!("Style: {}", self.style.label()),
                LayoutRow::Size => format!("Wheel Size: {}%", l.size),
                LayoutRow::Position => format!("Position: {}", l.position.label()),
                LayoutRow::SideWheels => format!("Wheels Each Side: {}", l.side_wheels),
                LayoutRow::Spacing => format!("Wheel Spacing: {}%", l.spacing),
                LayoutRow::Arc => format!("Arc: {}", if l.arc { "On" } else { "Off" }),
                LayoutRow::Reset => "Reset to Defaults".to_string(),
                LayoutRow::Back => "Back".to_string(),
            })
            .collect()
    }

    /// Switches to the other wheel style, with that style's default layout.
    pub(crate) fn next_style(&mut self) {
        self.style = self.style.toggled();
        self.layout = self.style.defaults();
    }

    /// Cycles the value on Options → Layout row `row`, applies it, and saves it.
    pub(crate) fn change_layout(&mut self, row: LayoutRow) {
        let l = &mut self.layout;
        match row {
            LayoutRow::Style => self.next_style(),
            LayoutRow::Size => {
                let i = settings::SIZE_CHOICES.iter().position(|&c| c > l.size).unwrap_or(0);
                l.size = settings::SIZE_CHOICES[i];
            }
            LayoutRow::Position => l.position = l.position.toggled(),
            LayoutRow::SideWheels => l.side_wheels = if l.side_wheels >= settings::MAX_SIDE_WHEELS { 0 } else { l.side_wheels + 1 },
            LayoutRow::Spacing => {
                let i = settings::SPACING_CHOICES.iter().position(|&c| c > l.spacing).unwrap_or(0);
                l.spacing = settings::SPACING_CHOICES[i];
            }
            LayoutRow::Arc => l.arc = !l.arc,
            LayoutRow::Reset => self.layout = self.style.defaults(),
            LayoutRow::Back => return,
        }
        self.save_settings();
    }

    /// The rows of Options → Attract mode: its settings only while it's on,
    /// and Playlist only when there's more than one to pick from (not with
    /// VPX 10.9 on its own, say, which has just its A-Z list).
    pub(crate) fn attract_rows(&self) -> Vec<AttractRow> {
        use AttractRow::*;
        if self.attract.enabled && self.attract_choices().len() >= 2 {
            vec![Toggle, StartsAfter, TimePerGame, Playlist, Back]
        } else if self.attract.enabled {
            vec![Toggle, StartsAfter, TimePerGame, Back]
        } else {
            vec![Toggle, Back]
        }
    }

    pub(crate) fn attract_labels(&self) -> Vec<String> {
        let onoff = |b: bool| if b { "On" } else { "Off" };
        let mins = |s: u64| if s.checked_rem(60) == Some(0) { format!("{} min", s / 60) } else { format!("{s} s") };
        self.attract_rows()
            .into_iter()
            .map(|row| match row {
                AttractRow::Toggle => format!("Attract Mode: {}", onoff(self.attract.enabled)),
                AttractRow::StartsAfter => format!("Starts After: {}", mins(self.attract.idle_secs)),
                AttractRow::TimePerGame => format!("Time per Game: {} s", self.attract.interval_secs),
                AttractRow::Playlist => format!("Playlist: {}", self.attract_target().map_or("Current", |n| self.lib.playlist_name(n))),
                AttractRow::Back => "Back".to_string(),
            })
            .collect()
    }

    /// The rows of Options → DOF: the Rate Cap only while DOF is on.
    pub(crate) fn dof_rows(&self) -> Vec<DofRow> {
        use DofRow::*;
        if self.dof.enabled {
            vec![Toggle, RateCap, Back]
        } else {
            vec![Toggle, Back]
        }
    }

    pub(crate) fn dof_labels(&self) -> Vec<String> {
        self.dof_rows()
            .into_iter()
            .map(|row| match row {
                DofRow::Toggle => format!("DOF: {}", if self.dof.enabled { "On" } else { "Off" }),
                DofRow::RateCap if self.dof.rate_cap_ms == 0 => "Rate Cap: Off".to_string(),
                DofRow::RateCap => format!("Rate Cap: {} ms", self.dof.rate_cap_ms),
                DofRow::Back => "Back".to_string(),
            })
            .collect()
    }

    /// The rows of Options → Phone Remote: Show Web QR Code only while it's on.
    pub(crate) fn remote_rows(&self) -> Vec<RemoteRow> {
        use RemoteRow::*;
        if self.remote_cfg.enabled {
            vec![Toggle, Qr, Back]
        } else {
            vec![Toggle, Back]
        }
    }

    pub(crate) fn remote_labels(&self) -> Vec<String> {
        self.remote_rows()
            .into_iter()
            .map(|row| match row {
                RemoteRow::Toggle => match (&self.remote_error, self.remote.is_some()) {
                    (Some(why), _) => format!("Phone Remote: Can't Start ({why})"),
                    // The address, for typing in when the QR code won't scan
                    // (or is hidden).
                    (None, true) => format!("Phone Remote: On \u{b7} {}", self.remote.as_ref().map_or(String::new(), |r| remote::short_url(&r.url().0).to_string())),
                    (None, false) => "Phone Remote: Off".to_string(),
                },
                RemoteRow::Qr => format!("Show Web QR Code: {}", if self.remote_cfg.show_qr { "On" } else { "Off" }),
                RemoteRow::Back => "Back".to_string(),
            })
            .collect()
    }

    /// Cycles the value on Options → Phone Remote row `row`, applies it, and saves it.
    pub(crate) fn change_remote(&mut self, row: RemoteRow) {
        match row {
            RemoteRow::Toggle => {
                let on = !self.remote_cfg.enabled;
                self.set_remote(on, Duration::ZERO);
            }
            RemoteRow::Qr => self.remote_cfg.show_qr = !self.remote_cfg.show_qr,
            RemoteRow::Back => return,
        }
        self.save_settings();
    }

    /// Cycles the value on Options → DOF row `row`, applies it, and saves it.
    pub(crate) fn change_dof(&mut self, row: DofRow) {
        match row {
            DofRow::Toggle => {
                let on = !self.dof.enabled;
                self.dof.set_enabled(on);
                self.dof_shown = None;
            }
            DofRow::RateCap => self.dof.rate_cap_ms = next_choice(dof::RATE_CAP_CHOICES, self.dof.rate_cap_ms),
            DofRow::Back => return,
        }
        self.save_settings();
    }

    /// The rows of Options → Sound: each volume only while its sound is on.
    pub(crate) fn sound_rows(&self) -> Vec<SoundRow> {
        use SoundRow::*;
        let mut rows = vec![Video];
        if self.video_sound {
            rows.push(VideoVolume);
        }
        rows.push(Effects);
        if self.sounds.enabled {
            rows.push(EffectsVolume);
        }
        rows.push(GameAudio);
        if self.game_audio.enabled {
            rows.push(GameAudioVolume);
        }
        rows.push(Back);
        rows
    }

    /// Labels for Options → Sound, with current values.
    pub(crate) fn sound_labels(&self) -> Vec<String> {
        let onoff = |b: bool| if b { "On" } else { "Off" };
        self.sound_rows()
            .into_iter()
            .map(|row| match row {
                SoundRow::Video => format!("Video Sound: {}", onoff(self.video_sound)),
                SoundRow::VideoVolume => format!("Video Volume: {}%", self.volume),
                SoundRow::Effects => format!("Sound Effects: {}", onoff(self.sounds.enabled)),
                SoundRow::EffectsVolume => format!("Effects Volume: {}%", self.sounds.volume),
                SoundRow::GameAudio => format!("Game Audio: {}", onoff(self.game_audio.enabled)),
                SoundRow::GameAudioVolume => format!("Game Audio Volume: {}%", self.game_audio.volume),
                SoundRow::Back => "Back".to_string(),
            })
            .collect()
    }

    /// Keeps the open menu's highlight on a row that exists (a submenu's rows
    /// change when the phone switches a sound or attract mode on or off).
    pub(crate) fn clamp_menu(&mut self) {
        let n = match self.menu.as_ref().map(|m| m.kind) {
            Some(MenuKind::Attract) => self.attract_rows().len(),
            Some(MenuKind::Sound) => self.sound_rows().len(),
            Some(MenuKind::Dof) => self.dof_rows().len(),
            Some(MenuKind::Remote) => self.remote_rows().len(),
            _ => return,
        };
        if let Some(m) = self.menu.as_mut() {
            m.selected = m.selected.min(n - 1);
        }
    }

    /// The playfield video's volume as mpv should play it (0 with video sound off).
    pub(crate) fn video_volume(&self) -> i32 {
        if self.video_sound {
            self.volume
        } else {
            0
        }
    }

    /// Sends the video volume to the playfield player.
    fn apply_video_volume(&self) {
        if let Some(g) = &self.gfx {
            let _ = g.outs[0].player.command_async(&["set", "volume", &self.video_volume().to_string()]);
        }
    }

    /// Cycles the value on Options row `row`, applies it, and saves it.
    pub(crate) fn change_option(&mut self, row: usize) {
        match row {
            UPDATE_ICON_ROW => self.update_icon = !self.update_icon,
            UPDATE_ROW => {
                match self.updater.status() {
                    updater::Status::Available(rel) => self.updater.download(rel),
                    updater::Status::Downloading { .. } | updater::Status::Staged { .. } | updater::Status::Restarting(_) | updater::Status::Checking => {}
                    _ => self.updater.check(),
                }
                return;
            }
            _ => return,
        }
        self.save_settings();
    }

    /// Cycles the value on Options → Attract mode row `row`, applies it, and saves it.
    pub(crate) fn change_attract(&mut self, row: AttractRow) {
        match row {
            AttractRow::Toggle => self.attract.enabled = !self.attract.enabled,
            AttractRow::StartsAfter => self.attract.idle_secs = next_choice(ATTRACT_IDLE_CHOICES, self.attract.idle_secs),
            AttractRow::TimePerGame => self.attract.interval_secs = next_choice(ATTRACT_INTERVAL_CHOICES, self.attract.interval_secs),
            // Current, then each playlist in turn, then Current again.
            AttractRow::Playlist => {
                let names = self.attract_playlist_names();
                let at = self.attract_target().and_then(|n| names.iter().position(|s| s == self.lib.playlist_name(n))).map_or(0, |i| i + 1);
                self.attract.playlist = names.get(at).cloned();
            }
            AttractRow::Back => return,
        }
        self.save_settings();
    }

    /// The playlists attract mode can show: Home and every playlist on the
    /// wheels (hidden ones aren't in the library) with at least two games,
    /// each name once, in Popper's order.
    pub(crate) fn attract_choices(&self) -> Vec<usize> {
        let mut seen = std::collections::HashSet::new();
        (0..self.lib.playlists.len())
            .filter(|&n| self.lib.view(n).iter().take_while(|&&i| i < self.lib.game_count).count() >= 2)
            .filter(|&n| seen.insert(self.lib.playlist_name(n)))
            .collect()
    }

    fn attract_playlist_names(&self) -> Vec<String> {
        self.attract_choices().into_iter().map(|n| self.lib.playlist_name(n).to_string()).collect()
    }

    /// The playlist picked for attract mode, if one is and it's still there
    /// (otherwise attract mode shows the playlist the wheel is in).
    pub(crate) fn attract_target(&self) -> Option<usize> {
        let name = self.attract.playlist.as_deref()?;
        self.attract_choices().into_iter().find(|&n| self.lib.playlist_name(n) == name)
    }

    /// Ends attract mode. If it was showing another playlist, the wheel goes
    /// back to the playlist and game it was on before (returns true).
    pub(crate) fn end_attract(&mut self) -> bool {
        self.attract_on = false;
        match self.attract_return.take() {
            Some((n, pos)) => {
                self.show_playlist(n, pos);
                true
            }
            None => false,
        }
    }

    /// Cycles the value on Options → Sound row `row`, applies it, and saves it.
    pub(crate) fn change_sound(&mut self, row: SoundRow) {
        match row {
            SoundRow::Video => {
                self.video_sound = !self.video_sound;
                self.apply_video_volume();
            }
            SoundRow::VideoVolume => {
                self.volume = next_volume(self.volume);
                self.apply_video_volume();
            }
            SoundRow::Effects => self.sounds.enabled = !self.sounds.enabled,
            SoundRow::EffectsVolume => self.sounds.set_volume(next_volume(self.sounds.volume)),
            SoundRow::GameAudio => self.game_audio.set_enabled(!self.game_audio.enabled),
            SoundRow::GameAudioVolume => self.game_audio.set_volume(next_volume(self.game_audio.volume)),
            SoundRow::Back => return,
        }
        self.save_settings();
    }

    /// The Options settings, for the phone remote's Settings card.
    pub(crate) fn settings_view(&self) -> remote::SettingsView {
        use updater::Status::*;
        // Read once, so the label, state and button can't disagree.
        let status = self.updater.status();
        remote::SettingsView {
            style: self.style.key(),
            size: self.layout.size,
            size_choices: settings::SIZE_CHOICES,
            position: self.layout.position.key(),
            side_wheels: self.layout.side_wheels,
            max_side_wheels: settings::MAX_SIDE_WHEELS,
            spacing: self.layout.spacing,
            spacing_choices: settings::SPACING_CHOICES,
            arc: self.layout.arc,
            layout_changed: self.layout != self.style.defaults(),
            attract: self.attract.enabled,
            attract_idle: self.attract.idle_secs,
            attract_interval: self.attract.interval_secs,
            idle_choices: ATTRACT_IDLE_CHOICES,
            interval_choices: ATTRACT_INTERVAL_CHOICES,
            attract_playlist: self.attract_target().map_or_else(|| "current".into(), |n| self.lib.playlists[n].id.to_string()),
            attract_playlists: std::iter::once(("current".to_string(), "Current".to_string()))
                .chain(self.attract_choices().into_iter().map(|n| (self.lib.playlists[n].id.to_string(), self.lib.playlist_name(n).to_string())))
                .collect(),
            video_sound: self.video_sound,
            volume: self.volume,
            sfx: self.sounds.enabled,
            sfx_volume: self.sounds.volume,
            game_audio: self.game_audio.enabled,
            game_audio_volume: self.game_audio.volume,
            dof: self.dof.enabled,
            dof_rate_cap: self.dof.rate_cap_ms,
            rate_cap_choices: dof::RATE_CAP_CHOICES,
            update_icon: self.update_icon,
            show_qr: self.remote_cfg.show_qr,
            update: update_label_for(&status),
            update_state: match &status {
                Off => "idle",
                Checking => "checking",
                UpToDate => "none",
                Available(_) => "available",
                Downloading { .. } | Staged { .. } | Restarting(_) => "busy",
                Failed(_) => "failed",
            },
            update_action: match &status {
                Available(_) => "install",
                Checking | Downloading { .. } | Staged { .. } | Restarting(_) => "",
                _ => "check",
            },
            // Kept while it downloads and installs.
            update_notes: match &status {
                Available(r) => r.notes.clone(),
                Downloading { .. } | Staged { .. } | Restarting(_) => self.updater.offered().map(|r| r.notes).unwrap_or_default(),
                _ => Default::default(),
            },
            releases_url: if updater::valid_repo(self.updater.repo()) { format!("https://github.com/{}/releases", self.updater.repo()) } else { String::new() },
        }
    }

    /// Changes one setting from the phone remote (`key` as in SettingsView),
    /// applies it and saves it, as Options does.
    pub(crate) fn set_from_remote(&mut self, key: &str, value: &str) -> Result<(), String> {
        let bad = || format!("Can't set {key} to {value}");
        let on = || match value {
            "on" | "true" | "1" => Ok(true),
            "off" | "false" | "0" => Ok(false),
            _ => Err(bad()),
        };
        let percent = || value.parse::<i32>().ok().filter(|v| (0..=100).contains(v)).ok_or_else(bad);
        let choice = |choices: &[u64]| value.parse::<u64>().ok().filter(|v| choices.contains(v)).ok_or_else(bad);
        // A changed attract setting takes effect from the start: attract mode
        // (if on) leaves the playlist it borrowed and starts again.
        if key.starts_with("attract") && self.attract_return.is_some() {
            self.end_attract();
        }
        match key {
            // Picking a style resets the layout to its defaults, as on the cabinet.
            "style" => {
                self.style = WheelStyle::parse(value).ok_or_else(bad)?;
                self.layout = self.style.defaults();
            }
            "size" => self.layout.size = value.parse::<u32>().ok().filter(|v| settings::SIZE_CHOICES.contains(v)).ok_or_else(bad)?,
            "position" => self.layout.position = WheelPosition::parse(value).ok_or_else(bad)?,
            "side_wheels" => self.layout.side_wheels = value.parse::<u32>().ok().filter(|v| *v <= settings::MAX_SIDE_WHEELS).ok_or_else(bad)?,
            "spacing" => self.layout.spacing = value.parse::<u32>().ok().filter(|v| settings::SPACING_CHOICES.contains(v)).ok_or_else(bad)?,
            "arc" => self.layout.arc = on()?,
            "layout_reset" => self.layout = self.style.defaults(),
            "attract" => self.attract.enabled = on()?,
            "attract_idle" => self.attract.idle_secs = choice(ATTRACT_IDLE_CHOICES)?,
            "attract_interval" => self.attract.interval_secs = choice(ATTRACT_INTERVAL_CHOICES)?,
            // By PlayListID (names can hold anything; the page sends words).
            "attract_playlist" => {
                self.attract.playlist = match value {
                    "current" => None,
                    id => {
                        let id = id.parse::<i64>().map_err(|_| bad())?;
                        let n = self.attract_choices().into_iter().find(|&n| self.lib.playlists[n].id == id).ok_or_else(bad)?;
                        Some(self.lib.playlist_name(n).to_string())
                    }
                }
            }
            "video_sound" => {
                self.video_sound = on()?;
                self.apply_video_volume();
            }
            "volume" => {
                self.volume = percent()?;
                self.apply_video_volume();
            }
            "sfx" => self.sounds.enabled = on()?,
            "sfx_volume" => self.sounds.set_volume(percent()?),
            "game_audio" => self.game_audio.set_enabled(on()?),
            "game_audio_volume" => self.game_audio.set_volume(percent()?),
            "dof" => {
                self.dof.set_enabled(on()?);
                self.dof_shown = None;
            }
            "dof_rate_cap" => self.dof.rate_cap_ms = choice(dof::RATE_CAP_CHOICES)?,
            "update_icon" => self.update_icon = on()?,
            "show_qr" => self.remote_cfg.show_qr = on()?,
            // Installs only when the menu is up (never mid-game), as from Options.
            "update" => {
                match (value, self.updater.status()) {
                    ("install", updater::Status::Available(rel)) => self.updater.download(rel),
                    ("check", updater::Status::Checking | updater::Status::Downloading { .. } | updater::Status::Staged { .. } | updater::Status::Restarting(_)) => {
                        return Err("An update is already in progress".into());
                    }
                    ("check", _) => self.updater.check(),
                    _ => return Err("No update to install".into()),
                }
                return Ok(());
            }
            _ => return Err(format!("Unknown setting {key}")),
        }
        self.save_settings();
        Ok(())
    }

    fn save_settings(&mut self) {
        let v = settings::Editable {
            style: self.style,
            layout: self.layout,
            attract_enabled: self.attract.enabled,
            attract_idle_secs: self.attract.idle_secs,
            attract_interval_secs: self.attract.interval_secs,
            attract_playlist: self.attract.playlist.clone(),
            video_sound: self.video_sound,
            volume: self.volume,
            sound_enabled: self.sounds.enabled,
            sound_volume: self.sounds.volume,
            game_audio: self.game_audio.enabled,
            game_audio_volume: self.game_audio.volume,
            dof: self.dof.enabled,
            dof_rate_cap_ms: self.dof.rate_cap_ms,
            remote: self.remote_cfg.enabled,
            update_icon: self.update_icon,
            show_qr: self.remote_cfg.show_qr,
        };
        if let Err(e) = settings::save(&exe_dir().join("rusty-popper.toml"), &v) {
            log::warn!("Couldn't save settings: {e:#}");
            // Say so: a file that can't be parsed fails every save.
            self.notice = Some(("Couldn't save settings to rusty-popper.toml".into(), Instant::now()));
        }
    }

    pub(crate) fn act(&mut self, el: &ActiveEventLoop, action: input::Action) {
        use input::Action::*;
        self.last_input = Instant::now();
        if std::env::var_os("RP_DEBUG_INPUT").is_some() {
            log::info!("action {action:?}");
        }
        // While a game is loading or running the menu isn't on screen, so
        // nothing may act on it. The exit key closes the game instead (it
        // only reaches us if the game never took the keyboard focus).
        if let Some(p) = self.playing.as_mut() {
            if action == Menu && !p.ctl.stop_requested() {
                log::info!("Exit pressed: closing the game");
                p.ctl.request_stop();
                p.stop_pressed = Some(Instant::now());
            }
            return;
        }
        // Leaving attract mode: a browsing button (flippers, magna-saves)
        // moves the wheel on from the game it's showing straight away.
        // Start, Info and the rest only wake the menu, so a stray press
        // never launches a game nobody picked. If attract mode was showing
        // its own playlist, those only bring the wheel back to where it was.
        // Exit also opens the exit menu straight away, as on the wheel, so
        // Exit, Start, Start quits from attract mode too.
        if self.attract_on {
            let restored = self.end_attract();
            if action != Menu && (restored || !matches!(action, Prev | Next | PagePrev | PageNext | LetterPrev | LetterNext)) {
                return;
            }
        }
        if self.gfx.is_none() {
            return;
        }
        // An info / help card closes on any button.
        if self.card.is_some() {
            self.close_card();
            return;
        }
        // The submenus' rows depend on what's switched on.
        let (attract_rows, sound_rows, dof_rows, remote_rows) = (self.attract_rows(), self.sound_rows(), self.dof_rows(), self.remote_rows());
        // While a menu is open, browsing buttons move its highlight.
        if let Some(menu) = self.menu.as_mut() {
            let n = match menu.kind {
                MenuKind::Exit => EXIT_MENU.len(),
                MenuKind::Confirm(_) | MenuKind::WhatsNew => 2,
                MenuKind::Options => OPTION_ROWS,
                MenuKind::Attract => attract_rows.len(),
                MenuKind::Sound => sound_rows.len(),
                MenuKind::Layout => LAYOUT_ROWS.len(),
                MenuKind::Dof => dof_rows.len(),
                MenuKind::Remote => remote_rows.len(),
            };
            match action {
                Prev | PagePrev | LetterPrev => {
                    menu.selected = (menu.selected + n - 1) % n;
                    self.sounds.play(sfx::Sfx::MenuMove);
                }
                Next | PageNext | LetterNext => {
                    menu.selected = (menu.selected + 1) % n;
                    self.sounds.play(sfx::Sfx::MenuMove);
                }
                // Like Popper, Exit never closes the exit menu: it puts the
                // highlight back on Exit Rusty Popper (from its confirm
                // screen too), so extra presses can't break Exit, Start, Start.
                Menu if matches!(menu.kind, MenuKind::Exit | MenuKind::Confirm(_)) => {
                    *menu = ExitMenu { kind: MenuKind::Exit, selected: EXIT_QUIT, opened: menu.opened };
                    self.sounds.play(sfx::Sfx::MenuMove);
                }
                Menu | Back => self.menu = None,
                Playlists | Info | Help | Home => {}

                Quit => el.exit(),
                Start => {
                    let (kind, choice) = (menu.kind, menu.selected);
                    self.sounds.play(sfx::Sfx::Select);
                    // Options rows change in place; the menu stays open.
                    match (kind, choice) {
                        (MenuKind::Options, ATTRACT_ROW) => {
                            self.menu = Some(ExitMenu { kind: MenuKind::Attract, selected: 0, opened: Instant::now() });
                            return;
                        }
                        (MenuKind::Attract, c) if attract_rows.get(c).is_some_and(|r| *r != AttractRow::Back) => {
                            self.change_attract(attract_rows[c]);
                            return;
                        }
                        (MenuKind::Attract, _) => {
                            self.menu = Some(ExitMenu { kind: MenuKind::Options, selected: ATTRACT_ROW, opened: Instant::now() });
                            return;
                        }
                        (MenuKind::Options, LAYOUT_ROW) => {
                            self.menu = Some(ExitMenu { kind: MenuKind::Layout, selected: 0, opened: Instant::now() });
                            return;
                        }
                        (MenuKind::Layout, c) if LAYOUT_ROWS.get(c).is_some_and(|r| *r != LayoutRow::Back) => {
                            self.change_layout(LAYOUT_ROWS[c]);
                            return;
                        }
                        (MenuKind::Layout, _) => {
                            self.menu = Some(ExitMenu { kind: MenuKind::Options, selected: LAYOUT_ROW, opened: Instant::now() });
                            return;
                        }
                        (MenuKind::Options, SOUND_ROW) => {
                            self.menu = Some(ExitMenu { kind: MenuKind::Sound, selected: 0, opened: Instant::now() });
                            return;
                        }
                        (MenuKind::Options, DOF_ROW) => {
                            self.menu = Some(ExitMenu { kind: MenuKind::Dof, selected: 0, opened: Instant::now() });
                            return;
                        }
                        (MenuKind::Dof, c) if dof_rows.get(c).is_some_and(|r| *r != DofRow::Back) => {
                            self.change_dof(dof_rows[c]);
                            return;
                        }
                        (MenuKind::Dof, _) => {
                            self.menu = Some(ExitMenu { kind: MenuKind::Options, selected: DOF_ROW, opened: Instant::now() });
                            return;
                        }
                        (MenuKind::Options, REMOTE_ROW) => {
                            self.menu = Some(ExitMenu { kind: MenuKind::Remote, selected: 0, opened: Instant::now() });
                            return;
                        }
                        (MenuKind::Remote, c) if remote_rows.get(c).is_some_and(|r| *r != RemoteRow::Back) => {
                            self.change_remote(remote_rows[c]);
                            return;
                        }
                        (MenuKind::Remote, _) => {
                            self.menu = Some(ExitMenu { kind: MenuKind::Options, selected: REMOTE_ROW, opened: Instant::now() });
                            return;
                        }
                        // An update shows what's new first; Install Update is on that card.
                        (MenuKind::Options, UPDATE_ROW) if matches!(self.updater.status(), updater::Status::Available(_)) => {
                            if let updater::Status::Available(rel) = self.updater.status() {
                                let lines = news::lines(&rel.notes);
                                self.whats_new = Some((rel, lines));
                            }
                            self.menu = Some(ExitMenu { kind: MenuKind::WhatsNew, selected: 0, opened: Instant::now() });
                            return;
                        }
                        (MenuKind::WhatsNew, c) => {
                            // Only if it's still on offer (the phone may have started it).
                            let shown = self.whats_new.take().map(|(r, _)| r.version);
                            if let (0, updater::Status::Available(rel)) = (c, self.updater.status()) {
                                if shown.as_deref() == Some(rel.version.as_str()) {
                                    self.updater.download(rel);
                                }
                            }
                            self.menu = Some(ExitMenu { kind: MenuKind::Options, selected: UPDATE_ROW, opened: Instant::now() });
                            return;
                        }
                        (MenuKind::Options, c) if c < OPTION_ROWS - 1 => {
                            self.change_option(c);
                            return;
                        }
                        (MenuKind::Sound, c) if sound_rows.get(c).is_some_and(|r| *r != SoundRow::Back) => {
                            self.change_sound(sound_rows[c]);
                            return;
                        }
                        // Back from Sound returns to Options, on the Sound row.
                        (MenuKind::Sound, _) => {
                            self.menu = Some(ExitMenu { kind: MenuKind::Options, selected: SOUND_ROW, opened: Instant::now() });
                            return;
                        }
                        _ => {}
                    }
                    self.menu = None;
                    match (kind, choice) {
                        // Quit, shut down and restart each ask again first.
                        (MenuKind::Exit, row @ (EXIT_QUIT | EXIT_SHUTDOWN | EXIT_RESTART)) => {
                            self.menu = Some(ExitMenu { kind: MenuKind::Confirm(row), selected: 0, opened: Instant::now() });
                        }
                        (MenuKind::Exit, EXIT_OPTIONS) => {
                            self.menu = Some(ExitMenu { kind: MenuKind::Options, selected: 0, opened: Instant::now() });
                        }
                        // Confirmed. Back (row 1) closes the whole menu, as in Popper.
                        (MenuKind::Confirm(EXIT_QUIT), 0) => el.exit(),
                        (MenuKind::Confirm(EXIT_RESTART), 0) => {
                            let _ = self.power_off(el, "/r");
                        }
                        (MenuKind::Confirm(EXIT_SHUTDOWN), 0) => {
                            let _ = self.power_off(el, "/s");
                        }
                        _ => {}
                    }
                }
                ToggleStyle => {}
            }
            return;
        }
        let g = self.gfx.as_mut().unwrap();
        match action {
            Menu => {
                self.menu = Some(ExitMenu { kind: MenuKind::Exit, selected: EXIT_QUIT, opened: Instant::now() });
                self.sounds.play(sfx::Sfx::Select);
            }
            Info => self.open_card(overlay::CardKind::Info),
            Help => self.open_card(overlay::CardKind::Help),
            // Jump to the playlist wheels (after the games).
            Playlists => {
                let cur = g.wheel.selected();
                if let Some(pos) = self.view.iter().position(|&i| i >= self.lib.game_count) {
                    g.wheel.step(pos as i64 - cur as i64);
                }
            }
            Prev => {
                self.dof.pulse(dof::PRIOR);
                g.wheel.step(-1);
                self.sounds.play(sfx::Sfx::Move(-1));
            }
            Next => {
                self.dof.pulse(dof::NEXT);
                g.wheel.step(1);
                self.sounds.play(sfx::Sfx::Move(1));
            }
            // Popper's Page Prior/Next (usually the magna-saves) jump by letter.
            PagePrev | LetterPrev => {
                self.dof.pulse(dof::PAGE_PRIOR);
                self.jump_letter(-1);
                self.sounds.play(sfx::Sfx::Jump);
            }
            PageNext | LetterNext => {
                self.dof.pulse(dof::PAGE_NEXT);
                self.jump_letter(1);
                self.sounds.play(sfx::Sfx::Jump);
            }
            // Saved like the Options row, so a later save of any other
            // setting (here or from the phone) doesn't save it by surprise.
            ToggleStyle => {
                self.next_style();
                self.save_settings();
            }
            Start => {
                if let Some(&item) = self.view.get(g.wheel.selected()) {
                    match self.lib.items[item].kind {
                        Kind::Playlist(n) => {
                            self.sounds.play(sfx::Sfx::Select);
                            self.open_playlist(n);
                        }
                        Kind::Back(_) => {
                            self.sounds.play(sfx::Sfx::Select);
                            self.go_back();
                        }
                        Kind::Game { .. } => {
                            self.sounds.play(sfx::Sfx::Launch);
                            self.launch(item);
                        }
                    }
                }
            }
            Back => {
                if self.go_back() {
                    self.sounds.play(sfx::Sfx::Select);
                }
            }
            Home => {
                self.sounds.play(sfx::Sfx::Select);
                self.open_playlist(0);
            }
            Quit => el.exit(),
        }
    }

    /// Attract mode: after a while with no input, hop to a random game every
    /// few seconds until any button is pressed, in the playlist picked for
    /// it (if any) or the one the wheel is in.
    pub(crate) fn attract_tick(&mut self) {
        if !self.attract.enabled || self.menu.is_some() || self.card.is_some() || self.playing.is_some() || (!self.attract_on && self.view.len() < 2 && self.attract_target().is_none()) {
            return;
        }
        let now = Instant::now();
        if !self.attract_on {
            if now - self.last_input >= Duration::from_secs(self.attract.idle_secs) {
                log::info!("Attract mode on");
                self.attract_on = true;
                self.next_attract = now;
                if let Some(n) = self.attract_target().filter(|&n| n != self.playlist) {
                    let pos = self.gfx.as_ref().map_or(0, |g| g.wheel.selected());
                    self.attract_return = Some((self.playlist, pos));
                    self.open_playlist(n);
                }
            } else {
                return;
            }
        }
        if now < self.next_attract {
            return;
        }
        self.next_attract = now + Duration::from_secs(self.attract.interval_secs.max(3));
        // xorshift64: good enough to pick a game.
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 7;
        self.rng ^= self.rng << 17;
        let Some(g) = self.gfx.as_mut() else { return };
        let cur = g.wheel.selected();
        // Only games (they come first in the view), never the playlist wheels.
        let games = self.view.iter().take_while(|&&i| i < self.lib.game_count).count();
        if games < 2 {
            return;
        }
        let mut target = (self.rng % games as u64) as usize;
        if target == cur {
            target = (target + 1) % games;
        }
        g.wheel.step(library::shortest_steps(cur, target, self.view.len()));
    }
}

/// The Options row for updates, describing where `status` stands.
fn update_label_for(status: &updater::Status) -> String {
    use updater::Status::*;
    let current = env!("CARGO_PKG_VERSION");
    match status {
        Off => format!("Check for Updates (v{current})"),
        Checking => "Checking for Updates…".into(),
        UpToDate => format!("No New Updates (v{current})"),
        Available(r) => format!("Install Update v{}", r.version),
        Downloading { version, percent } => format!("Downloading v{version}… {percent}%"),
        Staged { version, .. } => format!("Installing v{version}…"),
        Restarting(version) => format!("Restarting Into v{version}…"),
        Failed(why) => format!("Update Failed: {}", why.chars().take(40).collect::<String>()),
    }
}

/// The next step of a volume that Options cycles in 10s (100 wraps to 0).
fn next_volume(v: i32) -> i32 {
    if v >= 100 {
        0
    } else {
        (v / 10 + 1) * 10
    }
}
