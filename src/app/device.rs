//! Short connector operations are isolated from the capture pipes and UI thread.
use super::*;
use crate::query::{Bindings, Processes};
use std::collections::{BTreeSet, HashMap};
use std::time::Instant;

#[derive(Default)]
pub(super) struct Device {
    target: Option<(String, String)>,
    pending: Option<Receiver<(Action, Result<String, String>)>>,
    apps: Vec<String>,
    pub(super) processes: Processes,
    search: String,
    refresh_at: Option<Instant>,
    age_at: Option<Instant>,
    output: String,
    tools: bool,
    confirm_stop: bool,
    detail: Option<String>,
    reconnect: bool,
    armed: bool,
    retry_at: Option<Instant>,
    retry_probe: Option<Receiver<bool>>,
}

#[derive(Copy, Clone, PartialEq, Eq)]
enum Action {
    Apps,
    Processes,
    Info,
    Battery,
    Inspect,
    Stop,
    List,
}

fn valid_package(value: &str) -> bool {
    !value.is_empty()
        && !value.starts_with('-')
        && value
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
}

impl Action {
    fn args(self, android: bool, app: &str) -> Option<Vec<String>> {
        if matches!(self, Self::Inspect | Self::Stop) && !valid_package(app) {
            return None;
        }
        let cmd = match (self, android) {
            (Self::Apps, true) => "pm list packages",
            (Self::Apps, false) => "bm dump -a",
            (Self::Processes | Self::List, _) => "ps -A -o PID,NAME",
            (Self::Info, true) => "getprop",
            (Self::Info, false) => "param get const.product.model",
            (Self::Battery, true) => "dumpsys battery",
            (Self::Battery, false) => "hidumper -s BatteryService",
            (Self::Inspect, true) => "dumpsys package",
            (Self::Inspect, false) => "bm dump -n",
            (Self::Stop, true) => "am force-stop",
            (Self::Stop, false) => "aa force-stop",
        };
        let mut args = vec!["shell".to_owned()];
        args.extend(cmd.split_whitespace().map(str::to_owned));
        if matches!(self, Self::Inspect | Self::Stop) {
            args.push(app.into());
        }
        Some(args)
    }
}

