use crate::*;
use rfd::FileDialog;
use std::borrow::Cow;
use tao::{
    dpi::LogicalSize,
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder},
    platform::windows::WindowBuilderExtWindows,
    window::{Icon, ResizeDirection, UserAttentionType, WindowBuilder},
};
use wry::{DragDropEvent, WebContext, WebViewBuilder};
const ORIGIN: &str = "http://orbita.localhost/";
fn trace(s: &str) {
    if let Ok(mut f) = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open("checks/WebViewTest/log.txt")
    {
        let _ = writeln!(f, "{s}");
    }
}
enum Ui {
    Timeout,
    Cmd(Value),
    Drop(Vec<PathBuf>),
    Drag(bool),
}
fn assets(path: &str) -> (&'static str, &'static [u8]) {
    match path {
        "/" => (
            "text/html; charset=utf-8",
            include_bytes!("../ui/index.html"),
        ),
        "/style.css" => ("text/css; charset=utf-8", include_bytes!("../ui/style.css")),
        "/app.js" => (
            "application/javascript; charset=utf-8",
            include_bytes!("../ui/app.js"),
        ),
        "/logo.svg" => ("image/svg+xml", include_bytes!("../ui/logo.svg")),
        "/orbita.png" => ("image/png", include_bytes!("../ui/orbita.png")),
        _ => ("text/plain", b""),
    }
}

fn open_folder(path: &Path) -> io::Result<()> {
    if !path.is_dir() {
        return Err(io::Error::other("Папка не найдена"));
    }
    std::process::Command::new("explorer.exe")
        .arg(path)
        .spawn()?;
    Ok(())
}

