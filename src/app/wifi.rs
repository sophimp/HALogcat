//! Wireless setup is scoped to one tab. Connector calls never run on the UI thread.
use super::*;
use std::net::{Ipv4Addr, SocketAddrV4};

#[derive(Default)]
pub(super) struct Wifi {
    pub(super) open: bool,
    services: Vec<Service>,
    address: String,
    pairing: String,
    pin: String,
    status: String,
    pending: Option<Receiver<Result<Outcome, String>>>,
}
impl Wifi {
    pub(super) fn busy(&self) -> bool {
        self.pending.is_some()
    }
}

enum Action {
    Usb(String),
    Connect(String),
    Pair(String, String, String),
    Disconnect(String),
    Discover,
}
enum Outcome {
    Connected(String, Vec<String>),
    Removed(Vec<String>),
    Paired,
    Services(Vec<Service>),
}
struct Service {
    name: String,
    pairing: bool,
    address: SocketAddrV4,
}

fn endpoint(text: &str) -> Result<SocketAddrV4> {
    text.trim()
        .parse::<SocketAddrV4>()
        .ok()
        .filter(|a| {
            a.port() != 0
                && !a.ip().is_unspecified()
                && !a.ip().is_multicast()
                && !a.ip().is_broadcast()
        })
        .ok_or_else(|| anyhow!(tr!("wifi_address_error")))
}

fn services(text: &str) -> Vec<Service> {
    text.lines()
        .filter_map(|line| {
            let mut fields = line.split_whitespace();
            let name = fields.next()?.to_owned();
            let kind = fields.next()?;
            let pairing = if kind.starts_with("_adb-tls-pairing._tcp") {
                true
            } else if kind.starts_with("_adb-tls-connect._tcp") {
                false
            } else {
                return None;
            };
            Some(Service {
                name,
                pairing,
                address: endpoint(fields.next()?).ok()?,
            })
        })
        .collect()
}

fn is_network(id: &str) -> bool {
    endpoint(id).is_ok() || id.contains("._adb-tls-connect._tcp")
}

fn usb_candidate(serial: &str) -> bool {
    !serial.is_empty()
        && !serial.starts_with('-')
        && !serial.contains(':')
        && !serial.starts_with("emulator-")
        && !serial.contains("._adb-")
        && !serial.chars().any(char::is_whitespace)
}

fn wlan_ip(text: &str) -> Option<Ipv4Addr> {
    let mut wlan = false;
    for line in text.lines() {
        let words: Vec<_> = line.split_whitespace().collect();
        if words.first().is_some_and(|s| s.starts_with("wlan")) {
            wlan = true;
        } else if !line.starts_with(char::is_whitespace) {
            wlan = words.get(1).is_some_and(|s| s.starts_with("wlan"));
        }
        if !wlan && !words.iter().any(|s| s.starts_with("wlan")) {
            continue;
        }
        for pair in words.windows(2) {
            if matches!(pair[0], "inet" | "src") {
                if let Ok(ip) = pair[1]
                    .trim_start_matches("addr:")
                    .split('/')
                    .next()?
                    .parse::<Ipv4Addr>()
                {
                    if !ip.is_loopback() && !ip.is_unspecified() {
                        return Some(ip);
                    }
                }
            }
        }
    }
    None
}

