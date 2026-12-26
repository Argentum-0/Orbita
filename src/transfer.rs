use crate::*;
use files::{BLOCK, Item, MAX_FRAME, Package};
use std::net::SocketAddrV4;
use std::time::Instant;

#[derive(Serialize, Deserialize)]
struct Outgoing {
    cert: String,
    addr: SocketAddrV4,
    token: String,
    name: String,
    package: Package,
}

#[derive(Serialize, Deserialize)]
struct Hello {
    token: String,
    name: String,
    title: String,
    total: u64,
    count: usize,
    fingerprint: String,
}

#[derive(Serialize, Deserialize, Debug)]
enum Control {
    Check(bool),
    Wait,
    Ready,
    Complete,
    Cancel,
    Refuse,
    Busy,
    Fail(String),
    Resume {
        index: usize,
        offset: u64,
        tail: String,
    },
    Block {
        size: usize,
        digest: String,
    },
    Ack(bool),
    Idle(bool),
    Finish,
}

type Result<T> = io::Result<T>;
fn bad(msg: impl ToString) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg.to_string())
}
fn disk(e: io::Error) -> io::Error {
    bad(format!("Ошибка файла — {e}"))
}
fn disconnected() -> io::Error {
    io::Error::new(io::ErrorKind::ConnectionAborted, "Соединение прервано")
}

fn send(w: &mut impl Write, msg: &impl Serialize) -> Result<()> {
    let b = serde_json::to_vec(msg)?;
    if b.len() > MAX_FRAME {
        return Err(bad("Слишком большой список файлов"));
    }
    w.write_all(&(b.len() as u32).to_be_bytes())?;
    w.write_all(&b)?;
    w.flush()
}
fn read<T: serde::de::DeserializeOwned>(r: &mut impl Read, max: usize) -> Result<T> {
    let mut len = [0u8; 4];
    r.read_exact(&mut len)?;
    let len = u32::from_be_bytes(len) as usize;
    if len > max {
        return Err(bad("Недопустимый размер сообщения"));
    }
    let mut buf = vec![0; len];
    r.read_exact(&mut buf)?;
    serde_json::from_slice(&buf).map_err(bad)
}
fn control(r: &mut impl Read) -> Result<Control> {
    read(r, 8192)
}
fn code(k: [u8; 8]) -> String {
    format!("{:06}", u64::from_be_bytes(k) % 1_000_000)
}
// The v1 handshake must yield the same verification code on older peers.
const LABEL: &[u8] = b"EXPORTER-Orbit-file-verification-v1";
pub(crate) fn summary(items: &[Item]) -> String {
    let roots = items.iter().filter(|i| !i.path.contains('/')).count();
    if roots > 1 {
        format!("{} и ещё {}", items[0].path, roots - 1)
    } else {
        items[0].path.clone()
    }
}

fn is_network(err: &io::Error) -> bool {
    use io::ErrorKind::*;
    matches!(
        err.kind(),
        NotConnected
            | ConnectionRefused
            | ConnectionAborted
            | ConnectionReset
            | BrokenPipe
            | UnexpectedEof
            | TimedOut
            | WouldBlock
            | Interrupted
            | NetworkDown
            | NetworkUnreachable
            | HostUnreachable
    )
}

fn set_result(app: &App, id: &str, result: &Result<()>) {
    let mut db = app.db.lock().unwrap();
    let j = db.job(id);
    j.connected = false;
    if !j.finished() {
        match result {
            Ok(()) => {
                j.status("done");
                j.done = j.total;
                j.paused = false
            }
            Err(e) if is_network(e) => j.status("waiting"),
            Err(e) => {
                j.status("error");
                j.message = e.to_string().chars().take(400).collect()
            }
        }
    }
    if let Err(e) = app.persist(&db) {
        app.notify(e)
    }
}

