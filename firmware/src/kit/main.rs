//! KIT: turns plugs ON and presses a Bot by temperature, humidity, sensors and time of day, as set on a page at home.
//! BLE, plugs, Wi-Fi and pages come from the base (sbl_base). These are the automations, their page, and the button
//! (a short press toggles the plug; lifting the device shows its state, shaking it picks another one).
mod condition;
mod report;
mod target;

use sbl_base::{art, cloud, Scene, Task};

static APP: sbl_base::App = sbl_base::App {
    init: |store| {
        condition::load(store);
        art::load(store, None);
        cloud::load(&report::KEYS);
    },
    decide: condition::decide,
    status: |out| {
        art::status(out)?;
        art::view_status(out)?;
        target::status(out)?;
        report::status(out)?;
        condition::status(out)
    },
    page: include_bytes!(concat!(env!("OUT_DIR"), "/kit/page.html.gz")),
    scripts: &[
        ("/base.js", include_bytes!(concat!(env!("OUT_DIR"), "/kit/base.js.gz"))),
        ("/server.js", include_bytes!(concat!(env!("OUT_DIR"), "/kit/server.js.gz"))),
        ("/app.js", include_bytes!(concat!(env!("OUT_DIR"), "/kit/app.js.gz"))),
        ("/led.js", include_bytes!(concat!(env!("OUT_DIR"), "/kit/led.js.gz"))),
    ],
    routes: |server, store| {
        art::routes(server, store)?;
        report::routes(server)?;
        condition::routes(server)
    },
    handlers: condition::HANDLERS + report::HANDLERS + art::HANDLERS,
    task: Some(Task { run: report::run, stack: 12 * 1024 }),
    settings: &report::SETTINGS,
    idle: Some(sbl_base::Idle { every_ms: 60, paint: picture, view: Some(view) }),
    button: Some(target::button),
    choose: Some(condition::first_plug),
    keeps: condition::keeps,
    moved: Some(target::moved),
};

/// While the device is being handled, what its button operates; otherwise the chosen picture
fn picture(ms: u32) -> sbl_base::Picture {
    target::picture().unwrap_or_else(|| art::paint(art::chosen().unwrap_or(sbl_core::art::Art::Face), ms, condition::now))
}

/// On a display. The views show the main plug by themselves. What was picked by shaking, and a Bot, get a card
fn view(ms: u32) -> Option<Scene<'static>> {
    match target::card() {
        Some(card) if !art::has_view() || card.bot || target::choosing() => Some(Scene::Card(card)),
        _ => art::view(ms, condition::now),
    }
}

fn main() -> anyhow::Result<()> {
    sbl_base::run(&APP)
}