fn packages(text: &str) -> Vec<String> {
    text.lines()
        .map(str::trim)
        .map(|s| s.strip_prefix("package:").unwrap_or(s))
        .filter(|s| valid_package(s))
        .map(str::to_owned)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

fn processes(text: &str) -> HashMap<String, String> {
    text.lines()
        .filter_map(|line| {
            let mut fields = line.split_whitespace();
            let pid = fields.next()?;
            pid.parse::<u32>().ok()?;
            Some((pid.to_owned(), fields.next()?.to_owned()))
        })
        .collect()
}

impl Device {
    pub(super) fn capture_started(&mut self) {
        self.armed = true;
        self.retry_probe = None;
        self.refresh_at = None;
        self.retry_at = Some(Instant::now() + Duration::from_secs(4));
    }
    pub(super) fn cancel_retry(&mut self) {
        self.armed = false;
        self.retry_probe = None;
    }
}

impl App {
    pub(super) fn online_target(&self) -> Option<(String, String)> {
        if !matches!(self.transport.as_str(), "adb" | "hdc" | "ios" | "flutter") {
            return None;
        }
        let d = if self.selected_device.is_empty() {
            if self.devices.len() != 1 {
                return None;
            }
            self.devices.first()?
        } else {
            self.devices.iter().find(|d| **d == self.selected_device)?
        };
        if d.is_empty()
            || d.contains(" (")
            || (self.transport == "ios"
                && (d.starts_with('-') || d.chars().any(char::is_whitespace)))
        {
            return None;
        }
        Some((self.transport.clone(), d.clone()))
    }

    fn device_action(&mut self, action: Action) {
        if !matches!(self.transport.as_str(), "adb" | "hdc") || self.device.pending.is_some() {
            return;
        }
        let Some((kind, serial)) = self.online_target() else {
            self.status = tr!("pick_target");
            return;
        };
        if self.device.target.as_ref() != Some(&(kind.clone(), serial.clone())) {
            return;
        }
        let Some(config) = self.transport_config() else {
            return;
        };
        let Some(args) = action.args(kind == "adb", &self.ui.bindings.mine) else {
            self.status = tr!("pick_app");
            return;
        };
        let ctx = self.ctx.clone();
        let (tx, rx) = bounded(1);
        if let Err(e) = thread::Builder::new()
            .name("device-command".into())
            .spawn(move || {
                let result =
                    transport::device_output(&config, &serial, &args).map_err(|e| e.to_string());
                let _ = tx.send((action, result));
                ctx.request_repaint();
            })
        {
            self.status = e.to_string();
            return;
        }
        self.device.pending = Some(rx);
    }

    pub(super) fn poll_tools(&mut self) {
        let target = self.online_target();
        let mut dirty = false;
        let live = self.capture.status().running;
        if target != self.device.target {
            if self.device.target.is_some()
                && self.model.read_recover().file_path.is_none()
                && self.ui.ios_process.take().is_some()
            {
                dirty = true;
            }
            self.device = Device {
                target,
                armed: live && self.device.armed,
                reconnect: self.device.reconnect,
                ..Default::default()
            };
            dirty |= self.ui.query.as_ref().is_some_and(|q| q.uses_processes);
            self.ui.bindings = Bindings::default();
        }
        let now = Instant::now();
        if let Some(rx) = &self.device.pending {
            match rx.try_recv() {
                Err(crossbeam_channel::TryRecvError::Empty) => {}
                Err(_) => {
                    self.device.pending = None;
                    self.status = tr!("tool_failed");
                }
                Ok((action, result)) => {
                    self.device.pending = None;
                    match result {
                        Err(err) => {
                            self.status = err.clone();
                            self.device.output = err;
                        }
                        Ok(text) => match action {
                            Action::Apps => {
                                self.device.apps = packages(&text);
                                if self.device.apps.is_empty() {
                                    self.status = tr!("no_apps");
                                }
                            }
                            Action::Processes | Action::List => {
                                let map = processes(&text);
                                if action == Action::List {
                                    self.device.output = text;
                                }
                                if map.is_empty() {
                                    self.status = tr!("tool_failed");
                                } else if map != *self.device.processes {
                                    self.device.processes = Arc::new(map);
                                    // Retain exited processes during the current recording.
                                    // A new process with the same PID supersedes its old name.
                                    let old = &mut self.ui.bindings.processes;
                                    if self.model.read_recover().file_path.is_none()
                                        && self
                                            .device
                                            .processes
                                            .iter()
                                            .any(|(pid, name)| old.get(pid) != Some(name))
                                    {
                                        let cache = Arc::make_mut(old);
                                        if cache.len() > 8192 {
                                            cache.clear();
                                        }
                                        cache.extend(
                                            self.device
                                                .processes
                                                .iter()
                                                .map(|(k, v)| (k.clone(), v.clone())),
                                        );
                                        dirty = self
                                            .ui
                                            .query
                                            .as_ref()
                                            .is_some_and(|q| q.uses_processes);
                                    }
                                }
                            }
                            _ => {
                                self.device.output = if text.trim().is_empty() {
                                    tr!("command_done")
                                } else {
                                    text
                                }
                            }
                        },
                    }
                }
            }
        }
        if live
            && matches!(self.transport.as_str(), "adb" | "hdc")
            && self.device.target.is_some()
            && self.device.pending.is_none()
            && self.device.refresh_at.is_none_or(|t| now >= t)
        {
            self.device.refresh_at = Some(now + Duration::from_secs(5));
            self.device_action(Action::Processes);
        }
        if live
            && !self.capture.status().paused
            && self.ui.query.as_ref().is_some_and(|q| q.uses_age)
            && self.device.age_at.is_none_or(|t| now >= t)
        {
            self.ui.bindings.now = Some(chrono::Local::now().naive_local());
            self.device.age_at = Some(now + Duration::from_secs(1));
            dirty = true;
        }
        if dirty {
            self.ui.bind_query();
            self.notify_filter();
        }
        if self.device.reconnect && self.device.armed && !self.closing && !live {
            self.poll_reconnect(now);
        } else {
            self.device.retry_probe = None;
        }
    }

    // Probe the original serial before opening a new recording. The device
    // picker can be stale after an unplug and must never select a replacement.
    fn poll_reconnect(&mut self, now: Instant) {
        self.ctx.request_repaint_after(Duration::from_secs(1));
        let Some((kind, serial)) = &self.device.target else {
            return;
        };
        if self.transport != *kind || self.selected_device != *serial || !self.capture.retryable() {
            return;
        }
        if let Some(rx) = &self.device.retry_probe {
            let online = match rx.try_recv() {
                Err(crossbeam_channel::TryRecvError::Empty) => return,
                Ok(online) => online,
                Err(_) => false,
            };
            self.device.retry_probe = None;
            if online {
                self.run_session();
            }
            return;
        }
        if self.device.retry_at.is_some_and(|t| t > now) {
            return;
        }
        self.device.retry_at = Some(now + Duration::from_secs(4));
        let Some(config) = self.transport_config() else {
            return;
        };
        let serial = serial.clone();
        let (tx, rx) = bounded(1);
        let ctx = self.ctx.clone();
        match thread::Builder::new()
            .name("reconnect".into())
            .spawn(move || {
                let present = transport::list_devices(config, None)
                    .is_ok_and(|devices| devices.contains(&serial));
                let _ = tx.send(present);
                ctx.request_repaint();
            }) {
            Ok(_) => self.device.retry_probe = Some(rx),
            Err(err) => self.status = err.to_string(),
        }
    }

    pub(super) fn clear_app_selection(&mut self) {
        if !self.ui.bindings.mine.is_empty() || self.ui.query.as_ref().is_some_and(|q| q.uses_mine)
        {
            self.choose_app(String::new());
        }
        self.device.tools = false;
        self.device.confirm_stop = false;
    }

    fn choose_app(&mut self, name: String) {
        self.ui.bindings.mine = name;
        self.device.confirm_stop = false;
        let current = self.ui.active_query();
        let new_text = if self.ui.bindings.mine.is_empty() {
            if current == "package:mine" {
                Some(String::new())
            } else {
                current
                    .strip_prefix("package:mine & (")
                    .and_then(|s| s.strip_suffix(')'))
                    .map(str::to_owned)
            }
        } else if current.is_empty() {
            Some("package:mine".to_owned())
        } else if !current.to_ascii_lowercase().contains("package:mine") {
            Some(format!("package:mine & ({current})"))
        } else {
            None
        };
        if let Some(text) = new_text {
            self.ui.query_text = text;
            self.ui.apply_query(&mut self.cfg.filters.history);
        }
        self.ui.bind_query();
        self.notify_filter();
        if !self.ui.bindings.mine.is_empty() && self.device.processes.is_empty() {
            self.device_action(Action::Processes);
        }
    }

    fn process_picker(&mut self, ui: &mut egui::Ui) {
        let before = self.ui.ios_process.clone();
        egui::ComboBox::from_id_salt("ios_process")
            .selected_text(before.clone().unwrap_or_else(|| tr!("all_processes")))
            .width(156.)
            .show_ui(ui, |ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.device.search)
                        .hint_text(tr!("process_search")),
                );
                if ui
                    .selectable_value(&mut self.ui.ios_process, None, tr!("all_processes"))
                    .clicked()
                {
                    ui.close();
                }
                let model = self.model.read_recover();
                let search = self.device.search.to_lowercase();
                let processes: BTreeSet<_> = model
                    .entries
                    .iter()
                    .rev()
                    .take(10000)
                    .map(|e| e.field("process"))
                    .filter(|p| !p.is_empty())
                    .collect();
                egui::ScrollArea::vertical()
                    .max_height(260.)
                    .show(ui, |ui| {
                        for name in processes {
                            if (search.is_empty() || name.to_lowercase().contains(&search))
                                && ui
                                    .selectable_label(before.as_deref() == Some(name), name)
                                    .clicked()
                            {
                                self.ui.ios_process = Some(name.into());
                                ui.close();
                            }
                        }
                    });
            })
            .response
            .on_hover_text(tr!("process_hint"));
        if self.ui.ios_process != before {
            self.notify_filter();
        }
    }

    fn app_picker(&mut self, ui: &mut egui::Ui) {
        let mut action = None;
        let mut change = None;
        let online = self.device.target.is_some();
        let caption = if self.ui.bindings.mine.is_empty() {
            if self.ui.query.as_ref().is_some_and(|q| q.uses_mine) {
                tr!("need_app")
            } else {
                tr!("pick_app")
            }
        } else {
            self.ui.bindings.mine.clone()
        };
        let combo = egui::ComboBox::from_id_salt("applications")
            .width(198.0)
            .selected_text(caption)
            .show_ui(ui, |ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.device.search)
                        .hint_text(tr!("app_search")),
                );
                ui.horizontal(|ui| {
                    if ui.button(tr!("all_apps")).clicked() {
                        change = Some(String::new());
                        ui.close();
                    }
                    if ui
                        .add_enabled(
                            online && self.device.pending.is_none(),
                            egui::Button::new(tr!("load_apps")),
                        )
                        .clicked()
                    {
                        action = Some(Action::Apps);
                    }
                });
                if !online {
                    ui.label(tr!("pick_target"));
                }
                if self.device.pending.is_some() {
                    ui.spinner();
                }
                let search = self.device.search.to_lowercase();
                let running: BTreeSet<_> = self
                    .device
                    .processes
                    .values()
                    .map(|n| n.split(':').next().unwrap_or(""))
                    .filter(|s| s.contains('.') && valid_package(s))
                    .collect();
                let items: Vec<_> = running
                    .iter()
                    .copied()
                    .chain(
                        self.device
                            .apps
                            .iter()
                            .map(String::as_str)
                            .filter(|n| !running.contains(n)),
                    )
                    .filter(|s| search.is_empty() || s.to_lowercase().contains(&search))
                    .collect();
                egui::ScrollArea::vertical().max_height(270.0).show_rows(
                    ui,
                    ui.spacing().interact_size.y,
                    items.len(),
                    |ui, range| {
                        for &app in &items[range] {
                            let label = if running.contains(app) {
                                format!("● {app}")
                            } else {
                                app.to_owned()
                            };
                            if ui
                                .selectable_label(self.ui.bindings.mine == app, label)
                                .clicked()
                            {
                                change = Some(app.to_owned());
                                ui.close();
                            }
                        }
                    },
                );
            });
        if combo.response.clicked() && self.device.apps.is_empty() && online {
            action = Some(Action::Apps);
        }
        ui.toggle_value(&mut self.device.tools, tr!("tools"));
        if let Some(name) = change {
            self.choose_app(name);
        }
        if let Some(action) = action {
            self.device_action(action);
        }
    }

    pub(super) fn device_bar(&mut self, ui: &mut egui::Ui) {
        let mut stack = None;
        let running = self.capture.status().running;
        ui.horizontal_wrapped(|ui| {
            match self.transport.as_str() {
                "adb" | "hdc" => {
                    self.app_picker(ui);
                    self.wifi_buttons(ui);
                }
                "ios" => self.process_picker(ui),
                "flutter" => {
                    ui.weak(tr!("sdk_source"));
                }
                _ => {}
            }
            if matches!(self.transport.as_str(), "adb" | "ios" | "hdc") {
                let before = self.ui.flutter;
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.;
                    ui.selectable_value(&mut self.ui.flutter, None, tr!("mode_all"));
                    ui.selectable_value(&mut self.ui.flutter, Some(false), "Native");
                    ui.selectable_value(&mut self.ui.flutter, Some(true), "Flutter");
                })
                .response
                .on_hover_text(tr!("mode_hint"));
                if before != self.ui.flutter {
                    self.notify_filter();
                }
            }
            if ui.button("↑").on_hover_text(tr!("prev_stack")).clicked() {
                stack = Some(false);
            }
            if ui.button("↓").on_hover_text(tr!("next_stack")).clicked() {
                stack = Some(true);
            }
            if ui
                .add_enabled(
                    self.selection_cursor.is_some(),
                    egui::Button::new(tr!("detail")),
                )
                .clicked()
            {
                self.show_detail();
            }
            ui.checkbox(&mut self.device.reconnect, tr!("reconnect"))
                .on_hover_text(tr!("reconnect_hint"));
            if self.device.pending.is_some() {
                ui.spinner();
            }
            if running {
                let m = self.model.read_recover();
                ui.weak(format!(
                    "{:.1} / {} MiB",
                    m.estimated_bytes as f64 / 1048576.,
                    self.preview_budget() / 1048576
                ));
            }
        });
        if let Some(direction) = stack {
            self.jump_stack(direction);
        }
    }

    pub(super) fn tool_windows(&mut self, ctx: &egui::Context) {
        if self.device.tools {
            let mut open = true;
            let mut action = None;
            let serial = self
                .device
                .target
                .as_ref()
                .map(|(_, id)| id.clone())
                .unwrap_or_else(|| tr!("pick_target"));
            egui::Window::new(format!("{} · {serial}", tr!("tools")))
                .id(self.id("device_tools"))
                .default_width(500.)
                .open(&mut open)
                .show(ctx, |ui| {
                    ui.label(format!("{}  {}", self.transport, self.ui.bindings.mine));
                    ui.add_enabled_ui(
                        self.device.target.is_some() && self.device.pending.is_none(),
                        |ui| {
                            ui.horizontal_wrapped(|ui| {
                                for (label, cmd) in [
                                    (tr!("device_info"), Action::Info),
                                    (tr!("battery"), Action::Battery),
                                    (tr!("processes"), Action::List),
                                    (tr!("app_info"), Action::Inspect),
                                ] {
                                    if ui
                                        .add_enabled(
                                            cmd != Action::Inspect
                                                || !self.ui.bindings.mine.is_empty(),
                                            egui::Button::new(label),
                                        )
                                        .clicked()
                                    {
                                        action = Some(cmd);
                                    }
                                }
                                if ui
                                    .add_enabled(
                                        !self.ui.bindings.mine.is_empty(),
                                        egui::Button::new(tr!("force_stop")),
                                    )
                                    .clicked()
                                {
                                    self.device.confirm_stop = true;
                                }
                            });
                            if self.device.confirm_stop {
                                ui.colored_label(
                                    ui.visuals().warn_fg_color,
                                    format!(
                                        "{} {} / {} ?",
                                        tr!("force_stop"),
                                        serial,
                                        self.ui.bindings.mine
                                    ),
                                );
                                ui.horizontal(|ui| {
                                    if ui.button(tr!("force_stop_confirm")).clicked() {
                                        action = Some(Action::Stop);
                                        self.device.confirm_stop = false;
                                    }
                                    if ui.button(tr!("cancel_action")).clicked() {
                                        self.device.confirm_stop = false;
                                    }
                                });
                            }
                        },
                    );
                    if self.device.pending.is_some() {
                        ui.spinner();
                    }
                    output(ui, &self.device.output);
                });
            self.device.tools = open;
            if !open {
                self.device.confirm_stop = false;
            }
            if let Some(action) = action {
                self.device_action(action);
            }
        }
        if let Some(text) = &self.device.detail {
            let mut open = true;
            egui::Window::new(tr!("detail"))
                .id(self.id("row_details"))
                .open(&mut open)
                .default_width(570.)
                .show(ctx, |ui| output(ui, text));
            if !open {
                self.device.detail = None;
            }
        }
    }

    pub(super) fn show_detail(&mut self) {
        let m = self.model.read_recover();
        if let Some(row) = self
            .selection_cursor
            .and_then(|i| m.filtered.get(i))
            .and_then(|&i| m.entries.get(i as usize))
        {
            self.device.detail = Some(format!(
                "{}  {}  PID {}  TID {}\n\n{}",
                self.ui.bindings.package(row),
                self.ui.bindings.process(row),
                row.pid(),
                row.tid(),
                row.raw()
            ));
        }
    }

    pub(super) fn jump_stack(&mut self, forward: bool) {
        let m = self.model.read_recover();
        let len = m.filtered.len();
        if len == 0 {
            self.status = tr!("no_stack");
            return;
        }
        let start = self
            .selection_cursor
            .unwrap_or(if forward { len - 1 } else { 0 })
            .min(len - 1);
        let hit = (1..=len)
            .map(|n| {
                if forward {
                    (start + n) % len
                } else {
                    (start + len - n) % len
                }
            })
            .find(|&row| crate::query::stack_frame(&m.entries[m.filtered[row] as usize]));
        drop(m);
        if let Some(row) = hit {
            self.select_filtered_row_with_len(row, len);
            self.auto_scroll = false;
            if self.device.detail.is_some() {
                self.show_detail();
            }
        } else {
            self.status = tr!("no_stack");
        }
    }
}

