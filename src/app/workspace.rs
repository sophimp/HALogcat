use super::*;

#[derive(Clone, Copy)]
enum Closing {
    Tab(usize),
    Window,
}

/// Every tab has a separate capture and filter. Only the active tab writes
/// shared preferences. The parent owns shutdown so no tab can close the window
/// while a sibling still has bytes in flight.
pub struct Workspace {
    pub(super) tabs: Vec<App>,
    active: usize,
    split: Option<(usize, usize)>,
    next_id: u64,
    closing: Option<Closing>,
    ready: bool,
    ratio: f32,
}

impl Workspace {
    pub fn new(mut first: App) -> Self {
        first.pane = 1;
        first.show_filters = first.ui.find_on || first.ui.remove_on || first.ui.highlight_on;
        Self {
            tabs: vec![first],
            active: 0,
            split: None,
            next_id: 2,
            closing: None,
            ready: false,
            ratio: 0.5,
        }
    }

    pub(super) fn select(&mut self, index: usize) {
        if index == self.active {
            return;
        }
        if let Some((left, right)) = self.split {
            if left != index && right != index {
                self.split = Some(if self.active == left {
                    (index, right)
                } else {
                    (left, index)
                });
            }
        }
        let source = &mut self.tabs[self.active];
        source.sync_config_from_view();
        let can_save = std::mem::take(&mut source.config_save_allowed);
        let unreadable = source.config_unreadable.take();
        let history = source.cfg.filters.history.clone();
        let favorites = source.cfg.filters.favorites.clone();
        let recent = source.cfg.recent.clone();
        let lang = source.cfg.view.lang.clone();
        self.active = index;
        let tab = &mut self.tabs[index];
        tab.cfg.recent = recent;
        tab.cfg.filters.history = history;
        tab.cfg.filters.favorites = favorites;
        tab.cfg.view.lang = lang;
        tab.config_save_allowed = can_save;
        tab.config_unreadable = unreadable;
        tab.last_saved_config.clear();
    }

    fn add(&mut self, other_platform: bool) {
        let active = &mut self.tabs[self.active];
        active.sync_config_from_view();
        let mut cfg = active.cfg.clone();
        cfg.filters.query.clear();
        cfg.filters.find_on = Some(false);
        cfg.filters.remove_on = Some(false);
        if other_platform {
            let other = if cfg.view.platform == "android" {
                "harmonyos"
            } else {
                "android"
            };
            if cfg.platforms.contains_key(other) {
                cfg.view.platform = other.into();
                (cfg.device.selected_cmd, cfg.device.selected_device) = cfg
                    .device
                    .selections
                    .get(other)
                    .cloned()
                    .unwrap_or_default();
            }
        }
        let mut tab = App::from_ctx(&active.ctx, config::ConfigLoad::new(cfg), None);
        tab.pane = self.next_id;
        tab.show_filters = false;
        self.next_id += 1;
        tab.config_save_allowed = false;
        #[cfg(not(test))]
        tab.refresh_devices(active.ctx.clone());
        self.tabs.push(tab);
        self.select(self.tabs.len() - 1);
    }

    pub(super) fn toggle_split(&mut self) {
        if self.split.take().is_some() {
            return;
        }
        let first = self.active;
        if self.tabs.len() == 1 {
            self.add(true);
        }
        self.split = Some((first, (first + 1) % self.tabs.len()));
    }

    fn begin_close(&mut self, which: Closing) {
        for (i, t) in self.tabs.iter_mut().enumerate() {
            if matches!(which,Closing::Tab(n) if i!=n) {
                continue;
            }
            t.closing = true;
            t.stop_session();
        }
        self.closing = Some(which);
    }