#[derive(Default)]
struct Editor {
    paths: Vec<PathBuf>,
    pending_drop: Vec<PathBuf>,
    inbox: Option<PathBuf>,
    avatar: Option<String>,
}
impl Editor {
    fn append(&mut self, paths: Vec<PathBuf>) {
        let mut seen: std::collections::HashSet<_> = self.paths.iter().cloned().collect();
        self.paths
            .extend(paths.into_iter().filter(|p| seen.insert(p.clone())));
    }
    // Tao sends one event per path, Wry sends a batch. Keep paths on the native
    // side while the UI checks whether the current dialog accepts a drop.
    fn stage_drop(&mut self, paths: Vec<PathBuf>) -> bool {
        let first = self.pending_drop.is_empty();
        self.pending_drop.extend(paths);
        first && !self.pending_drop.is_empty()
    }
    fn finish_drop(&mut self, accept: bool) -> Option<Value> {
        let paths = std::mem::take(&mut self.pending_drop);
        if !accept || paths.is_empty() {
            return None;
        }
        self.append(paths);
        Some(json!({"selected":self.selection()}))
    }
    fn selection(&self) -> Vec<Value> {
        self.paths.iter().map(|p|{
            json!({"name":p.file_name().unwrap_or_default().to_string_lossy(),"dir":p.is_dir(),"size":p.metadata().ok().map(|m|m.len())})
        }).collect()
    }
    fn command(
        &mut self,
        app: &Arc<App>,
        msg: &Value,
        win: &tao::window::Window,
    ) -> io::Result<Option<Value>> {
        let text = |k: &str| msg[k].as_str().unwrap_or("");
        let action = text("action");
        let id = text("id");
        match action {
            "drop" => return Ok(self.finish_drop(msg["accept"] == true)),
            "review" => return app.review(id).map(Some),
            "deleteHistory" => {
                let count = msg["count"]
                    .as_u64()
                    .ok_or_else(|| io::Error::other("Не указана передача"))?;
                let selected: Vec<usize> = serde_json::from_value(msg["selected"].clone())?;
                return app.delete_history(id, count as usize, &selected).map(Some);
            }
            "files" | "folder" => {
                let picked = if action == "files" {
                    FileDialog::new()
                        .set_parent(win)
                        .set_title("Выберите файлы")
                        .pick_files()
                } else {
                    FileDialog::new()
                        .set_parent(win)
                        .set_title("Выберите папку для отправки")
                        .pick_folder()
                        .map(|p| vec![p])
                };
                if let Some(paths) = picked {
                    self.append(paths)
                }
            }
            "unpick" => {
                if let Some(i) = msg["index"].as_u64()
                    && (i as usize) < self.paths.len()
                {
                    self.paths.remove(i as usize);
                }
            }
            "clear" => self.paths.clear(),
            "refresh" => {
                app.refresh.store(true, Ordering::Relaxed);
                return Ok(None);
            }
            "probe" => {
                let ip = text("ip")
                    .parse()
                    .map_err(|_| io::Error::other("Проверьте IPv4-адрес"))?;
                if !net::local(ip) || ip.is_loopback() {
                    return Err(io::Error::other("Нужен адрес из вашей локальной сети"));
                }
                *app.probe.lock().unwrap() = Some(ip);
                app.refresh.store(true, Ordering::Relaxed);
                return Ok(Some(json!({"probed":true})));
            }
            "send" if !self.paths.is_empty() && !app.prepare.swap(true, Ordering::Relaxed) => {
                let paths = self.paths.clone();
                let key = id.to_owned();
                let app = app.clone();
                thread::spawn(move || {
                    if let Err(e) = transfer::queue(&app, &key, paths) {
                        app.notify(e)
                    }
                    app.prepare.store(false, Ordering::Relaxed);
                });
                self.paths.clear();
                return Ok(Some(json!({"selected":[],"sent":true})));
            }
            "pause" | "resume" | "cancel" | "confirm" => {
                app.action(id, action, text("code"))?;
                return Ok(None);
            }
            "edit" => {
                self.inbox = None;
                self.avatar = None;
                return Ok(None);
            }
            "upload" => {
                if let Some(path) = FileDialog::new()
                    .set_parent(win)
                    .add_filter("Изображения", &["jpg", "jpeg", "png", "webp"])
                    .pick_file()
                {
                    let pic = files::avatar(&path)?;
                    self.avatar = Some(pic.clone());
                    return Ok(Some(json!({"avatar":pic})));
                }
                return Ok(None);
            }
            "location" => {
                if let Some(path) = FileDialog::new()
                    .set_parent(win)
                    .set_title("Куда сохранять передачи")
                    .pick_folder()
                {
                    files::verify_dir(&path)?;
                    self.inbox = Some(path.clone());
                    return Ok(Some(json!({"inbox":path})));
                }
                return Ok(None);
            }
            "save" => {
                let mut db = app.db.lock().unwrap();
                let mut p = db.profile.clone();
                let name = clean_name(text("name"));
                if name.is_empty() {
                    return Err(io::Error::other("Введите имя компьютера"));
                }
                p.name = name;
                if let Some(path) = self.inbox.as_ref() {
                    p.inbox = path.clone()
                }
                let style = text("avatar");
                if ["blue", "violet", "mint", "sun", "rose", "ice"].contains(&style) {
                    p.avatar = style.into()
                } else if self.avatar.as_deref() == Some(style) {
                    p.avatar = style.into()
                }
                let prev = std::mem::replace(&mut db.profile, p);
                if let Err(e) = app.persist(&db) {
                    db.profile = prev;
                    return Err(e);
                }
                app.refresh.store(true, Ordering::Relaxed);
                return Ok(Some(json!({"saved":true})));
            }
            "open" => {
                let db = app.db.lock().unwrap();
                if id.is_empty() {
                    fs::create_dir_all(&db.profile.inbox)?;
                    open_folder(&db.profile.inbox)?
                } else if let Some(j) = db
                    .jobs
                    .iter()
                    .find(|j| j.id == id && !j.sending && j.state == "done")
                {
                    open_folder(&j.folder)?
                }
                return Ok(None);
            }
            _ => return Ok(None),
        }
        Ok(Some(json!({"selected":self.selection()})))
    }
}