struct Connector {
    config: TransportConfig,
    adb: bool,
}
impl Connector {
    fn host(&self, args: &[&str]) -> Result<String> {
        transport::host_output(&self.config, args, None)
    }
    fn device(&self, id: &str, args: &[&str]) -> Result<String> {
        let argv: Vec<_> = args.iter().map(|s| s.to_string()).collect();
        transport::device_output(&self.config, id, &argv)
    }
    fn list(&self) -> Result<Vec<String>> {
        transport::list_devices(&self.config, None)
    }
    fn discover(&self) -> Result<Vec<Service>> {
        Ok(services(&self.host(&["mdns", "services"])?))
    }
    fn connect(&self, addr: SocketAddrV4, restarting: bool) -> Result<Outcome> {
        let id = addr.to_string();
        let mut message = String::new();
        let attempts = if restarting { 4 } else { 1 };
        for n in 0..attempts {
            if restarting {
                thread::sleep(Duration::from_millis(500 + 300 * n));
            }
            let result = self.host(&[if self.adb { "connect" } else { "tconn" }, &id]);
            message = match result {
                Ok(s) => s,
                Err(e) if !restarting => return Err(e),
                Err(e) => e.to_string(),
            };
            // ADB can return exit status 0 on connection refusal. Trust only a
            // ready device entry, never the localized human-readable output.
            for _ in 0..4 {
                let list = self.list()?;
                if list.contains(&id) {
                    return Ok(Outcome::Connected(id, list));
                }
                thread::sleep(Duration::from_millis(220));
            }
        }
        Err(anyhow!(
            "{} {id} · {}",
            tr!("wifi_verify_error"),
            message.trim()
        ))
    }
    fn usb(&self, selected: &str) -> Result<Outcome> {
        let list = self.list()?;
        let candidates: Vec<_> = list.iter().filter(|s| usb_candidate(s)).collect();
        let id = match candidates.as_slice() {
            [one] if selected.is_empty() || selected == one.as_str() => one.as_str(),
            _ if usb_candidate(selected) && list.iter().any(|s| s == selected) => selected,
            _ => return Err(anyhow!(tr!("wifi_select_usb"))),
        };
        let ip = [
            &["shell", "ip", "addr"][..],
            &["shell", "ip", "route"],
            &["shell", "ifconfig"],
        ]
        .iter()
        .find_map(|args| self.device(id, args).ok().and_then(|s| wlan_ip(&s)))
        .ok_or_else(|| anyhow!(tr!("wifi_no_ip")))?;
        if self.adb {
            // Reuse wireless debugging when already enabled, without opening a legacy port.
            if let Some(port) = self
                .device(id, &["shell", "getprop", "service.adb.tls.port"])
                .ok()
                .and_then(|s| s.trim().parse::<u16>().ok())
                .filter(|p| *p != 0)
            {
                return self.connect(SocketAddrV4::new(ip, port), false);
            }
        }
        let port = if self.adb { 5555 } else { 8710 };
        let addr = SocketAddrV4::new(ip, port);
        if list.contains(&addr.to_string()) {
            return Ok(Outcome::Connected(addr.to_string(), list));
        }
        let command = if self.adb {
            self.device(id, &["tcpip", "5555"])
        } else {
            self.device(id, &["tmode", "port", "8710"])
        };
        // A daemon restart may itself terminate the USB command.
        match (command, self.connect(addr, true)) {
            (Err(e), Err(connect)) => Err(anyhow!("{e} · {connect}")),
            (_, result) => result,
        }
    }
    fn run(&self, action: Action) -> Result<Outcome> {
        match action {
            Action::Usb(id) => self.usb(&id),
            Action::Connect(addr) => self.connect(endpoint(&addr)?, false),
            Action::Discover if self.adb => Ok(Outcome::Services(self.discover()?)),
            Action::Disconnect(id) if is_network(&id) => {
                if self.adb {
                    self.host(&["disconnect", &id])?;
                } else {
                    self.host(&["tconn", &id, "-remove"])?;
                }
                for _ in 0..5 {
                    let list = self.list()?;
                    if !list.iter().any(|s| transport::device_serial(s) == id) {
                        return Ok(Outcome::Removed(list));
                    }
                    thread::sleep(Duration::from_millis(200));
                }
                Err(anyhow!(tr!("wifi_remove_error")))
            }
            Action::Pair(pairing, pin, connect) if self.adb => {
                let addr = endpoint(&pairing)?;
                if pin.len() != 6 || !pin.bytes().all(|b| b.is_ascii_digit()) {
                    return Err(anyhow!(tr!("wifi_pin_error")));
                }
                let target = if connect.trim().is_empty() {
                    None
                } else {
                    Some(endpoint(&connect)?)
                };
                if target.is_some_and(|t| t.ip() != addr.ip() || t.port() == addr.port()) {
                    return Err(anyhow!(tr!("wifi_pair_ports")));
                }
                let reply =
                    transport::host_output(&self.config, &["pair", &addr.to_string()], Some(&pin))?;
                if !reply.contains("Successfully paired") {
                    return Err(anyhow!("{} {}", tr!("wifi_pair_failed"), reply.trim()));
                }
                if let Some(target) = target {
                    return self
                        .connect(target, false)
                        .map_err(|e| anyhow!("{} {e}", tr!("wifi_paired")));
                }
                for _ in 0..3 {
                    thread::sleep(Duration::from_millis(400));
                    let discovered = self.discover().unwrap_or_default();
                    if let Some(service) = discovered
                        .iter()
                        .find(|s| !s.pairing && s.address.ip() == addr.ip())
                    {
                        let alias = format!("{}._adb-tls-connect._tcp", service.name);
                        let list = self.list()?;
                        if let Some(id) = list.iter().find(|id| id.trim_end_matches('.') == alias) {
                            return Ok(Outcome::Connected(id.clone(), list));
                        }
                        return self
                            .connect(service.address, false)
                            .map_err(|e| anyhow!("{} {e}", tr!("wifi_paired")));
                    }
                }
                Ok(Outcome::Paired)
            }
            _ => Err(anyhow!(tr!("wifi_address_error"))),
        }
    }
}