    fn finish_close(&mut self, ctx: &egui::Context) {
        let Some(which) = self.closing else {
            return;
        };
        let mut error = None;
        for tab in self.tabs.iter().filter(|t| t.closing) {
            let state = tab.capture.close_state();
            if !state.finished || tab.save_result_rx.is_some() {
                ctx.request_repaint_after(Duration::from_millis(50));
                return;
            }
            if state.error.is_some() {
                error = state.error;
            }
        }
        if let Some(message) = error {
            let mut discard = false;
            egui::Window::new(tr!("tab_error"))
                .collapsible(false)
                .show(ctx, |ui| {
                    ui.label(message);
                    if ui.button(tr!("tab_retry")).clicked() {
                        self.closing = None;
                        for tab in &mut self.tabs {
                            tab.closing = false;
                        }
                    }
                    discard = ui.button(tr!("tab_close_anyway")).clicked();
                });
            if !discard {
                return;
            }
        }
        self.closing = None;
        match which {
            Closing::Window => {
                self.ready = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            Closing::Tab(index) => {
                self.split = None;
                self.select(if index > 0 { index - 1 } else { 1 });
                self.tabs.remove(index);
                if self.active > index {
                    self.active -= 1;
                }
            }
        }
    }

    fn bar(&mut self, ui: &mut egui::Ui) {
        let mut select = None;
        let mut add = false;
        let mut split = false;
        let mut close = false;
        egui::Panel::top("sessions").show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.strong("HALogcat");
                ui.separator();
                for (i, t) in self.tabs.iter().enumerate() {
                    let state = t.capture.status();
                    let mark = if state.paused {
                        "Ⅱ "
                    } else if state.running {
                        "● "
                    } else {
                        ""
                    };
                    let file = t.model.read_recover().file_path.clone();
                    let name = file
                        .as_ref()
                        .and_then(|p| p.file_name())
                        .and_then(|s| s.to_str())
                        .unwrap_or(&t.selected_device);
                    let platform = t
                        .cfg
                        .platforms
                        .get(&t.cfg.view.platform)
                        .map(|p| p.name.as_str())
                        .unwrap_or(&t.transport);
                    let label =
                        fit_middle(ui, &format!("{mark}{}  {platform}  {name}", t.pane), 208.);
                    if ui
                        .selectable_label(i == self.active, label)
                        .on_hover_text(name)
                        .clicked()
                    {
                        select = Some(i);
                    }
                }
                add = ui.button("+").on_hover_text(tr!("new_tab")).clicked();
                split = ui
                    .button(if self.split.is_some() {
                        tr!("single")
                    } else {
                        tr!("split")
                    })
                    .clicked();
                if self.tabs.len() > 1 {
                    close = ui.button("×").on_hover_text(tr!("close_tab")).clicked();
                }
                if self.closing.is_some() {
                    ui.spinner();
                    ui.label(tr!("tab_busy"));
                }
            });
        });
        if let Some(i) = select {
            self.select(i);
        }
        if add || ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::T)) {
            self.add(false);
        }
        if split {
            self.toggle_split();
        }
        if close {
            self.begin_close(Closing::Tab(self.active));
        }
    }

    fn pane(&mut self, ui: &mut egui::Ui, i: usize, rect: egui::Rect) {
        if self.closing.is_none()
            && ui.input(|input| {
                input.pointer.any_pressed()
                    && input
                        .pointer
                        .interact_pos()
                        .is_some_and(|p| rect.contains(p))
            })
        {
            self.select(i);
        }
        let focused = self.active == i;
        let tab = &mut self.tabs[i];
        let mut pane = ui.new_child(
            egui::UiBuilder::new()
                .id_salt(("tab", tab.pane))
                .max_rect(rect),
        );
        pane.set_clip_rect(rect.intersect(ui.clip_rect()));
        tab.render(&mut pane, focused);
        if self.split.is_some() && focused {
            ui.painter().hline(
                rect.x_range(),
                rect.top(),
                egui::Stroke::new(2., ui.visuals().selection.stroke.color),
            );
        }
    }

    fn show(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let requested = ctx.input(|i| i.viewport().close_requested());
        if requested && !self.ready {
            self.begin_close(Closing::Window);
        }
        let count = self
            .tabs
            .iter()
            .filter(|t| t.capture.status().active)
            .count()
            .max(1) as u64;
        for t in &mut self.tabs {
            if count > t.cache_divisor && t.capture.status().active {
                t.cache_divisor = count;
                if t.model.trim_preview(t.preview_budget()) {
                    t.reset_row_view();
                }
            }
            t.cache_divisor = count;
            t.pump(&ctx, false);
        }
        self.finish_close(&ctx);
        if self.ready {
            return;
        }
        if requested {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        }
        if self.closing.is_some() {
            ui.disable();
        }
        if self.closing.is_none() {
            self.bar(ui);
        } else {
            ui.label(tr!("tab_busy"));
        }
        let paths: Vec<_> = self
            .tabs
            .iter()
            .map(|t| {
                t.model
                    .read_recover()
                    .file_path
                    .clone()
                    .or_else(|| t.capture.status().path.map(Path::to_owned))
            })
            .collect();
        for (i, t) in self.tabs.iter_mut().enumerate() {
            t.others = paths
                .iter()
                .enumerate()
                .filter(|(n, _)| *n != i)
                .filter_map(|(_, p)| p.clone())
                .collect();
        }
        let rect = ui.available_rect_before_wrap();
        if let Some((left, right)) = self.split {
            let wide = rect.width() >= 940.;
            let (origin, len) = if wide {
                (rect.left(), rect.width())
            } else {
                (rect.top(), rect.height())
            };
            let pos = origin + len * self.ratio;
            let mut a = rect;
            let mut b = rect;
            let mut line = rect;
            if wide {
                a.max.x = pos - 3.;
                b.min.x = pos + 3.;
                line.min.x = pos - 3.;
                line.max.x = pos + 3.;
            } else {
                a.max.y = pos - 3.;
                b.min.y = pos + 3.;
                line.min.y = pos - 3.;
                line.max.y = pos + 3.;
            }
            let drag = ui
                .interact(line, ui.scope_id().with("divider"), egui::Sense::drag())
                .on_hover_cursor(if wide {
                    egui::CursorIcon::ResizeHorizontal
                } else {
                    egui::CursorIcon::ResizeVertical
                });
            if drag.dragged() {
                let delta = drag.drag_delta();
                self.ratio = (self.ratio + (if wide { delta.x } else { delta.y }) / len.max(1.))
                    .clamp(0.32, 0.68);
            }
            ui.painter().rect_filled(
                line,
                0.,
                ui.visuals().widgets.noninteractive.bg_stroke.color,
            );
            self.pane(ui, left, a);
            self.pane(ui, right, b);
        } else {
            self.pane(ui, self.active, rect);
        }
        let theme = self.tabs[self.active].cfg.view.theme.clone();
        for tab in &mut self.tabs {
            if tab.cfg.view.theme != theme {
                tab.switch_theme(&ctx, &theme);
            }
        }
    }
}

