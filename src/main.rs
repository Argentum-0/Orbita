#![windows_subsystem = "windows"]
use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, atomic::Ordering},
    thread,
    time::Duration,
};
mod files;
mod net;
mod state;
#[cfg(test)]
mod tests;
mod transfer;
mod ui;
use state::*;

fn main() {
    if let Err(e) = launch() {
        rfd::MessageDialog::new()
            .set_title("Orbit")
            .set_description(format!("{e}\n\nПроверьте, не открыт ли уже Orbit."))
            .set_level(rfd::MessageLevel::Error)
            .show();
    }
}

fn launch() -> Result<(), Box<dyn std::error::Error>> {
    use std::net::{TcpListener, UdpSocket};
    if std::env::args().nth(1).as_deref() == Some("--check-ui") {
        let path = std::env::current_dir()?.join("checks").join("WebViewTest");
        let app = App::new(path.clone(), path.join("inbox"), 0)?;
        *app.ips.lock().unwrap() = net::interfaces().iter().map(|i| i.ip.to_string()).collect();
        let guard = File::create(path.join("check.lock"))?;
        return ui::run(app, guard, true);
    }
    let home = dirs::data_local_dir()
        .ok_or("Недоступен профиль Windows")?
        .join("OrbitLAN");
    let inbox = dirs::download_dir().unwrap_or(home.clone()).join("Orbit");
    fs::create_dir_all(&home)?;
    let guard = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(home.join("app.lock"))?;
    fs2::FileExt::try_lock_exclusive(&guard).map_err(|_| "Приложение уже запущено.")?;
    let tcp = TcpListener::bind(("0.0.0.0", net::PORT))?;
    let udp = UdpSocket::bind(("0.0.0.0", net::PORT))?;
    let app = App::new(home, inbox, net::PORT)?;
    net::listen(app.clone(), tcp)?;
    net::discover(app.clone(), udp)?;
    ui::run(app, guard, false)
}
