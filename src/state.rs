use crate::*;
use std::collections::{HashMap, HashSet};
use std::net::SocketAddrV4;
use std::sync::atomic::{AtomicBool, AtomicUsize};
use std::time::Instant;

#[derive(Clone, Serialize, Deserialize)]
pub struct Profile {
    pub name: String,
    pub avatar: String,
    pub inbox: PathBuf,
}
#[derive(Clone, Serialize, Deserialize, Default)]
pub struct Job {
    pub id: String,
    pub sending: bool,
    pub peer: String,
    pub title: String,
    pub total: u64,
    pub count: usize,
    pub time: i64,
    pub done: u64,
    pub state: String,
    pub message: String,
    pub paused: bool,
    pub approved: bool,
    pub folder: PathBuf,
    #[serde(default)]
    pub direct: bool,
    #[serde(skip)]
    pub code: String,
    #[serde(skip)]
    pub consent: bool,
    #[serde(skip)]
    pub current: String,
    #[serde(skip)]
    pub rate: u64,
    #[serde(skip)]
    pub connected: bool,
    #[serde(skip)]
    pub remote_paused: bool,
    #[serde(skip)]
    pub meter: Option<(Instant, u64)>,
}
impl Job {
    pub fn finished(&self) -> bool {
        matches!(self.state.as_str(), "done" | "cancelled" | "declined")
    }
    pub fn progress(&mut self, done: u64) {
        if let Some((at, last)) = self.meter {
            let secs = at.elapsed().as_secs_f64();
            if secs < 0.6 && done >= last {
                self.done = done;
                return;
            }
            self.rate = if secs > 0.0 {
                (done.saturating_sub(last) as f64 / secs) as u64
            } else {
                0
            };
        }
        self.meter = Some((Instant::now(), done));
        self.done = done;
    }
    pub fn status(&mut self, state: &str) {
        self.state = state.into();
        self.message.clear();
        self.rate = 0;
        self.meter = None;
        self.remote_paused = false;
        self.current.clear();
        self.code.clear();
        self.consent = false;
    }
    pub fn view(&self) -> Value {
        json!({"id":self.id,"sending":self.sending,"peer":self.peer,"title":self.title,"total":self.total,
        "count":self.count,"time":self.time,"done":self.done,"state":self.state,"message":self.message,
        "paused":self.paused,"code":self.code,"consent":self.consent,"current":self.current,"rate":self.rate,
        "remotePaused":self.remote_paused,"folder":self.folder,"connected":self.connected})
    }
}
#[derive(Serialize, Deserialize)]
pub struct Db {
    pub profile: Profile,
    pub jobs: Vec<Job>,
}
impl Db {
    pub fn job(&mut self, id: &str) -> &mut Job {
        self.jobs
            .iter_mut()
            .find(|j| j.id == id)
            .expect("registered transfer")
    }
}

#[derive(Clone)]
pub struct Peer {
    pub name: String,
    pub avatar: String,
    pub cert: String,
    pub addr: SocketAddrV4,
    pub seen: Instant,
}
pub struct App {
    pub home: PathBuf,
    pub db: Mutex<Db>,
    pub peers: Mutex<HashMap<String, Peer>>,
    pub identity: net::Identity,
    pub active: Mutex<HashSet<String>>,
    #[cfg(windows)]
    pub publishing: Mutex<()>,
    pub online: AtomicBool,
    pub notice: Mutex<String>,
    pub port: u16,
    pub ips: Mutex<Vec<String>>,
    pub refresh: AtomicBool,
    pub sessions: AtomicUsize,
    pub prepare: AtomicBool,
    pub stop: AtomicBool,
    pub probe: Mutex<Option<std::net::Ipv4Addr>>,
    #[cfg(test)]
    pub cut_at: std::sync::atomic::AtomicU64,
}

pub fn hash(data: &[u8]) -> String {
    format!("{:x}", Sha256::digest(data))
}
pub fn random() -> String {
    let mut buf = [0u8; 32];
    getrandom::fill(&mut buf).expect("CSPRNG");
    hash(&buf)
}

pub fn save(path: &Path, obj: &impl Serialize) -> io::Result<()> {
    let tmp = path.with_extension("tmp");
    let mut f = File::create(&tmp)?;
    serde_json::to_writer(&mut f, obj)?;
    f.sync_all()?;
    drop(f);
    fs::rename(tmp, path)
}

pub fn load<T: serde::de::DeserializeOwned>(path: &Path) -> io::Result<T> {
    Ok(serde_json::from_slice(&fs::read(path)?)?)
}