impl eframe::App for Workspace {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.show(ui);
    }
    fn on_exit(&mut self, gl: Option<&eframe::glow::Context>) {
        self.tabs[self.active].on_exit(gl);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::{kittest::Queryable as _, Harness};

    #[test]
    fn split_keeps_devices_filters_and_shortcuts_isolated() {
        let mut h = Harness::builder()
            .with_size(egui::vec2(1480., 820.))
            .with_accessibility_check(false)
            .build_eframe(|cc| Workspace::new(App::new_for_test(&cc.egui_ctx)));
        h.run();
        h.get_by_label(&tr!("split")).click();
        h.run();
        assert_eq!(h.state().split, Some((0, 1)));
        assert_eq!(h.state().tabs[0].transport, "adb");
        assert_eq!(h.state().tabs[1].transport, "hdc");
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::F);
        h.step();
        h.event(egui::Event::Text("tag:Network".into()));
        h.step();
        h.key_press(egui::Key::Enter);
        h.run();
        assert_eq!(h.state().tabs[1].ui.active_query(), "tag:Network");
        assert!(h.state().tabs[0].ui.active_query().is_empty());
        h.state_mut().select(0);
        h.state_mut().add(false);
        h.run();
        assert_eq!(h.state().split, Some((2, 1)));
        h.state_mut().begin_close(Closing::Tab(2));
        h.run();
        assert_eq!(h.state().tabs.len(), 2);
        assert!(h.state().split.is_none());
        assert_eq!(h.state().tabs[1].ui.active_query(), "tag:Network");
    }

    #[test]
    #[ignore = "Builds temporary mock command-line tools with rustc, no SDK or hardware required."]
    fn mobile_connector_smoke_test() {
        let base = std::env::temp_dir().join(format!(
            "halogcat mobile {} {}",
            std::process::id(),
            chrono::Utc::now().timestamp_micros()
        ));
        std::fs::create_dir(&base).unwrap();
        let tool = |name: &str| base.join(format!("{name}{}", std::env::consts::EXE_SUFFIX));
        let syslog = tool("idevicesyslog");
        assert!(std::process::Command::new("rustc")
            .args(["--edition=2021", "tests/fixtures/mobile_connector.rs", "-o"])
            .arg(&syslog)
            .status()
            .unwrap()
            .success());
        std::fs::copy(&syslog, tool("idevice_id")).unwrap();
        std::fs::copy(&syslog, tool("flutter")).unwrap();
        let mut a = App::new_for_test(&egui::Context::default());
        a.recording_directory_override = Some(base.clone());
        for (platform, connector) in [("ios", "ios"), ("sdk_flutter", "flutter")] {
            let config = a.cfg.transports.get_mut(connector).unwrap();
            config.bin = tool(&config.bin).to_string_lossy().into_owned();
            #[cfg(windows)]
            if connector == "flutter" {
                let batch = base.join("flutter.bat");
                std::fs::write(&batch, "@echo off\r\n\"%~dp0flutter.exe\" %*\r\n").unwrap();
                config.bin = batch.to_string_lossy().into_owned();
            }
            config.list_bin = config
                .list_bin
                .as_ref()
                .map(|bin| tool(bin).to_string_lossy().into_owned());
            a.select_platform(platform.into()).unwrap();
            super::super::tests::wait_until(|| {
                a.poll_device_refresh();
                a.device_refresh.is_none()
            });
            assert_eq!(a.devices, ["AA-001", "BB-002"], "{}", a.status);
            a.run_session();
            assert!(!a.capture.status().running);
            a.selected_device = "BB-002".into();
            a.poll_tools();
            a.run_session();
            assert!(a.capture.status().running, "{}", a.status);
            super::super::tests::wait_until(|| {
                a.poll_recording();
                a.capture.close_state().finished && a.model.read_recover().entries.len() == 2
            });
            assert!(a.capture.close_state().error.is_none(), "{}", a.status);
            let raw = std::fs::read_to_string(a.capture.status().path.unwrap()).unwrap();
            assert!(raw.contains("other"));
            a.ui.query_text = "framework:flutter".into();
            a.ui.apply_query(&mut a.cfg.filters.history);
            if connector == "ios" {
                a.ui.ios_process = Some("Runner".into());
            }
            let snap = a.capture.export_snapshot(a.ui.to_filter_spec()).unwrap();
            let output = base.join(format!("{connector}.txt"));
            assert_eq!(snap.export(&output).unwrap(), 1);
            assert_eq!(
                std::fs::read_to_string(output).unwrap().trim(),
                raw.lines().next().unwrap()
            );
        }
        drop(a);
        std::fs::remove_dir_all(base).unwrap();
    }

    #[test]
    #[ignore = "Requires both connectors. Captures 80 rows per target to temporary test files."]
    fn simultaneous_device_captures_pause_and_drain() {
        let ctx = egui::Context::default();
        let mut workspace = Workspace::new(App::new_for_test(&ctx));
        workspace.toggle_split();
        let root = std::env::temp_dir().join(format!(
            "halogcat-dual-{}-{}",
            std::process::id(),
            chrono::Utc::now().timestamp_micros()
        ));
        std::fs::create_dir(&root).unwrap();
        struct Temp(PathBuf);
        impl Drop for Temp {
            fn drop(&mut self) {
                if let Ok(files) = std::fs::read_dir(&self.0) {
                    for file in files.flatten() {
                        if file.file_name().to_string_lossy().starts_with("halogcat_")
                            && file.path().extension().is_some_and(|ext| ext == "log")
                        {
                            let _ = std::fs::remove_file(file.path());
                        }
                    }
                }
                let _ = std::fs::remove_dir(&self.0);
            }
        }
        let tmp = Temp(root);
        for t in &mut workspace.tabs {
            t.devices = transport::list_devices(t.transport_config().unwrap(), None).unwrap();
            assert_eq!(t.devices.len(), 1);
            t.poll_tools();
            t.recording_directory_override = Some(tmp.0.clone());
            t.selected_cmd = if t.transport == "adb" {
                "logcat -v threadtime -t 80"
            } else {
                "shell hilog -z 80"
            }
            .into();
        }
        for t in &mut workspace.tabs {
            t.run_session();
            assert!(t.capture.status().running);
        }
        workspace.tabs[0].toggle_pause();
        let deadline = std::time::Instant::now() + Duration::from_secs(12);
        let mut resumed = false;
        loop {
            for t in &mut workspace.tabs {
                t.poll_recording();
            }
            if !resumed && !workspace.tabs[1].model.read_recover().entries.is_empty() {
                assert!(workspace.tabs[0].model.read_recover().entries.is_empty());
                workspace.tabs[0].toggle_pause();
                resumed = true;
            }
            if resumed
                && workspace.tabs.iter().all(|t| {
                    let state = t.capture.test_state();
                    t.capture.close_state().finished
                        && !t.model.read_recover().entries.is_empty()
                        && state.preview_offset
                            == state
                                .recording
                                .as_ref()
                                .unwrap()
                                .written
                                .load(std::sync::atomic::Ordering::Acquire)
                })
            {
                break;
            }
            assert!(std::time::Instant::now() < deadline);
            thread::sleep(Duration::from_millis(5));
        }
        let paths: Vec<_> = workspace
            .tabs
            .iter()
            .map(|t| t.capture.status().path.unwrap().to_owned())
            .collect();
        assert_ne!(paths[0], paths[1]);
        for t in &workspace.tabs {
            assert!(t.capture.close_state().error.is_none());
            let m = t.model.read_recover();
            let parsed = m.entries.iter().filter(|r| !r.pid().is_empty()).count();
            assert!(parsed > 0);
            println!(
                "{}: {parsed} parsed, {} buffered",
                t.transport,
                m.entries.len()
            );
        }
        workspace.begin_close(Closing::Window);
        workspace.finish_close(&ctx);
        assert!(workspace.ready);
        drop(workspace);
        let directory = tmp.0.clone();
        drop(tmp);
        assert!(!directory.exists());
    }

    #[test]
    fn multiple_tabs_share_preview_budget() {
        let ctx = egui::Context::default();
        let mut app = App::new_for_test(&ctx);
        let total = app.preview_budget();
        app.cache_divisor = 2;
        assert_eq!(app.preview_budget() * 2, total);
    }
}