pub fn queue(app: &Arc<App>, key: &str, sources: Vec<PathBuf>) -> Result<String> {
    let peer = app
        .peers
        .lock()
        .unwrap()
        .get(key)
        .cloned()
        .ok_or_else(|| bad("Устройство больше не в сети"))?;
    let token = random();
    let id = hash(token.as_bytes());
    let package = files::collect(sources)?;
    let total = files::validate(&package.items)?;
    let j = Job {
        id: id.clone(),
        sending: true,
        peer: peer.name,
        title: summary(&package.items),
        total,
        count: package.items.len(),
        time: chrono::Local::now().timestamp_millis(),
        state: "waiting".into(),
        ..Default::default()
    };
    let name = app.db.lock().unwrap().profile.name.clone();
    save(
        &app.job_path(&id),
        &Outgoing {
            cert: peer.cert,
            addr: peer.addr,
            token,
            name,
            package,
        },
    )?;
    let mut db = app.db.lock().unwrap();
    db.jobs.push(j);
    app.persist(&db)?;
    drop(db);
    start(app.clone(), id.clone());
    Ok(id)
}

pub fn start(app: Arc<App>, id: String) {
    if !app.active.lock().unwrap().insert(id.clone()) {
        return;
    }
    thread::spawn(move || {
        let outgoing: Result<Outgoing> = load(&app.job_path(&id));
        match outgoing {
            Err(e) => set_result(&app, &id, &Err(disk(e))),
            Ok(out) => {
                let key = hash(out.cert.as_bytes());
                let mut peer = Peer {
                    name: String::new(),
                    avatar: String::new(),
                    cert: out.cert.clone(),
                    addr: out.addr,
                    seen: Instant::now(),
                };
                loop {
                    if app.stop.load(Ordering::Relaxed) {
                        break;
                    }
                    let (finished, paused) = {
                        let mut db = app.db.lock().unwrap();
                        let j = db.job(&id);
                        (j.finished() || j.state == "error", j.paused)
                    };
                    if finished {
                        break;
                    }
                    if paused {
                        thread::sleep(Duration::from_millis(250));
                        continue;
                    }
                    if let Some(p) = app.peers.lock().unwrap().get(&key) {
                        peer = p.clone()
                    }
                    let result = net::connect(&peer).and_then(|mut s| {
                        let res = transmit(&app, &id, &out, &mut s);
                        if let Err(e) = &res
                            && !is_network(e)
                        {
                            let _ = send(
                                &mut s,
                                &Control::Fail(
                                    "Отправка остановлена. Проверьте исходные файлы.".into(),
                                ),
                            );
                        }
                        res
                    });
                    set_result(&app, &id, &result);
                    if !result.is_err_and(|e| is_network(&e)) {
                        break;
                    }
                    thread::sleep(Duration::from_millis(1600));
                }
            }
        }
        app.active.lock().unwrap().remove(&id);
    });
}

fn verify(app: &App, id: &str, number: String) {
    app.change(id, |j| {
        j.connected = true;
        if !j.approved {
            j.status("verify");
            j.code = number;
        }
    })
}
fn accepted(app: &App, id: &str) -> Result<()> {
    let mut db = app.db.lock().unwrap();
    let j = db.job(id);
    if j.finished() {
        return Err(bad("Передача остановлена"));
    }
    j.approved = true;
    j.status("running");
    j.connected = true;
    app.persist(&db).map_err(disk)
}
fn flags(app: &App, id: &str) -> (bool, bool, bool) {
    let mut db = app.db.lock().unwrap();
    let j = db.job(id);
    (j.finished(), j.approved || j.consent, j.paused)
}
fn cancelled(app: &App, id: &str, state: &str) -> io::Error {
    app.change(id, |j| j.status(state));
    bad("Передача остановлена")
}
fn response(app: &App, id: &str, r: &mut impl Read) -> Result<Control> {
    match control(r)? {
        Control::Cancel => Err(cancelled(app, id, "cancelled")),
        Control::Refuse => Err(cancelled(app, id, "declined")),
        Control::Busy => Err(disconnected()),
        Control::Fail(e) => Err(bad(e)),
        other => Ok(other),
    }
}
fn progress(app: &App, id: &str, bytes: u64, remote: bool) {
    app.change(id, |j| {
        j.remote_paused = remote;
        j.progress(bytes);
        if remote || j.paused {
            j.meter = None;
            j.rate = 0
        }
    })
}