pub fn run(app: Arc<App>, guard: File, check: bool) -> Result<(), Box<dyn std::error::Error>> {
    let events = EventLoopBuilder::<Ui>::with_user_event().build();
    let (w, h) = events
        .primary_monitor()
        .map(|m| {
            let s = m.size().to_logical::<f64>(m.scale_factor());
            (
                (s.width - 48.).clamp(750., 1120.),
                (s.height - 82.).clamp(530., 770.),
            )
        })
        .unwrap_or((1060., 730.));
    let img = image::load_from_memory(include_bytes!("../ui/orbita.ico"))?.to_rgba8();
    let (iw, ih) = img.dimensions();
    let logo = Icon::from_rgba(img.into_raw(), iw, ih)?;
    let window = WindowBuilder::new()
        .with_title("Orbita")
        .with_visible(!check)
        .with_inner_size(LogicalSize::new(w, h))
        .with_min_inner_size(LogicalSize::new(740., 510.))
        .with_decorations(false)
        .with_undecorated_shadow(true)
        // Initialize OLE before Wry registers drop targets on WebView2's child windows.
        .with_drag_and_drop(true)
        .with_window_icon(Some(logo.clone()))
        .with_taskbar_icon(Some(logo))
        .build(&events)?;
    let proxy = events.create_proxy();
    let drop_proxy = proxy.clone();
    if check {
        trace("start");
        let p = proxy.clone();
        thread::spawn(move || {
            thread::sleep(Duration::from_secs(8));
            let _ = p.send_event(Ui::Timeout);
        });
    }
    let mut context = WebContext::new(Some(app.home.join("WebView")));
    let view=WebViewBuilder::new_with_web_context(&mut context)
       .with_background_color((10,10,12,255))
       .with_custom_protocol("orbita".into(),move|_,request|{
           if check{trace(&format!("asset {}",request.uri()));}
           let (mime,bytes)=assets(request.uri().path());
           wry::http::Response::builder().header("Content-Type",mime)
             .header("X-Content-Type-Options","nosniff")
             .header("Content-Security-Policy","default-src 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; base-uri 'none'; frame-ancestors 'none'; form-action 'none'")
             .status(if bytes.is_empty(){404}else{200}).body(Cow::Borrowed(bytes)).unwrap()
       })
       .with_navigation_handler(move|s|{if check{trace(&format!("nav {s}"));}s==ORIGIN || s=="orbita://localhost/" || s=="about:blank"})
       .with_on_page_load_handler(move|_,url|{if check{trace(&format!("loaded {url}"));}})
       .with_new_window_req_handler(|_,_|wry::NewWindowResponse::Deny)
       .with_ipc_handler(move|req|{
            if check{trace(&format!("ipc {} {}",req.uri(),req.body()));}
            if req.uri().to_string()==ORIGIN && let Ok(v)=serde_json::from_str::<Value>(req.body()){
                let _=proxy.send_event(Ui::Cmd(v));
            }
       })
       .with_drag_drop_handler(move|evt|{
            match evt{
                DragDropEvent::Drop{paths,..}=>{let _=drop_proxy.send_event(Ui::Drop(paths));},
                DragDropEvent::Enter{..}=>{let _=drop_proxy.send_event(Ui::Drag(true));},
                DragDropEvent::Leave=>{let _=drop_proxy.send_event(Ui::Drag(false));},
                _=>()
            }
            true
       }).with_url("orbita://localhost/").build(&window)?;
    if check {
        trace("built");
    }
    let mut editor = Editor::default();
    let mut previous = String::new();
    let mut attention = false;
    let mut dragging = false;
    events.run(move |event, _, flow| {
        *flow = ControlFlow::Wait;
        let _keep = &guard;
        let emit = |v: Value| {
            let _ = view.evaluate_script(&format!("window.orbitaEvent({v})"));
        };
        let event = match event {
            Event::UserEvent(event) => event,
            Event::WindowEvent { event, .. } => match event {
                WindowEvent::CloseRequested => Ui::Cmd(json!({"action":"close"})),
                WindowEvent::HoveredFile(_) => Ui::Drag(true),
                WindowEvent::HoveredFileCancelled => Ui::Drag(false),
                WindowEvent::DroppedFile(path) => Ui::Drop(vec![path]),
                _ => return,
            },
            _ => return,
        };
        let cmd = match event {
            Ui::Timeout => {
                trace("timeout");
                *flow = ControlFlow::Exit;
                return;
            }
            Ui::Cmd(m) => m,
            Ui::Drag(enter) => {
                if dragging != enter {
                    dragging = enter;
                    emit(json!({"drag":enter}));
                }
                return;
            }
            Ui::Drop(paths) => {
                let was_dragging = std::mem::take(&mut dragging);
                let ready = editor.stage_drop(paths);
                if ready || was_dragging {
                    emit(json!({"drag":false,"dropped":ready}));
                }
                return;
            }
        };
        match cmd["action"].as_str().unwrap_or("") {
            "min" => window.set_minimized(true),
            "max" => window.set_maximized(!window.is_maximized()),
            "close" => {
                if app.db.lock().unwrap().jobs.iter().any(|j| !j.finished()) {
                    emit(json!({"closing":true}))
                } else {
                    *flow = ControlFlow::Exit
                }
            }
            "exit" => *flow = ControlFlow::Exit,
            "move" => {
                let _ = window.drag_window();
            }
            "resize" if !window.is_maximized() => {
                use ResizeDirection::*;
                let dir = match cmd["dir"].as_str().unwrap_or("") {
                    "n" => North,
                    "s" => South,
                    "e" => East,
                    "w" => West,
                    "ne" => NorthEast,
                    "sw" => SouthWest,
                    "nw" => NorthWest,
                    "se" => SouthEast,
                    _ => return,
                };
                let _ = window.drag_resize_window(dir);
            }
            "check" if check => {
                let mut report = cmd;
                report["interfaces"] = json!(app.ips.lock().unwrap().len());
                let _ = save(&app.home.join("result.json"), &report);
                *flow = ControlFlow::Exit
            }
            "tick" => {
                let mut snap = app.snapshot();
                snap["check"] = json!(check);
                snap["maximized"] = json!(window.is_maximized());
                let waiting = snap["jobs"].as_array().unwrap().iter().any(|j| {
                    j["state"] == "verify" && j["sending"] == false && j["consent"] == false
                });
                if waiting && !attention {
                    window.request_user_attention(Some(UserAttentionType::Informational))
                }
                attention = waiting;
                let data = snap.to_string();
                if previous != data || cmd["initial"] == true {
                    let _ = view.evaluate_script(&format!("window.orbitaState({data})"));
                    previous = data;
                }
            }
            _ => match editor.command(&app, &cmd, &window) {
                Err(e) => app.notify(e),
                Ok(Some(v)) => emit(v),
                _ => (),
            },
        }
    })
}

#[test]
fn native_drop_batches_keep_the_picker_selection() {
    let mut e = Editor::default();
    let dir = PathBuf::from("src");
    let file = PathBuf::from("Cargo.toml");
    e.append(vec![file.clone()]);
    assert!(e.stage_drop(vec![dir.clone()]));
    assert!(!e.stage_drop(vec![file.clone(), dir]));
    let result = e.finish_drop(true).unwrap();
    let items = result["selected"].as_array().unwrap();
    assert_eq!(items.len(), 2);
    assert_eq!(items[0]["name"], "Cargo.toml");
    assert_eq!(items[1]["dir"], true);
    assert!(e.stage_drop(vec![PathBuf::from("ui")]));
    assert!(e.finish_drop(false).is_none());
    assert!(e.finish_drop(true).is_none());
    assert_eq!(e.paths.len(), 2);
}
