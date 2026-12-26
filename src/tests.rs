use crate::*;
use std::net::{Ipv4Addr, TcpListener};
use std::time::Instant;

fn test_home() -> PathBuf {
    let base = std::env::var_os("ORBITA_CHECK_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("checks"))
        .join(&random()[..12]);
    fs::create_dir_all(&base).unwrap();
    fs::canonicalize(base).unwrap()
}
fn pair() -> (Arc<App>, Arc<App>, PathBuf, String) {
    let base = test_home();
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let sender = App::new(base.join("sender"), base.join("incoming_A"), net::PORT).unwrap();
    let receiver = App::new(
        base.join("receiver"),
        base.join("incoming_B"),
        listener.local_addr().unwrap().port(),
    )
    .unwrap();
    net::listen(receiver.clone(), listener).unwrap();
    let key = net::register_loopback(&sender, &receiver);
    (sender, receiver, base, key)
}
fn job(app: &App, id: &str) -> Job {
    app.db
        .lock()
        .unwrap()
        .jobs
        .iter()
        .find(|j| j.id == id)
        .cloned()
        .unwrap_or_default()
}
fn wait_for(app: &App, id: &str, pred: impl Fn(&Job) -> bool) -> Job {
    let now = Instant::now();
    loop {
        let j = job(app, id);
        if pred(&j) {
            return j;
        }
        assert!(
            now.elapsed().as_secs() < 15 && j.state != "error",
            "{} / {:?}",
            j.view(),
            app.snapshot()
        );
        thread::sleep(Duration::from_millis(12));
    }
}
fn consent(a: &Arc<App>, b: &Arc<App>, id: &str) {
    let j = wait_for(a, id, |j| j.state == "verify");
    let r = wait_for(b, id, |j| j.state == "verify");
    assert_eq!(j.code, r.code);
    assert_eq!(j.code.len(), 6);
    a.action(id, "confirm", "incorrect").unwrap();
    assert!(!job(a, id).consent);
    b.action(id, "confirm", &r.code).unwrap();
    a.action(id, "confirm", &j.code).unwrap();
}

#[test]
fn transfer_pause_drop_reconnect_and_repeat() {
    let (a, b, base, key) = pair();
    let source = base.join("Фотографии");
    fs::create_dir_all(source.join("2026").join("Пустая папка")).unwrap();
    let content = (0..files::BLOCK * 14 + 79)
        .map(|i| (i % 251) as u8)
        .collect::<Vec<_>>();
    fs::write(source.join("2026").join("Архив.zip"), &content).unwrap();
    fs::write(source.join("2026").join("ноль.txt"), []).unwrap();
    fs::write(base.join("hello.txt"), b"Orbita").unwrap();
    let paths = vec![source, base.join("hello.txt")];
    a.cut_at.store((3 * files::BLOCK) as u64, Ordering::SeqCst);
    let id = transfer::queue(&a, &key, paths.clone()).unwrap();
    b.db.lock().unwrap().profile.name = "Другой".into();
    consent(&a, &b, &id);
    let j = wait_for(&a, &id, |j| j.state == "waiting" && j.done > 0);
    assert_eq!(j.done, (3 * files::BLOCK) as u64);
    b.action(&id, "pause", "").unwrap();
    let hold = wait_for(&a, &id, |j| j.remote_paused);
    thread::sleep(Duration::from_millis(700));
    assert_eq!(hold.done, job(&a, &id).done);
    a.action(&id, "pause", "").unwrap();
    b.action(&id, "resume", "").unwrap();
    wait_for(&b, &id, |j| j.remote_paused);
    a.action(&id, "resume", "").unwrap();
    wait_for(&a, &id, |j| j.state == "done");
    let dir = job(&b, &id).folder;
    assert_eq!(
        fs::read(dir.join("Фотографии/2026/Архив.zip")).unwrap(),
        content
    );
    assert!(dir.join("Фотографии/2026/Пустая папка").is_dir());
    assert_eq!(
        fs::metadata(dir.join("Фотографии/2026/ноль.txt"))
            .unwrap()
            .len(),
        0
    );
    assert_eq!(fs::read(dir.join("hello.txt")).unwrap(), b"Orbita");
    let id2 = transfer::queue(&a, &key, paths).unwrap();
    consent(&a, &b, &id2);
    wait_for(&a, &id2, |j| j.state == "done");
    let dir2 = job(&b, &id2).folder;
    assert_eq!(dir, base.join("incoming_B"));
    assert_eq!(dir, dir2);
    assert_eq!(fs::read(dir.join("hello (2).txt")).unwrap(), b"Orbita");
    assert_eq!(
        fs::read(dir.join("Фотографии (2)/2026/Архив.zip")).unwrap(),
        content
    );
    assert_eq!(fs::read_dir(dir).unwrap().count(), 4);
    let saved: Db = load(&b.home.join("profile.json")).unwrap();
    assert_eq!(saved.jobs.len(), 2);
    assert!(saved.jobs.iter().all(|j| j.state == "done"));
    b.stop.store(true, Ordering::Relaxed);
}

#[test]
fn declined_request_writes_no_files() {
    let (a, b, base, key) = pair();
    fs::write(base.join("test"), b"dont transfer").unwrap();
    let id = transfer::queue(&a, &key, vec![base.join("test")]).unwrap();
    wait_for(&b, &id, |j| j.state == "verify");
    b.action(&id, "cancel", "").unwrap();
    wait_for(&a, &id, |j| j.state == "declined");
    assert!(!base.join("incoming_B").exists());
    b.stop.store(true, Ordering::Relaxed);
}

#[test]
fn windows_paths_and_large_lengths() {
    let file = |s: &str| files::Item {
        path: s.into(),
        size: 9_000_000_001,
        dir: false,
        modified: 0,
    };
    for s in [
        "",
        "../out",
        "D:\\out",
        "x:stream",
        "CON.txt",
        "nul",
        "COM2.exe",
        "bad.",
        "folder/file",
        "/out",
        "..",
        "x\\..\\out",
        "prn .log",
        "x\u{202e}txt",
    ] {
        assert!(files::validate(&[file(s)]).is_err(), "path {s}");
    }
    assert!(files::validate(&[file("Test"), file("test")]).is_err());
    assert_eq!(
        files::validate(&[file("большой.bin")]).unwrap(),
        9_000_000_001
    );
}

#[test]
#[ignore = "Передаёт 4 ГиБ с небольшим на NTFS. Запускать явно."]
fn large_transfer_and_restart() {
    use std::{
        io::{Seek, SeekFrom},
        os::windows::{
            fs::{MetadataExt, OpenOptionsExt},
            io::AsRawHandle,
        },
        ptr::{null, null_mut},
    };
    use windows_sys::Win32::System::{
        IO::DeviceIoControl,
        Ioctl::{FSCTL_SET_COMPRESSION, FSCTL_SET_SPARSE},
    };
    let (a, b, base, key) = pair();
    let inbox = base.join("incoming_B");
    fs::create_dir_all(&inbox).unwrap();
    // NTFS compression for synthetic zeroes keeps this test small on disk.
    let mut transferred = 0;
    let compression = 1u16;
    {
        let dir = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .custom_flags(0x02000000)
            .open(&inbox)
            .unwrap();
        let ok = unsafe {
            DeviceIoControl(
                dir.as_raw_handle(),
                FSCTL_SET_COMPRESSION,
                (&compression as *const u16).cast(),
                2,
                null_mut(),
                0,
                &mut transferred,
                null_mut(),
            )
        };
        assert_ne!(ok, 0, "{}", io::Error::last_os_error());
    }
    assert_ne!(fs::metadata(&inbox).unwrap().file_attributes() & 0x800, 0);
    let path = base.join("Большой файл.bin");
    let len = (1u64 << 32) + 2 * files::BLOCK as u64 + 47;
    {
        let mut f = File::create(&path).unwrap();
        let ok = unsafe {
            DeviceIoControl(
                f.as_raw_handle(),
                FSCTL_SET_SPARSE,
                null(),
                0,
                null_mut(),
                0,
                &mut transferred,
                null_mut(),
            )
        };
        assert_ne!(ok, 0);
        f.write_all(b"Orbita").unwrap();
        f.seek(SeekFrom::Start((1u64 << 32) - 3)).unwrap();
        f.write_all(b"cross-boundary").unwrap();
        f.seek(SeekFrom::Start(len - 4)).unwrap();
        f.write_all(b"done").unwrap();
    }
    let cut = 1u64 << 32;
    a.cut_at.store(cut, Ordering::SeqCst);
    let id = transfer::queue(&a, &key, vec![path.clone()]).unwrap();
    consent(&a, &b, &id);
    let since = Instant::now();
    loop {
        let j = job(&a, &id);
        if j.state == "waiting" && j.done == cut {
            break;
        }
        assert!(
            j.state != "error" && since.elapsed().as_secs() < 240,
            "{:?}",
            j.view()
        );
        thread::sleep(Duration::from_millis(10))
    }
    a.stop.store(true, Ordering::SeqCst);
    wait_for(&b, &id, |j| j.state == "waiting" && j.done == cut);
    b.stop.store(true, Ordering::SeqCst);
    eprintln!(
        "Received {cut} bytes in {:?}. Restarting both endpoints.",
        since.elapsed()
    );
    thread::sleep(Duration::from_millis(180));
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let fresh_a = App::new(a.home.clone(), base.join("incoming_A"), net::PORT).unwrap();
    let fresh_b = App::new(b.home.clone(), inbox, listener.local_addr().unwrap().port()).unwrap();
    net::listen(fresh_b.clone(), listener).unwrap();
    assert_eq!(key, net::register_loopback(&fresh_a, &fresh_b));
    assert!(job(&fresh_a, &id).paused);
    fresh_a.action(&id, "resume", "").unwrap();
    wait_for(&fresh_a, &id, |j| j.state == "done");
    let final_job = job(&fresh_b, &id);
    let result = final_job.folder.join("Большой файл.bin");
    assert_eq!(final_job.done, len);
    assert_eq!(fs::metadata(&result).unwrap().len(), len);
    let digest = |p: &Path| {
        let mut f = File::open(p).unwrap();
        let mut data = vec![0; files::BLOCK];
        let mut h = Sha256::new();
        loop {
            let n = f.read(&mut data).unwrap();
            if n == 0 {
                break;
            }
            h.update(&data[..n])
        }
        format!("{:x}", h.finalize())
    };
    let expected = digest(&path);
    assert_eq!(expected, digest(&result));
    eprintln!("OK. SHA-256 {expected}, size {len}");
    fresh_b.stop.store(true, Ordering::SeqCst);
}

#[test]
fn discovery_exchange_and_avatar() {
    use std::net::UdpSocket;
    let (a, b, base, _) = pair();
    let pic = files::avatar(Path::new("ui/orbita.png")).unwrap();
    assert!(pic.len() < 12000 && pic.starts_with("/9j/"));
    {
        let mut db = b.db.lock().unwrap();
        db.profile.name = "Тестовый ПК".into();
        db.profile.avatar = pic.clone();
        b.persist(&db).unwrap();
    }
    let restored = App::new(b.home.clone(), base.join("incoming_B"), b.port).unwrap();
    assert_eq!(restored.identity.cert, b.identity.cert);
    let listener = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let addr = listener.local_addr().unwrap();
    net::discover(restored.clone(), listener).unwrap();
    let socket = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    socket
        .set_read_timeout(Some(Duration::from_secs(3)))
        .unwrap();
    let mut buffer = [0; 16384];
    a.peers.lock().unwrap().clear();
    socket.send_to(&net::beacon(&a, true), addr).unwrap();
    let (n, from) = socket.recv_from(&mut buffer).unwrap();
    assert_eq!(from, addr);
    assert!(!net::register(&a, Ipv4Addr::LOCALHOST, &buffer[..n]));
    let view = a.snapshot();
    assert_eq!(view["peers"][0]["name"], "Тестовый ПК");
    assert_eq!(view["peers"][0]["avatar"], pic);
    assert_eq!(restored.snapshot()["peers"].as_array().unwrap().len(), 1);
    assert!(!net::register(
        &a,
        Ipv4Addr::LOCALHOST,
        &net::beacon(&a, true)
    ));
    assert_eq!(a.peers.lock().unwrap().len(), 1);
    assert!(!net::local(Ipv4Addr::new(8, 8, 8, 8)));
    b.stop.store(true, Ordering::Relaxed);
    restored.stop.store(true, Ordering::Relaxed);
}

#[test]
fn empty_folder_and_empty_file() {
    let (a, b, base, key) = pair();
    fs::create_dir(base.join("Пустая папка")).unwrap();
    fs::write(base.join("0.txt"), b"").unwrap();
    let id = transfer::queue(
        &a,
        &key,
        vec![base.join("Пустая папка"), base.join("0.txt")],
    )
    .unwrap();
    consent(&a, &b, &id);
    wait_for(&a, &id, |j| j.state == "done");
    let r = job(&b, &id);
    assert_eq!(r.total, 0);
    assert!(r.folder.join("Пустая папка").is_dir());
    assert!(r.folder.join("0.txt").is_file());
    b.stop.store(true, Ordering::Relaxed);
}

#[test]
fn simultaneous_transfers_in_both_directions() {
    let base = test_home();
    let endpoint = |name: &str| {
        let tcp = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let app = App::new(
            base.join(name),
            base.join(name).join("receive"),
            tcp.local_addr().unwrap().port(),
        )
        .unwrap();
        net::listen(app.clone(), tcp).unwrap();
        app
    };
    let a = endpoint("A");
    let b = endpoint("B");
    let ka = net::register_loopback(&b, &a);
    let kb = net::register_loopback(&a, &b);
    let pa = a.home.join("Одинаковое имя.txt");
    let pb = b.home.join("Одинаковое имя.txt");
    fs::write(&pa, b"A").unwrap();
    fs::write(&pb, b"B").unwrap();
    let ab = transfer::queue(&a, &kb, vec![pa]).unwrap();
    let ba = transfer::queue(&b, &ka, vec![pb]).unwrap();
    consent(&a, &b, &ab);
    consent(&b, &a, &ba);
    wait_for(&a, &ab, |j| j.state == "done");
    wait_for(&b, &ba, |j| j.state == "done");
    assert_eq!(
        fs::read(job(&a, &ba).folder.join("Одинаковое имя.txt")).unwrap(),
        b"B"
    );
    assert_eq!(
        fs::read(job(&b, &ab).folder.join("Одинаковое имя.txt")).unwrap(),
        b"A"
    );
    a.stop.store(true, Ordering::Relaxed);
    b.stop.store(true, Ordering::Relaxed);
}

#[test]
fn changed_source_is_not_silently_sent() {
    let (a, b, base, key) = pair();
    let path = base.join("test.dat");
    fs::write(&path, b"first").unwrap();
    let id = transfer::queue(&a, &key, vec![path.clone()]).unwrap();
    wait_for(&b, &id, |j| j.state == "verify");
    fs::write(path, b"different file").unwrap();
    consent(&a, &b, &id);
    let j = wait_for(&a, &id, |j| j.state == "error");
    assert!(j.message.contains("изменился"));
    assert!(!job(&b, &id).folder.join("test.dat").exists());
    b.stop.store(true, Ordering::Relaxed);
}

#[test]
fn upgrade_preserves_profile_identity_history_and_partial_paths() {
    let base = test_home();
    let old = base.join("previous");
    let new = base.join("OrbitaLAN");
    let downloads = base.join("Downloads");
    let initial = App::new(old.clone(), downloads.join("Orbit"), net::PORT).unwrap();
    let id = random();
    let old_folder = downloads
        .join("Orbit")
        .join("Orbit 2026-01-01 10-00-00 abcdef12");
    let mut db = initial.db.lock().unwrap();
    db.profile.name = "Мой ноутбук".into();
    db.profile.avatar = "violet".into();
    db.jobs.push(Job {
        id: id.clone(),
        state: "waiting".into(),
        folder: old_folder.clone(),
        ..Job::default()
    });
    initial.persist(&db).unwrap();
    save(&initial.job_path(&id), &"pending").unwrap();
    drop(db);
    fs::create_dir_all(&new).unwrap();
    import_previous_profile(&old, &new, Some(&downloads)).unwrap();
    let upgraded = App::new(new.clone(), downloads.join("Orbita"), net::PORT).unwrap();
    assert_eq!(upgraded.identity.cert, initial.identity.cert);
    assert_eq!(load::<String>(&upgraded.job_path(&id)).unwrap(), "pending");
    let mut db = upgraded.db.lock().unwrap();
    assert_eq!(db.profile.name, "Мой ноутбук");
    assert_eq!(db.profile.avatar, "violet");
    assert_eq!(db.profile.inbox, downloads.join("Orbita"));
    assert_eq!(db.jobs[0].folder, old_folder);
    assert_eq!(
        transfer::partial_dir(&old_folder, &id).unwrap(),
        downloads
            .join("Orbit")
            .join(format!(".orbit-{}.partial", &id[..32]))
    );
    assert_eq!(
        transfer::partial_dir(&db.profile.inbox.join("Orbita 2026"), &id).unwrap(),
        downloads
            .join("Orbita")
            .join(format!(".orbita-{}.partial", &id[..32]))
    );
    db.profile.name = "Обновлённое имя".into();
    upgraded.persist(&db).unwrap();
    import_previous_profile(&old, &new, Some(&downloads)).unwrap();
    assert_eq!(
        load::<Db>(&new.join("profile.json")).unwrap().profile.name,
        "Обновлённое имя"
    );
    assert_eq!(
        load::<Db>(&old.join("profile.json")).unwrap().profile.name,
        "Мой ноутбук"
    );
}

#[test]
fn upgrade_respects_custom_inbox() {
    let base = test_home();
    let old = base.join("previous");
    let new = base.join("OrbitaLAN");
    let custom = base.join("Диск для обмена");
    App::new(old.clone(), custom.clone(), net::PORT).unwrap();
    fs::create_dir_all(&new).unwrap();
    import_previous_profile(&old, &new, Some(&base.join("Downloads"))).unwrap();
    assert_eq!(
        load::<Db>(&new.join("profile.json")).unwrap().profile.inbox,
        custom
    );
}

#[test]
fn selected_downloads_deleted_without_touching_siblings_or_originals() {
    let (a, b, base, key) = pair();
    let folder = base.join("Данные");
    let inbox = base.join("incoming_B");
    fs::create_dir_all(folder.join("empty")).unwrap();
    fs::create_dir_all(&inbox).unwrap();
    fs::write(folder.join("a.txt"), b"alpha").unwrap();
    fs::write(folder.join("b.txt"), b"beta").unwrap();
    fs::write(inbox.join("notes.txt"), b"local").unwrap();
    fs::write(base.join("notes.txt"), b"sender").unwrap();
    let id = transfer::queue(&a, &key, vec![folder.clone(), base.join("notes.txt")]).unwrap();
    consent(&a, &b, &id);
    wait_for(&a, &id, |j| j.state == "done");
    assert_eq!(job(&b, &id).folder, inbox);
    assert!(b.delete_history(&id, 5, &[0]).is_err());
    assert!(b.delete_history(&id, 5, &[99]).is_err());
    assert!(a.delete_history(&id, 5, &[1]).is_err());
    assert_eq!(
        b.review(&id).unwrap()["review"]["files"][3]["name"],
        "notes (2).txt"
    );
    fs::write(inbox.join("Данные/mine"), b"extra").unwrap();
    b.delete_history(&id, 5, &[1, 4]).unwrap();
    assert!(!inbox.join("Данные/a.txt").exists());
    assert!(!inbox.join("notes (2).txt").exists());
    assert!(inbox.join("Данные/b.txt").exists());
    assert!(inbox.join("Данные/empty").is_dir());
    assert_eq!(job(&b, &id).total, 4);
    assert_eq!(job(&b, &id).count, 3);
    b.stop.store(true, Ordering::Relaxed);
    let restored = App::new(b.home.clone(), inbox.clone(), net::PORT).unwrap();
    assert!(restored.delete_history(&id, 5, &[1, 2]).is_err());
    restored.delete_history(&id, 3, &[1, 2]).unwrap();
    assert!(restored.db.lock().unwrap().jobs.is_empty());
    assert!(
        load::<Db>(&b.home.join("profile.json"))
            .unwrap()
            .jobs
            .is_empty()
    );
    assert_eq!(fs::read(inbox.join("notes.txt")).unwrap(), b"local");
    assert_eq!(fs::read(inbox.join("Данные/mine")).unwrap(), b"extra");
    assert!(!inbox.join("Данные/b.txt").exists());
    assert!(!inbox.join("Данные/empty").exists());
    assert!(!b.receipt_path(&id).exists());
    a.delete_history(&id, 5, &[]).unwrap();
    assert_eq!(fs::read(folder.join("a.txt")).unwrap(), b"alpha");
    assert_eq!(fs::read(base.join("notes.txt")).unwrap(), b"sender");
}

#[test]
fn deletion_refuses_replaced_files_and_handles_missing_files() {
    let (a, b, base, key) = pair();
    let source = base.join("one.txt");
    fs::write(&source, b"first").unwrap();
    let id = transfer::queue(&a, &key, vec![source]).unwrap();
    consent(&a, &b, &id);
    wait_for(&a, &id, |j| j.state == "done");
    let one = job(&b, &id).folder.join("one.txt");
    fs::rename(&one, base.join("moved")).unwrap();
    fs::write(&one, b"other").unwrap();
    assert!(b.delete_history(&id, 1, &[0]).is_err());
    assert_eq!(fs::read(&one).unwrap(), b"other");
    assert_eq!(job(&b, &id).count, 1);
    fs::rename(&one, base.join("moved2")).unwrap();
    b.delete_history(&id, 1, &[0]).unwrap();
    assert!(b.db.lock().unwrap().jobs.is_empty());
    b.stop.store(true, Ordering::Relaxed);
}

#[test]
fn legacy_folder_is_scoped_to_its_history_entry() {
    let base = test_home();
    let id = random();
    let inbox = base.join("Orbita");
    let app = App::new(base.join("app"), inbox.clone(), net::PORT).unwrap();
    let folder = inbox.join(format!("Orbita 2026-01-01 11-11-11 {}", &id[..8]));
    fs::create_dir_all(&folder).unwrap();
    fs::write(inbox.join("test.txt"), b"other").unwrap();
    fs::write(folder.join("test.txt"), b"hello").unwrap();
    app.db.lock().unwrap().jobs.push(Job {
        id: id.clone(),
        state: "done".into(),
        count: 1,
        total: 5,
        folder: folder.clone(),
        title: "test.txt".into(),
        ..Default::default()
    });
    let row = app.review(&id).unwrap();
    assert_eq!(row["review"]["files"][0]["name"], "test.txt");
    app.delete_history(&id, 1, &[0]).unwrap();
    assert!(!folder.exists());
    assert_eq!(fs::read(inbox.join("test.txt")).unwrap(), b"other");
}