fn transmit(app: &App, id: &str, out: &Outgoing, s: &mut net::Client) -> Result<()> {
    let list = &out.package.items;
    let hello = Hello {
        token: out.token.clone(),
        name: out.name.clone(),
        title: summary(list),
        total: files::validate(list)?,
        count: list.len(),
        fingerprint: hash(&serde_json::to_vec(list)?),
    };
    send(s, &hello)?;
    let number = code(
        s.conn
            .export_keying_material([0u8; 8], LABEL, None)
            .map_err(bad)?,
    );
    verify(app, id, number);
    loop {
        let (cancel, ok, _) = flags(app, id);
        send(
            s,
            &if cancel {
                Control::Cancel
            } else {
                Control::Check(ok)
            },
        )?;
        if cancel {
            return Err(bad("Отменено"));
        }
        match response(app, id, s)? {
            Control::Complete => return Ok(()),
            Control::Ready if ok => break,
            Control::Wait => thread::sleep(Duration::from_millis(260)),
            _ => return Err(bad("Ошибка согласования")),
        }
    }
    accepted(app, id)?;
    send(s, list)?;
    let Control::Resume {
        index,
        offset,
        tail,
    } = response(app, id, s)?
    else {
        return Err(bad("Не удалось продолжить передачу"));
    };
    if index > list.len()
        || (offset != 0 && list.get(index).is_none_or(|i| i.dir || offset > i.size))
    {
        return Err(bad("Неверное смещение файла"));
    }
    let mut done = list[..index].iter().map(|i| i.size).sum::<u64>() + offset;
    progress(app, id, done, false);
    let mut remote = false;
    let mut buf = vec![0u8; BLOCK];
    for (i, item) in list.iter().enumerate().skip(index) {
        if item.dir || item.size == 0 {
            continue;
        }
        let mut file = files::open_source(&out.package.sources[i], item).map_err(disk)?;
        let mut pos = if i == index { offset } else { 0 };
        if pos > 0 && files::tail_hash(&mut file, pos).map_err(disk)? != tail {
            return Err(bad(
                "Часть файла на другом компьютере изменилась. Отправьте заново.",
            ));
        }
        app.change(id, |j| j.current = item.path.clone());
        while pos < item.size {
            let (cancel, _, paused) = flags(app, id);
            if cancel {
                send(s, &Control::Cancel)?;
                return Err(bad("Отменено"));
            }
            let sent = if paused || remote {
                thread::sleep(Duration::from_millis(240));
                send(s, &Control::Idle(paused))?;
                0
            } else {
                let len = (item.size - pos).min(BLOCK as u64) as usize;
                file.read_exact(&mut buf[..len]).map_err(disk)?;
                send(
                    s,
                    &Control::Block {
                        size: len,
                        digest: hash(&buf[..len]),
                    },
                )?;
                s.write_all(&buf[..len])?;
                s.flush()?;
                len as u64
            };
            let Control::Ack(pause) = response(app, id, s)? else {
                return Err(bad("Не получено подтверждение блока"));
            };
            remote = pause;
            pos += sent;
            done += sent;
            progress(app, id, done, remote);
            #[cfg(test)]
            {
                let t = app.cut_at.load(Ordering::SeqCst);
                if t > 0 && done >= t {
                    app.cut_at.store(0, Ordering::SeqCst);
                    s.sock.shutdown(std::net::Shutdown::Both)?;
                    return Err(disconnected());
                }
            }
        }
    }
    if flags(app, id).0 {
        send(s, &Control::Cancel)?;
        return Err(bad("Отменено"));
    }
    send(s, &Control::Finish)?;
    match response(app, id, s)? {
        Control::Complete => Ok(()),
        _ => Err(bad("Получатель не подтвердил сохранение")),
    }
}