// Import once, while both the app lock and the old TCP port are held.
// Commit profile.json last so that a failed import can be retried safely.
#[cfg(windows)]
pub fn import_previous_profile(
    old: &Path,
    home: &Path,
    downloads: Option<&Path>,
) -> io::Result<()> {
    let profile = home.join("profile.json");
    if profile.try_exists()? || !old.join("profile.json").try_exists()? {
        return Ok(());
    }
    files::verify_dir(old)?;
    files::verify_dir(home)?;
    let mut db: Db = load(&old.join("profile.json"))?;
    if db.profile.inbox == downloads.unwrap_or(old).join("Orbit") {
        db.profile.inbox = downloads.unwrap_or(home).join("Orbita");
    }
    let jobs = home.join("jobs");
    fs::create_dir_all(&jobs)?;
    files::verify_dir(&jobs)?;
    let copy_record = |src: &Path, dst: &Path| -> io::Result<()> {
        files::check_link(&fs::symlink_metadata(src)?)?;
        if dst.try_exists()? {
            files::check_link(&fs::symlink_metadata(dst)?)?;
            if fs::read(src)? != fs::read(dst)? {
                return Err(io::Error::other(
                    "Профили устройств различаются. Данные не перезаписаны.",
                ));
            }
        } else {
            let tmp = dst.with_extension("import");
            let mut input = File::open(src)?;
            let mut output = File::create(&tmp)?;
            io::copy(&mut input, &mut output)?;
            output.sync_all()?;
            drop(output);
            fs::rename(tmp, dst)?;
        }
        Ok(())
    };
    copy_record(&old.join("device.json"), &home.join("device.json"))?;
    for job in &db.jobs {
        if job.id.len() != 64 || !job.id.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(io::Error::other("Некорректный номер передачи в истории"));
        }
        let name = format!("{}.json", job.id);
        let src = old.join("jobs").join(&name);
        if src.try_exists()? {
            files::verify_dir(&old.join("jobs"))?;
            copy_record(&src, &jobs.join(name))?;
        }
    }
    save(&profile, &db)
}

pub fn clean_name(s: &str) -> String {
    s.trim()
        .chars()
        .filter(|c| !c.is_control() && !matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
        .take(32)
        .collect()
}

impl App {
    pub fn new(home: PathBuf, inbox: PathBuf, port: u16) -> io::Result<Arc<Self>> {
        fs::create_dir_all(home.join("jobs"))?;
        let path = home.join("profile.json");
        let mut db: Db = if path.try_exists()? {
            load(&path)?
        } else {
            Db {
                profile: Profile {
                    name: clean_name(
                        &std::env::var("COMPUTERNAME").unwrap_or("Мой компьютер".into()),
                    ),
                    avatar: "blue".into(),
                    inbox,
                },
                jobs: vec![],
            }
        };
        for job in &mut db.jobs {
            if !job.finished() && job.state != "error" {
                job.status("waiting");
                if job.sending {
                    job.paused = true
                }
            }
        }
        let identity = net::identity(&home)?;
        save(&path, &db)?;
        Ok(Arc::new(Self {
            home,
            db: Mutex::new(db),
            peers: Mutex::default(),
            identity,
            active: Mutex::default(),
            #[cfg(windows)]
            publishing: Mutex::default(),
            online: AtomicBool::new(true),
            notice: Mutex::default(),
            port,
            ips: Mutex::default(),
            refresh: AtomicBool::new(true),
            sessions: AtomicUsize::new(0),
            prepare: AtomicBool::new(false),
            stop: AtomicBool::new(false),
            probe: Mutex::default(),
            #[cfg(test)]
            cut_at: std::sync::atomic::AtomicU64::new(0),
        }))
    }
    pub fn persist(&self, db: &Db) -> io::Result<()> {
        save(&self.home.join("profile.json"), db)
    }
    pub fn job_path(&self, id: &str) -> PathBuf {
        self.home.join("jobs").join(format!("{id}.json"))
    }
    pub fn notify(&self, msg: impl ToString) {
        *self.notice.lock().unwrap() = msg.to_string()
    }
    pub fn change(&self, id: &str, mutator: impl FnOnce(&mut Job)) {
        let mut db = self.db.lock().unwrap();
        let j = db.job(id);
        if !j.finished() {
            mutator(j)
        }
    }
    pub fn snapshot(&self) -> Value {
        let peers: Vec<_> = self
            .peers
            .lock()
            .unwrap()
            .iter()
            .filter(|(_, p)| p.seen.elapsed().as_secs() < 10)
            .map(|(id, p)| json!({"id":id,"name":p.name,"avatar":p.avatar,"ip":p.addr.ip()}))
            .collect();
        let db = self.db.lock().unwrap();
        let jobs: Vec<_> = db.jobs.iter().rev().map(Job::view).collect();
        json!({"me":db.profile,"jobs":jobs,"peers":peers,"ips":*self.ips.lock().unwrap(),
            "notice":std::mem::take(&mut *self.notice.lock().unwrap()),"busy":self.prepare.load(Ordering::Relaxed)})
    }
    pub fn action(self: &Arc<Self>, id: &str, action: &str, code: &str) -> io::Result<()> {
        let mut db = self.db.lock().unwrap();
        let Some(j) = db.jobs.iter_mut().find(|j| j.id == id && !j.finished()) else {
            return Ok(());
        };
        let mut restart = false;
        match action {
            "confirm" if j.state == "verify" && !code.is_empty() && code == j.code => {
                j.consent = true
            }
            "cancel" => {
                j.status(if j.state == "verify" {
                    "declined"
                } else {
                    "cancelled"
                });
                j.paused = false
            }
            "pause" => {
                j.paused = true;
                j.rate = 0;
                j.meter = None
            }
            "resume" => {
                j.paused = false;
                if j.state == "error" {
                    j.status("waiting")
                }
                restart = j.sending && !j.connected;
            }
            _ => return Ok(()),
        }
        self.persist(&db)?;
        drop(db);
        if restart {
            transfer::start(self.clone(), id.into());
        }
        Ok(())
    }
}
