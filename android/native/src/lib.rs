use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64};
use jni::{
    JNIEnv, JavaVM,
    objects::{GlobalRef, JObject, JString},
    sys::jstring,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, OnceLock, atomic::Ordering},
    thread,
    time::Duration,
};

mod destination;
#[path = "../../../src/files.rs"]
mod files;
#[path = "../../../src/net.rs"]
mod net;
#[path = "../../../src/state.rs"]
mod state;
#[path = "../../../src/transfer.rs"]
mod transfer;
use state::*;

static APP: OnceLock<Arc<App>> = OnceLock::new();
static BRIDGE: OnceLock<(JavaVM, GlobalRef)> = OnceLock::new();

fn start(path: &str, name: &str) -> io::Result<Arc<App>> {
    let tcp = std::net::TcpListener::bind(("0.0.0.0", net::PORT))?;
    let udp = std::net::UdpSocket::bind(("0.0.0.0", net::PORT))?;
    let home = PathBuf::from(path);
    let new = !home.join("profile.json").try_exists()?;
    let app = App::new(home, PathBuf::new(), net::PORT)?;
    if new {
        let mut db = app.db.lock().unwrap();
        db.profile.name = clean_name(name);
        app.persist(&db)?;
    }
    net::listen(app.clone(), tcp)?;
    net::discover(app.clone(), udp)?;
    Ok(app)
}

fn command(msg: Value) -> io::Result<Value> {
    let text = |key: &str| msg[key].as_str().unwrap_or("");
    let action = text("action");
    if action == "start" && APP.get().is_none() {
        let app = start(text("home"), text("name"))?;
        let _ = APP.set(app);
    }
    let app = APP
        .get()
        .ok_or_else(|| io::Error::other("Служба ещё не запущена"))?;
    let id = text("id");
    match action {
        "start" => {
            app.online.store(true, Ordering::Relaxed);
            app.refresh.store(true, Ordering::Relaxed);
            return Ok(app.snapshot());
        }
        "tick" => return Ok(app.snapshot()),
        "standby" => app.online.store(false, Ordering::Relaxed),
        "refresh" => app.refresh.store(true, Ordering::Relaxed),
        "probe" => {
            let ip = text("ip")
                .parse::<std::net::Ipv4Addr>()
                .map_err(|_| io::Error::other("Проверьте IPv4-адрес"))?;
            if !net::local(ip) || ip.is_loopback() {
                return Err(io::Error::other("Введите адрес в вашей локальной сети"));
            }
            *app.probe.lock().unwrap() = Some(ip);
            app.refresh.store(true, Ordering::Relaxed);
        }
        "send" => {
            let package = serde_json::from_value(msg["package"].clone())?;
            let job = transfer::queue_package(app, id, package)?;
            return Ok(json!({"id":job}));
        }
        "pause" | "resume" | "cancel" | "confirm" => app.action(id, action, text("code"))?,
        "profile" => {
            let mut db = app.db.lock().unwrap();
            let old = db.profile.clone();
            let name = clean_name(text("name"));
            if name.is_empty() {
                return Err(io::Error::other("Введите имя устройства"));
            }
            let avatar = text("avatar");
            if avatar.len() >= 12000 {
                return Err(io::Error::other("Слишком большая фотография"));
            }
            db.profile.name = name;
            db.profile.avatar = avatar.to_owned();
            if let Err(e) = app.persist(&db) {
                db.profile = old;
                return Err(e);
            }
            app.refresh.store(true, Ordering::Relaxed);
        }
        "inbox" => {
            let mut db = app.db.lock().unwrap();
            let folder = PathBuf::from(text("folder"));
            db.profile.inbox = folder.clone();
            for job in &mut db.jobs {
                if !job.sending && !job.approved && !job.finished() {
                    job.folder = folder.clone();
                }
            }
            app.persist(&db)?;
        }
        "trim" => {
            let mut db = app.db.lock().unwrap();
            let job = db
                .jobs
                .iter_mut()
                .find(|j| j.id == id && !j.sending && j.state == "done")
                .ok_or_else(|| io::Error::other("Передача не найдена"))?;
            job.count = msg["count"].as_u64().unwrap_or(0) as usize;
            job.title = text("title").to_string();
            job.total = msg["total"].as_u64().unwrap_or(0);
            job.done = job.total;
            app.persist(&db)?;
        }
        "forget" => {
            let active = app.active.lock().unwrap();
            if active.contains(id) {
                return Err(io::Error::other("Передача ещё завершается"));
            }
            let mut db = app.db.lock().unwrap();
            let Some(i) = db.jobs.iter().position(|j| j.id == id && j.finished()) else {
                return Err(io::Error::other("Передача не завершена"));
            };
            let old = db.jobs.remove(i);
            if let Err(e) = app.persist(&db) {
                db.jobs.insert(i, old);
                return Err(e);
            }
            let _ = fs::remove_file(app.job_path(id));
        }
        _ => return Err(io::Error::other("Неизвестная команда")),
    }
    Ok(json!({}))
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_orbita_lan_Native_call(
    mut env: JNIEnv,
    obj: JObject,
    input: JString,
) -> jstring {
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| -> io::Result<Value> {
        if BRIDGE.get().is_none() {
            let vm = env.get_java_vm().map_err(io::Error::other)?;
            let bridge = env.new_global_ref(obj).map_err(io::Error::other)?;
            let _ = BRIDGE.set((vm, bridge));
        }
        let message: String = env.get_string(&input).map_err(io::Error::other)?.into();
        command(serde_json::from_str(&message)?)
    }))
    .unwrap_or_else(|_| Err(io::Error::other("Ошибка службы передачи")))
    .unwrap_or_else(|e| json!({"error":e.to_string()}));
    env.new_string(result.to_string())
        .map(|s| s.into_raw())
        .unwrap_or(std::ptr::null_mut())
}