fn output(ui: &mut egui::Ui, text: &str) {
    if ui.button(tr!("copy_result")).clicked() {
        ui.ctx().copy_text(text.to_owned());
    }
    egui::ScrollArea::both().max_height(360.).show(ui, |ui| {
        ui.add(egui::Label::new(egui::RichText::new(text).monospace()).selectable(true));
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn app_list_and_device_arguments_are_platform_specific() {
        assert_eq!(
            packages("ID: 100:\n com.example\ncom.example\n"),
            ["com.example"]
        );
        assert_eq!(
            packages("package:com.foo\npackage:com.bar\n"),
            ["com.bar", "com.foo"]
        );
        assert_eq!(
            processes("PID NAME\n  123 com.example:worker\n")["123"],
            "com.example:worker"
        );
        assert!(Action::Stop.args(false, "abc;reboot").is_none());
        assert_eq!(
            Action::Stop.args(true, "com.demo").unwrap(),
            ["shell", "am", "force-stop", "com.demo"]
        );
        assert_eq!(
            Action::Stop.args(false, "com.demo").unwrap(),
            ["shell", "aa", "force-stop", "com.demo"]
        );
    }
    #[test]
    fn stack_navigation_wraps_and_reads_only_filtered_rows() {
        let mut a = App::new_for_test(&egui::Context::default());
        {
            let mut m = a.model.write_recover();
            for s in [
                "hello",
                "at app.Main.run(Main.java:1)",
                "at app.Other.hidden(Other.java:2)",
                "Caused by: demo",
            ] {
                m.append(
                    crate::parser::parse_line(format!("12-05 10:02:00.000 100 200 E Network: {s}"))
                        .0,
                );
            }
        }
        a.ui.query_text = "-message:hidden".to_owned();
        a.ui.apply_query(&mut a.cfg.filters.history);
        a.notify_filter();
        let end = Instant::now() + Duration::from_secs(4);
        while a.model.read_recover().filtered != [0, 1, 3] {
            assert!(Instant::now() < end);
            thread::sleep(Duration::from_millis(5));
        }
        a.jump_stack(true);
        assert_eq!(a.selection_cursor, Some(1));
        a.jump_stack(false);
        assert_eq!(a.selection_cursor, Some(2));
        a.show_detail();
        assert!(a.device.detail.as_ref().unwrap().contains("Caused by"));
        assert!(!a.auto_scroll);
    }
    #[test]
    fn switching_devices_invalidates_process_bindings_and_old_results() {
        let mut a = App::new_for_test(&egui::Context::default());
        a.devices = vec!["a".into(), "b".into()];
        assert!(a.online_target().is_none());
        a.selected_device = "a".into();
        a.poll_tools();
        let (tx, rx) = bounded(1);
        a.device.pending = Some(rx);
        a.ui.bindings.mine = "com.example".into();
        tx.send((Action::Processes, Ok("10 com.example".into())))
            .unwrap();
        a.selected_device = "b".into();
        a.poll_tools();
        assert!(a.ui.bindings.processes.is_empty());
        assert!(a.ui.bindings.mine.is_empty());
    }

    #[test]
    fn reconnect_skips_offline_device_and_cancels_pending_probe_on_stop() {
        let mut a = App::new_for_test(&egui::Context::default());
        a.selected_device = "a".into();
        a.devices = vec!["a".into()];
        a.poll_tools();
        a.device.reconnect = true;
        a.device.capture_started();
        let (tx, rx) = bounded(1);
        a.device.retry_probe = Some(rx);
        tx.send(false).unwrap();
        a.poll_tools();
        assert!(a.device.retry_probe.is_none());
        assert!(a.capture.status().path.is_none());
        let (tx, rx) = bounded(1);
        a.device.retry_probe = Some(rx);
        tx.send(true).unwrap();
        a.stop_session();
        a.poll_tools();
        assert!(a.device.retry_probe.is_none());
        assert!(!a.device.armed);
        assert!(a.capture.status().path.is_none());
    }

    #[test]
    #[ignore = "Needs both devices. Reads only small samples, never saves log text."]
    fn two_live_sources_with_apps_and_processes() {
        let hosts = crate::transport::default_transports();
        std::thread::scope(|scope| {
            for name in ["adb", "hdc"] {
                let host = &hosts[name];
                scope.spawn(move || {
                    let devices = transport::list_devices(host, None).unwrap();
                    assert_eq!(devices.len(), 1);
                    let serial = &devices[0];
                    let android = name == "adb";
                    let read = |args: Vec<String>| transport::device_output(host, serial, &args).unwrap();
                    let apps = packages(&read(Action::Apps.args(android, "").unwrap()));
                    let map = processes(&read(Action::Processes.args(android, "").unwrap()));
                    let (platform, cmd, args) = if android {
                        ("android", "logcat -v threadtime", "logcat -v threadtime -t 80")
                    } else {
                        ("harmonyos", "shell hilog", "shell hilog -z 80")
                    };
                    let parser = crate::platform::Parser::compile(
                        &crate::parser::default_platforms(), platform, cmd
                    ).unwrap();
                    let text = read(args.split_whitespace().map(str::to_owned).collect());
                    let mut query = crate::query::Query::compile("process~:.+").unwrap().unwrap();
                    let app_count = apps.len();
                    let count = map.len();
                    query.bind(&Bindings { processes: Arc::new(map), ..Default::default() });
                    let matches = text.lines()
                        .map(|line| parser.parse(line.to_owned(), LogFormat::Unknown).0)
                        .filter(|row| query.matches(row)).count();
                    println!("{platform}: {app_count} apps, {count} processes, {matches} rows with process names");
                    assert!(app_count > 0 && count > 0 && matches > 0);
                });
            }
        });
    }
}
