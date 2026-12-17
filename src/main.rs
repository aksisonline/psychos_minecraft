#![cfg_attr(all(target_os = "windows", not(debug_assertions)), windows_subsystem = "windows")]

use eframe::egui::{self, Color32, RichText};
use psychos::{ping, Relay, ServerStatus, State, DEFAULT_HOST, DEFAULT_PORT};
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Clone)]
enum Check {
    Idle,
    Checking,
    Ok(ServerStatus),
    Failed(String),
}

struct App {
    rt: Arc<tokio::runtime::Runtime>,
    relay: Relay,
    host: String,
    on: bool,
    check: Arc<Mutex<Check>>,
}

impl App {
    fn new(rt: Arc<tokio::runtime::Runtime>, host: String) -> Self {
        let relay = {
            let _g = rt.enter();
            Relay::new(host.clone())
        };
        App { rt, relay, host, on: false, check: Arc::new(Mutex::new(Check::Idle)) }
    }

    fn turn_on(&mut self) {
        // Prefer 25565; if something else holds it, walk up a few ports.
        for port in DEFAULT_PORT..DEFAULT_PORT + 10 {
            self.rt.block_on(self.relay.start(port));
            if matches!(self.relay.state(), State::Listening { .. }) {
                break;
            }
        }
        if matches!(self.relay.state(), State::Listening { .. }) {
            *self.check.lock().unwrap() = Check::Checking;
            let (check, host) = (self.check.clone(), self.host.clone());
            self.rt.spawn(async move {
                *check.lock().unwrap() = match ping(&host).await {
                    Ok(s) => Check::Ok(s),
                    Err(e) => Check::Failed(e),
                };
            });
        } else {
            self.on = false;
        }
    }

    fn turn_off(&mut self) {
        self.relay.stop();
        *self.check.lock().unwrap() = Check::Idle;
    }
}

fn switch(ui: &mut egui::Ui, on: &mut bool) -> egui::Response {
    let size = egui::vec2(120.0, 60.0);
    let (rect, mut resp) = ui.allocate_exact_size(size, egui::Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let t = ui.ctx().animate_bool_responsive(resp.id, *on);
    let radius = 0.5 * rect.height();
    let bg = Color32::from_rgb(90, 90, 100).lerp_to_gamma(Color32::from_rgb(60, 180, 90), t);
    ui.painter().rect_filled(rect, radius, bg);
    let cx = egui::lerp((rect.left() + radius)..=(rect.right() - radius), t);
    ui.painter().circle_filled(egui::pos2(cx, rect.center().y), radius - 5.0, Color32::WHITE);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space(14.0);
                ui.label(RichText::new("psychos").size(26.0).strong());
                ui.label(RichText::new("Minecraft connector").weak());
                ui.add_space(18.0);

                let before = self.on;
                if switch(ui, &mut self.on).changed() && self.on != before {
                    if self.on { self.turn_on() } else { self.turn_off() }
                }
                ui.add_space(14.0);

                match self.relay.state() {
                    State::Listening { port } => {
                        ui.label(RichText::new("Connected").color(Color32::from_rgb(60, 180, 90)).size(18.0).strong());
                        ui.add_space(6.0);
                        ui.label("In Minecraft, add a server with this address:");
                        let addr = format!("localhost:{port}");
                        ui.horizontal(|ui| {
                            ui.add_space((ui.available_width() - 190.0).max(0.0) / 2.0);
                            ui.label(RichText::new(&addr).monospace().size(16.0));
                            if ui.small_button("Copy").clicked() {
                                ctx.copy_text(addr);
                            }
                        });
                        ui.add_space(8.0);
                        match self.check.lock().unwrap().clone() {
                            Check::Checking => { ui.label(RichText::new("Checking the server…").weak()); }
                            Check::Ok(s) => { ui.label(format!("Server is up · {}/{} players · {}", s.online, s.max, s.version)); }
                            Check::Failed(e) => { ui.colored_label(Color32::from_rgb(220, 150, 40), format!("Server did not answer ({e}). It may be offline.")); }
                            Check::Idle => {}
                        }
                        ui.add_space(4.0);
                        ui.label(RichText::new("Keep this window open while you play.").weak().small());
                    }
                    State::Error(e) => {
                        ui.colored_label(Color32::from_rgb(220, 70, 70), e);
                    }
                    State::Off => {
                        ui.label(RichText::new("Off").size(18.0));
                        ui.label(RichText::new("Flip the switch to connect.").weak());
                    }
                }
            });
        });
        if self.on {
            ctx.request_repaint_after(Duration::from_millis(500));
        }
    }
}

fn arg(args: &[String], name: &str) -> Option<String> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1).cloned())
}

fn main() -> eframe::Result<()> {
    psychos::init_tls();
    let args: Vec<String> = std::env::args().collect();
    let host = arg(&args, "--host").unwrap_or_else(|| DEFAULT_HOST.to_string());
    let rt = Arc::new(tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().expect("runtime"));

    // Headless modes, for testing and for people who prefer a terminal.
    if args.iter().any(|a| a == "--ping") {
        match rt.block_on(ping(&host)) {
            Ok(s) => println!("ok {} {}/{}", s.version, s.online, s.max),
            Err(e) => { eprintln!("failed: {e}"); std::process::exit(1) }
        }
        return Ok(());
    }
    if args.iter().any(|a| a == "--headless") {
        let port: u16 = arg(&args, "--port").and_then(|p| p.parse().ok()).unwrap_or(DEFAULT_PORT);
        let mut relay = { let _g = rt.enter(); Relay::new(host.clone()) };
        rt.block_on(relay.start(port));
        println!("{:?} -> {host}", relay.state());
        loop { std::thread::park(); }
    }

    let _guard = rt.enter();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([360.0, 330.0]).with_resizable(false).with_title("psychos"),
        ..Default::default()
    };
    eframe::run_native("psychos", options, Box::new(move |_cc| Ok(Box::new(App::new(rt, host)))))
}