pub fn receive(app: &App, s: &mut net::Server) -> Result<()> {
    let hello: Hello = read(s, 4096)?;
    if hello
        .title
        .chars()
        .any(|c| c.is_control() || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
        || hello.token.len() != 64
        || hello.count == 0
        || hello.count > files::MAX_ITEMS
        || hello.title.chars().count() > 300
        || clean_name(&hello.name).is_empty()
        || hello.fingerprint.len() != 64
    {
        return Err(bad("Некорректное предложение"));
    }
    let id = hash(hello.token.as_bytes());
    if !app.active.lock().unwrap().insert(id.clone()) {
        return send(s, &Control::Busy);
    }
    let result = receive_session(app, &id, hello, s);
    if let Err(e) = &result
        && !is_network(e)
    {
        let _ = send(
            s,
            &Control::Fail(
                "Не удалось сохранить данные. Проверьте сообщение на другом компьютере.".into(),
            ),
        );
    }
    app.active.lock().unwrap().remove(&id);
    result
}

fn receive_session(app: &App, id: &str, h: Hello, s: &mut net::Server) -> Result<()> {
    let number = code(
        s.conn
            .export_keying_material([0u8; 8], LABEL, None)
            .map_err(bad)?,
    );
    let intent = hash(&serde_json::to_vec(&h)?);
    let first = control(s)?;
    if !matches!(first, Control::Check(_)) {
        return Err(bad("Неверное начало передачи"));
    }
    {
        let mut db = app.db.lock().unwrap();
        if let Some(j) = db.jobs.iter().find(|j| j.id == id) {
            if j.sending || load::<String>(&app.job_path(id))? != intent {
                return Err(bad("Состав передачи изменился"));
            }
            if j.finished() {
                let reply = match j.state.as_str() {
                    "done" => Control::Complete,
                    "declined" => Control::Refuse,
                    _ => Control::Cancel,
                };
                return send(s, &reply);
            }
        } else {
            if db
                .jobs
                .iter()
                .filter(|j| !j.sending && !j.approved && !j.finished())
                .count()
                >= 10
            {
                return send(s, &Control::Busy);
            }
            let now = chrono::Local::now();
            let folder = db.profile.inbox.clone();
            save(&app.job_path(id), &intent)?;
            db.jobs.push(Job {
                id: id.into(),
                peer: clean_name(&h.name),
                title: h.title.clone(),
                total: h.total,
                count: h.count,
                time: now.timestamp_millis(),
                folder,
                direct: true,
                state: "waiting".into(),
                ..Default::default()
            });
            app.persist(&db)?;
        }
    }
    verify(app, id, number);
    let result = receive_data(app, id, &h, s, first);
    set_result(app, id, &result);
    result?;
    send(s, &Control::Complete)
}

pub(crate) fn partial_dir(dest: &Path, id: &str) -> Result<PathBuf> {
    let inbox = dest.parent().ok_or_else(|| bad("Папка не выбрана"))?;
    let legacy = dest
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|s| s.starts_with("Orbit "));
    let prefix = if legacy { ".orbit" } else { ".orbita" };
    Ok(inbox.join(format!("{prefix}-{}.partial", &id[..32])))
}