impl App {
    fn start_wifi(&mut self, action: Action) {
        if self.wifi.busy() || self.capture.status().running || self.closing {
            return;
        }
        let Some(config) = self.transport_config() else {
            return;
        };
        let worker = Connector {
            config,
            adb: self.transport == "adb",
        };
        let (tx, rx) = bounded(1);
        let ctx = self.ctx.clone();
        if !matches!(action, Action::Discover) {
            self.device.cancel_retry();
        }
        self.wifi.open = true;
        self.wifi.status = tr!("wifi_wait");
        match thread::Builder::new()
            .name("wireless".into())
            .spawn(move || {
                let result = worker.run(action).map_err(|e| e.to_string());
                let _ = tx.send(result);
                ctx.request_repaint();
            }) {
            Ok(_) => self.wifi.pending = Some(rx),
            Err(e) => self.wifi.status = e.to_string(),
        }
    }
    pub(super) fn poll_wifi(&mut self) {
        let Some(rx) = self.wifi.pending.as_ref() else {
            return;
        };
        let outcome = match rx.try_recv() {
            Err(crossbeam_channel::TryRecvError::Empty) => return,
            Err(_) => Err(tr!("tool_failed")),
            Ok(v) => v,
        };
        self.wifi.pending = None;
        self.wifi.status = match outcome {
            Ok(Outcome::Connected(id, list)) => {
                self.device_refresh = None;
                self.devices = list;
                self.selected_device = id.clone();
                self.wifi.services.clear();
                self.wifi.pairing.clear();
                self.wifi.pin.clear();
                if endpoint(&id).is_ok() {
                    self.wifi.address = id.clone();
                }
                format!("{} {id}", tr!("wifi_ready"))
            }
            Ok(Outcome::Removed(list)) => {
                self.device_refresh = None;
                self.apply_devices_result(Ok(list));
                tr!("wifi_removed")
            }
            Ok(Outcome::Paired) => {
                self.refresh_devices(self.ctx.clone());
                tr!("wifi_paired")
            }
            Ok(Outcome::Services(items)) => {
                self.wifi.services = items;
                if self.wifi.services.is_empty() {
                    tr!("wifi_none")
                } else {
                    tr!("wifi_choose")
                }
            }
            Err(e) => e,
        };
        self.status = self.wifi.status.clone();
    }
    pub(super) fn wifi_buttons(&mut self, ui: &mut egui::Ui) {
        let enabled = !self.capture.status().running && !self.wifi.busy();
        if ui
            .button("Wi-Fi")
            .on_hover_text(tr!("wifi_title"))
            .clicked()
        {
            self.wifi.open = true;
            if enabled {
                self.refresh_devices(ui.ctx().clone());
            }
        }
        if self.wifi.busy() {
            ui.spinner();
            return;
        }
        if (self.selected_device.is_empty() || usb_candidate(&self.selected_device))
            && ui
                .add_enabled(enabled, egui::Button::new("USB → Wi-Fi"))
                .on_hover_text(tr!("wifi_risk"))
                .on_disabled_hover_text(tr!("wifi_stop"))
                .clicked()
        {
            self.start_wifi(Action::Usb(self.selected_device.clone()));
        }
    }
    pub(super) fn wifi_window(&mut self, ctx: &egui::Context) {
        if !self.wifi.open {
            return;
        }
        let adb = self.transport == "adb";
        let running = self.capture.status().running;
        let mut open = true;
        let mut action = None;
        let mut selected = self.selected_device.clone();
        let target = self.online_target().map(|(_, s)| s);
        egui::Window::new(format!("{} · {}", tr!("wifi_title"), self.transport))
            .id(self.id("wireless"))
            .default_pos(ctx.content_rect().center() - egui::vec2(245., 170.))
            .default_width(485.)
            .vscroll(true)
            .collapsible(false)
            .open(&mut open)
            .show(ctx, |ui| {
                ui.set_max_width(490.);
                if running {
                    ui.colored_label(ui.visuals().warn_fg_color, tr!("wifi_stop"));
                }
                ui.add_enabled_ui(!running && !self.wifi.busy(), |ui| {
                    ui.strong(tr!("wifi_usb"));
                    ui.horizontal_wrapped(|ui| {
                        egui::ComboBox::from_id_salt("wireless_target")
                            .width(190.)
                            .selected_text(if selected.is_empty() {
                                tr!("device_any")
                            } else {
                                selected.clone()
                            })
                            .show_ui(ui, |ui| {
                                ui.selectable_value(
                                    &mut selected,
                                    String::new(),
                                    tr!("device_any"),
                                );
                                for id in &self.devices {
                                    ui.selectable_value(&mut selected, id.clone(), id);
                                }
                            });
                        if ui.button("↻").clicked() {
                            self.refresh_devices(ctx.clone());
                        }
                        if ui
                            .add_enabled(
                                selected.is_empty() || usb_candidate(&selected),
                                egui::Button::new("USB → Wi-Fi"),
                            )
                            .clicked()
                        {
                            action = Some(Action::Usb(selected.clone()));
                        }
                    });
                    ui.small(tr!("wifi_risk"));
                    ui.separator();
                    ui.strong(tr!("wifi_direct"));
                    ui.label(if adb {
                        tr!("wifi_adb")
                    } else {
                        tr!("wifi_hdc")
                    });
                    ui.horizontal_wrapped(|ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.wifi.address)
                                .desired_width(215.)
                                .hint_text(tr!("wifi_address")),
                        );
                        if ui.button(tr!("wifi_connect")).clicked() {
                            action = Some(Action::Connect(self.wifi.address.clone()));
                        }
                        if adb && ui.button(tr!("wifi_mdns")).clicked() {
                            action = Some(Action::Discover);
                        }
                    });
                    if adb {
                        for item in &self.wifi.services {
                            let kind = if item.pairing {
                                tr!("wifi_pair_port")
                            } else {
                                tr!("wifi_connect")
                            };
                            if ui
                                .link(format!("{kind}   {}   {}", item.address, item.name))
                                .clicked()
                            {
                                if item.pairing {
                                    self.wifi.pairing = item.address.to_string();
                                } else {
                                    self.wifi.address = item.address.to_string();
                                }
                            }
                        }
                        ui.separator();
                        ui.strong(tr!("wifi_pair_title"));
                        ui.label(tr!("wifi_pair_tip"));
                        ui.horizontal_wrapped(|ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut self.wifi.pairing)
                                    .desired_width(175.)
                                    .hint_text(tr!("wifi_pair_port")),
                            );
                            ui.add(
                                egui::TextEdit::singleline(&mut self.wifi.pin)
                                    .password(true)
                                    .char_limit(6)
                                    .desired_width(80.)
                                    .hint_text(tr!("wifi_pin")),
                            );
                            if ui.button(tr!("wifi_pair")).clicked() {
                                action = Some(Action::Pair(
                                    self.wifi.pairing.clone(),
                                    std::mem::take(&mut self.wifi.pin),
                                    self.wifi.address.clone(),
                                ));
                            }
                        });
                    }
                    if let Some(id) = target
                        .filter(|id| is_network(id) && (selected.is_empty() || selected == *id))
                    {
                        ui.separator();
                        if ui
                            .button(format!("{}  {id}", tr!("wifi_disconnect")))
                            .clicked()
                        {
                            action = Some(Action::Disconnect(id));
                        }
                        ui.small(tr!("wifi_disconnect_hint"));
                    }
                });
                if self.wifi.busy() {
                    ui.spinner();
                }
                if !self.wifi.status.is_empty() {
                    ui.separator();
                    ui.label(&self.wifi.status);
                }
            });
        if self.selected_device != selected {
            self.wifi.status.clear();
            self.selected_device = selected;
        }
        self.wifi.open = open;
        if !open {
            self.wifi.pin.clear();
        }
        if let Some(action) = action {
            self.start_wifi(action);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wifi_validates_target_and_wlan_routes() {
        for bad in [
            "",
            "device",
            "0.0.0.0:1",
            "10.0.0.1:0",
            "10.0.0.1:65536",
            "-s",
            "10.0.0.1:22 shell",
        ] {
            assert!(endpoint(bad).is_err());
        }
        for bad in [
            "emulator-5554",
            "10.0.0.1:1234",
            "USB (offline)",
            "adb-x._adb-tls-connect._tcp",
        ] {
            assert!(!usb_candidate(bad));
        }
        let data="1: lo: <UP>\n inet 127.0.0.1/8\n2: rmnet0: <UP>\n inet 10.0.0.2/16\n3: wlan0: <UP>\n inet 192.168.1.4/24";
        assert_eq!(wlan_ip(data).unwrap().to_string(), "192.168.1.4");
        assert_eq!(
            wlan_ip("default via 192.168.0.1 dev wlan0 src 192.168.0.2")
                .unwrap()
                .to_string(),
            "192.168.0.2"
        );
        assert!(wlan_ip("1: rmnet0:\n inet 10.0.0.2/8").is_none());
        assert_eq!(
            wlan_ip("wlan0  Link encap:Ethernet\n  inet addr:192.168.1.4 Mask:255.255.255.0")
                .unwrap()
                .to_string(),
            "192.168.1.4"
        );
    }

    #[test]
    fn wifi_mdns_distinguishes_pair_and_connect_ports() {
        let entries=services("List of discovered mdns services\nadb-test _adb-tls-pairing._tcp. 192.168.1.10:34011\nadb-test _adb-tls-connect._tcp 192.168.1.10:35022\nother _http._tcp 192.168.1.10:80");
        assert_eq!(entries.len(), 2);
        assert!(entries[0].pairing && !entries[1].pairing);
        assert_eq!(entries[1].address.port(), 35022);
    }

    #[test]
    #[ignore = "Builds simulated adb and hdc with rustc. No real devices are changed."]
    fn wifi_mock_connectors() {
        let dir = std::env::temp_dir().join(format!(
            "halogcat wifi {} {}",
            std::process::id(),
            chrono::Utc::now().timestamp_micros()
        ));
        std::fs::create_dir(&dir).unwrap();
        let tool = |name: &str| dir.join(format!("{name}{}", std::env::consts::EXE_SUFFIX));
        assert!(std::process::Command::new("rustc")
            .args(["--edition=2021", "tests/fixtures/wireless.rs", "-o"])
            .arg(tool("adb"))
            .status()
            .unwrap()
            .success());
        std::fs::copy(tool("adb"), tool("hdc")).unwrap();
        for (name, port) in [("adb", "5555"), ("hdc", "8710")] {
            let mut app = App::new_for_test(&egui::Context::default());
            app.transport = name.into();
            app.cfg.transports.get_mut(name).unwrap().bin =
                tool(name).to_string_lossy().into_owned();
            let mut run = |action, expected: &str| {
                app.start_wifi(action);
                crate::app::tests::wait_until(|| {
                    app.poll_wifi();
                    !app.wifi.busy()
                });
                assert_eq!(app.selected_device, expected, "{}", app.wifi.status);
            };
            let legacy = format!("192.168.10.2:{port}");
            let modern = "192.168.10.2:37221";
            run(Action::Usb("USB123".into()), &legacy);
            assert_eq!(
                std::fs::read_to_string(tool(name).with_extension("port")).unwrap(),
                port
            );
            run(Action::Disconnect(legacy), "");
            run(Action::Connect(modern.into()), modern);
            run(Action::Disconnect(modern.into()), "");
            if name == "adb" {
                std::fs::write(tool(name).with_extension("tls"), "1").unwrap();
                std::fs::remove_file(tool(name).with_extension("port")).unwrap();
                run(Action::Usb("USB123".into()), modern);
                assert!(!tool(name).with_extension("port").exists());
                run(Action::Disconnect(modern.into()), "");
                run(
                    Action::Pair("192.168.10.2:33123".into(), "012345".into(), String::new()),
                    modern,
                );
                run(Action::Disconnect(modern.into()), "");
                run(
                    Action::Pair("192.168.10.2:33123".into(), "123456".into(), modern.into()),
                    "",
                );
                assert!(!app.wifi.status.contains("123456"));
            }
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
}