fn receive_data(
    app: &App,
    id: &str,
    h: &Hello,
    s: &mut net::Server,
    mut check: Control,
) -> Result<()> {
    let since = Instant::now();
    loop {
        let (cancel, ok, _) = flags(app, id);
        if cancel || since.elapsed().as_secs() > 180 {
            send(s, &Control::Refuse)?;
            return Err(cancelled(app, id, "declined"));
        }
        match check {
            Control::Check(true) if ok => break,
            Control::Check(_) => send(s, &Control::Wait)?,
            _ => return Err(bad("Неверный запрос подтверждения")),
        }
        check = response(app, id, s)?;
    }
    accepted(app, id)?;
    send(s, &Control::Ready)?;
    let list: Vec<Item> = read(s, MAX_FRAME)?;
    if files::validate(&list)? != h.total
        || list.len() != h.count
        || hash(&serde_json::to_vec(&list)?) != h.fingerprint
        || summary(&list) != h.title
    {
        return Err(bad("Состав передачи не совпадает с заявленным"));
    }
    let (dest, direct) = {
        let mut db = app.db.lock().unwrap();
        let job = db.job(id);
        (job.folder.clone(), job.direct)
    };
    // Keep the old partial directory for transfers started before 0.1.2.
    let (inbox, root) = if direct {
        (
            dest.as_path(),
            dest.join(format!(".orbita-{}.partial", &id[..32])),
        )
    } else {
        (
            dest.parent().ok_or_else(|| bad("Папка не выбрана"))?,
            partial_dir(&dest, id)?,
        )
    };
    fs::create_dir_all(inbox).map_err(disk)?;
    files::verify_dir(inbox)?;
    if direct && app.receipt_path(id).try_exists()? {
        // A crash may have interrupted publication after some roots were moved.
        send(
            s,
            &Control::Resume {
                index: list.len(),
                offset: 0,
                tail: String::new(),
            },
        )?;
        if !matches!(response(app, id, s)?, Control::Finish) || flags(app, id).0 {
            return Err(bad("Подтверждение потеряно"));
        }
        return app.publish(id, &root, inbox, &list).map_err(disk);
    }
    if !direct && dest.try_exists()? {
        if root.try_exists()? {
            return Err(bad("Папка назначения уже существует"));
        }
        // Recovery after an interruption between the final rename and updating history.
        if list.iter().all(|i| {
            files::target(&dest, &i.path)
                .and_then(fs::symlink_metadata)
                .is_ok_and(|m| {
                    files::check_link(&m).is_ok()
                        && m.is_dir() == i.dir
                        && (i.dir || m.len() == i.size)
                })
        }) {
            send(
                s,
                &Control::Resume {
                    index: list.len(),
                    offset: 0,
                    tail: String::new(),
                },
            )?;
            return if matches!(response(app, id, s)?, Control::Finish) {
                Ok(())
            } else {
                Err(bad("Подтверждение потеряно"))
            };
        }
        return Err(bad("Папка назначения уже существует"));
    }
    if !root.try_exists()? {
        fs::create_dir(&root).map_err(disk)?;
    }
    files::verify_dir(&root)?;
    app.change(id, |j| j.current = "Проверка папки приёма".into());
    let mut index = list.len();
    let mut offset = 0;
    let mut tail = String::new();
    let mut done = 0;
    for (i, item) in list.iter().enumerate() {
        let path = files::target(&root, &item.path)?;
        if item.dir {
            if !path.try_exists()? {
                fs::create_dir(&path).map_err(disk)?
            }
            files::verify_dir(&path)?;
        } else if item.size == 0 {
            let f = files::open_dest(&root, &item.path).map_err(disk)?;
            if f.metadata()?.len() != 0 {
                return Err(bad("Временная папка изменилась"));
            }
        } else if index == list.len() {
            let mut f = files::open_dest(&root, &item.path).map_err(disk)?;
            let len = f.metadata()?.len();
            if len > item.size {
                return Err(bad("Промежуточный файл изменён"));
            }
            done += len;
            if len < item.size {
                index = i;
                offset = len;
                if len > 0 {
                    tail = files::tail_hash(&mut f, len).map_err(disk)?
                }
            }
        }
    }
    if fs2::available_space(&root).map_err(disk)? < h.total - done {
        return Err(bad("Недостаточно свободного места для приёма"));
    }
    send(
        s,
        &Control::Resume {
            index,
            offset,
            tail,
        },
    )?;
    progress(app, id, done, false);
    let mut buf = vec![0u8; BLOCK];
    for (i, item) in list.iter().enumerate().skip(index) {
        if item.dir || item.size == 0 {
            continue;
        }
        app.change(id, |j| j.current = item.path.clone());
        let mut f = files::open_dest(&root, &item.path).map_err(disk)?;
        let mut pos = if i == index { offset } else { 0 };
        use std::io::{Seek, SeekFrom};
        if f.seek(SeekFrom::End(0))? != pos {
            return Err(bad("Файл изменился во время передачи"));
        }
        while pos < item.size {
            let incoming = response(app, id, s)?;
            let (cancel, _, paused) = flags(app, id);
            let mut remote = false;
            match incoming {
                Control::Idle(p) => remote = p,
                Control::Block { size, digest }
                    if size > 0 && size <= BLOCK && size as u64 <= item.size - pos =>
                {
                    s.read_exact(&mut buf[..size])?;
                    if hash(&buf[..size]) != digest {
                        return Err(bad("Не совпала контрольная сумма блока"));
                    }
                    f.write_all(&buf[..size]).map_err(disk)?;
                    pos += size as u64;
                    done += size as u64;
                }
                _ => return Err(bad("Получен некорректный блок файла")),
            }
            if cancel {
                send(s, &Control::Cancel)?;
                return Err(bad("Отменено"));
            }
            progress(app, id, done, remote);
            send(s, &Control::Ack(paused))?;
        }
        f.sync_data().map_err(disk)?;
    }
    if !matches!(response(app, id, s)?, Control::Finish) || done != h.total {
        return Err(bad("Получены не все файлы"));
    }
    if flags(app, id).0 {
        send(s, &Control::Cancel)?;
        return Err(bad("Отменено"));
    }
    if direct {
        return app.publish(id, &root, inbox, &list).map_err(disk);
    }
    if dest.try_exists()? {
        return Err(bad("Папка назначения занята"));
    }
    fs::rename(&root, &dest).map_err(disk)?;
    Ok(())
}
