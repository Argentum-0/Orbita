use crate::*;
use files::Item;
use std::{
    collections::{HashMap, HashSet},
    io::ErrorKind,
    os::windows::{
        ffi::OsStrExt,
        fs::{MetadataExt, OpenOptionsExt},
        io::AsRawHandle,
    },
};
use windows_sys::Win32::Storage::FileSystem::{
    BY_HANDLE_FILE_INFORMATION, DELETE, FILE_DISPOSITION_INFO, FILE_FLAG_BACKUP_SEMANTICS,
    FILE_FLAG_OPEN_REPARSE_POINT, FILE_READ_ATTRIBUTES, FileDispositionInfo,
    GetFileInformationByHandle, MoveFileW, SetFileInformationByHandle,
};

// Only the receiver records local names and identities. The sender's manifest
// and the shared downloads directory are never used as a list of files to erase.
#[derive(Serialize, Deserialize)]
struct Receipt {
    items: Vec<Item>,
    identities: Vec<(u32, u64)>,
}

fn changed() -> io::Error {
    io::Error::other("Файл перемещён, изменён или заменён. Проверьте папку приёма.")
}

fn inspect(path: &Path, item: &Item, delete: bool) -> io::Result<(File, (u32, u64), u64)> {
    let mut options = File::options();
    options
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS)
        .access_mode(FILE_READ_ATTRIBUTES | if delete { DELETE } else { 0 });
    if delete {
        options.share_mode(1);
    }
    let file = options.open(path)?;
    let meta = file.metadata()?;
    files::check_link(&meta)?;
    if meta.is_dir() != item.dir || (!item.dir && meta.len() != item.size) {
        return Err(changed());
    }
    let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
    if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } == 0 {
        return Err(io::Error::last_os_error());
    }
    let index = (info.nFileIndexHigh as u64) << 32 | info.nFileIndexLow as u64;
    Ok((
        file,
        (info.dwVolumeSerialNumber, index),
        meta.last_write_time(),
    ))
}

fn available(inbox: &Path, item: &Item, used: &mut HashSet<String>) -> io::Result<String> {
    let (stem, ext) = match item.path.rsplit_once('.') {
        Some((stem, ext)) if !item.dir && !stem.is_empty() => (stem, format!(".{ext}")),
        _ => (item.path.as_str(), String::new()),
    };
    for n in 1u32.. {
        let name = if n == 1 {
            item.path.clone()
        } else {
            let suffix = format!(" ({n}){ext}");
            let mut base = stem.to_owned();
            while base.encode_utf16().count() + suffix.encode_utf16().count() > 255 {
                base.pop().ok_or_else(changed)?;
            }
            if base.is_empty() {
                return Err(changed());
            }
            format!("{base}{suffix}")
        };
        if !used.insert(name.to_lowercase()) {
            continue;
        }
        match fs::symlink_metadata(inbox.join(&name)) {
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(name),
            Err(e) => return Err(e),
            Ok(_) => (),
        }
    }
    Err(io::Error::other("Не удалось подобрать свободное имя"))
}

// MoveFileW fails if a different program creates the target after planning.
fn move_new(from: &Path, to: &Path) -> io::Result<()> {
    let wide = |p: &Path| p.as_os_str().encode_wide().chain([0]).collect::<Vec<_>>();
    if unsafe { MoveFileW(wide(from).as_ptr(), wide(to).as_ptr()) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

impl Receipt {
    fn record(root: &Path, items: &[Item], inbox: Option<&Path>) -> io::Result<Self> {
        let mut names = HashMap::new();
        let mut used = HashSet::new();
        let mut saved = Vec::with_capacity(items.len());
        let mut identities = Vec::with_capacity(items.len());
        for item in items {
            let path = files::target(root, &item.path)?;
            let (_, identity, modified) = inspect(&path, item, false)?;
            let mut local = item.clone();
            local.modified = modified;
            if let Some(inbox) = inbox {
                if let Some((head, tail)) = item.path.split_once('/') {
                    local.path = format!("{}/{tail}", names.get(head).ok_or_else(changed)?);
                } else {
                    local.path = available(inbox, item, &mut used)?;
                    names.insert(item.path.as_str(), local.path.clone());
                }
            }
            identities.push(identity);
            saved.push(local);
        }
        Ok(Self {
            items: saved,
            identities,
        })
    }

    fn read(path: &Path) -> io::Result<Self> {
        let r: Self = load(path)?;
        files::validate(&r.items)?;
        if r.items.len() != r.identities.len() {
            return Err(changed());
        }
        Ok(r)
    }

    fn checked(&self, root: &Path, index: usize, rel: &str, delete: bool) -> io::Result<File> {
        let path = files::target(root, rel)?;
        let item = &self.items[index];
        let (file, id, modified) = inspect(&path, item, delete)?;
        if id != self.identities[index] || (!item.dir && modified != item.modified) {
            return Err(changed());
        }
        Ok(file)
    }

    // List individual files and empty folders, including those inside a tree.
    fn leaves(&self) -> Vec<usize> {
        let parents: HashSet<_> = self
            .items
            .iter()
            .filter_map(|i| i.path.rsplit_once('/').map(|(p, _)| p))
            .collect();
        self.items
            .iter()
            .enumerate()
            .filter_map(|(i, item)| (!parents.contains(item.path.as_str())).then_some(i))
            .collect()
    }
}

impl App {
    pub fn receipt_path(&self, id: &str) -> PathBuf {
        self.home.join("jobs").join(format!("{id}.received.json"))
    }

    pub fn publish(&self, id: &str, root: &Path, inbox: &Path, items: &[Item]) -> io::Result<()> {
        let _lock = self.publishing.lock().unwrap();
        files::verify_dir(inbox)?;
        let path = self.receipt_path(id);
        // Persist the plan before the first move. On restart the same file IDs
        // distinguish already-published items from unrelated namesakes.
        let receipt = if path.try_exists()? {
            Receipt::read(&path)?
        } else {
            let receipt = Receipt::record(root, items, Some(inbox))?;
            save(&path, &receipt)?;
            receipt
        };
        if receipt.items.len() != items.len() {
            return Err(changed());
        }
        let target = fs::canonicalize(inbox)?;
        let stage = target.join(root.file_name().ok_or_else(changed)?);
        if root.parent() != Some(inbox) {
            return Err(changed());
        }
        for (i, source) in items
            .iter()
            .enumerate()
            .filter(|(_, s)| !s.path.contains('/'))
        {
            let name = &receipt.items[i].path;
            if !files::safe_part(name) {
                return Err(changed());
            }
            match receipt.checked(root, i, &source.path, false) {
                Ok(_) => move_new(&stage.join(&source.path), &target.join(name))?,
                Err(e) if e.kind() == ErrorKind::NotFound => {
                    receipt.checked(inbox, i, name, false)?;
                }
                Err(e) => return Err(e),
            }
        }
        // Never recursively remove anything left in the staging folder.
        let _ = fs::remove_dir(root);
        self.change(id, |job| job.title = transfer::summary(&receipt.items));
        Ok(())
    }
}

impl Receipt {
    fn erase(&mut self, root: &Path, selected: &[usize]) -> io::Result<()> {
        let leaves = self.leaves();
        let wanted: HashSet<_> = selected.iter().copied().collect();
        if wanted.is_empty() || leaves.iter().filter(|i| wanted.contains(i)).count() != wanted.len()
        {
            return Err(io::Error::other("Выберите файлы из списка"));
        }
        let mut keep = HashSet::new();
        for index in leaves.iter().filter(|i| !wanted.contains(i)) {
            let mut path = self.items[*index].path.as_str();
            while keep.insert(path) {
                let Some((parent, _)) = path.rsplit_once('/') else {
                    break;
                };
                path = parent;
            }
        }
        let remove: Vec<_> = self
            .items
            .iter()
            .enumerate()
            .filter_map(|(i, item)| (!keep.contains(item.path.as_str())).then_some(i))
            .collect();
        // Preflight the entire selection. Then check each opened handle again
        // and mark that exact object for deletion, never a path supplied by JS.
        for deleting in [false, true] {
            for &i in remove.iter().rev() {
                let item = &self.items[i];
                let handle = match self.checked(root, i, &item.path, true) {
                    Ok(file) => file,
                    Err(e) if e.kind() == ErrorKind::NotFound => continue,
                    Err(e) => return Err(e),
                };
                if !deleting {
                    continue;
                }
                let info = FILE_DISPOSITION_INFO { DeleteFile: true };
                let result = unsafe {
                    SetFileInformationByHandle(
                        handle.as_raw_handle(),
                        FileDispositionInfo,
                        (&info as *const FILE_DISPOSITION_INFO).cast(),
                        std::mem::size_of_val(&info) as u32,
                    )
                };
                if result == 0 {
                    let err = io::Error::last_os_error();
                    // User-created siblings must survive even when the last
                    // downloaded file in this directory has been deleted.
                    if !item.dir || err.kind() != ErrorKind::DirectoryNotEmpty {
                        return Err(err);
                    }
                }
            }
        }
        let keep: Vec<_> = self
            .items
            .iter()
            .map(|i| keep.contains(i.path.as_str()))
            .collect();
        let mut flags = keep.iter();
        self.items.retain(|_| *flags.next().unwrap());
        let mut flags = keep.iter();
        self.identities.retain(|_| *flags.next().unwrap());
        Ok(())
    }
}

impl App {
    fn finished_job(&self, id: &str) -> io::Result<Job> {
        if id.len() != 64 || !id.bytes().all(|c| c.is_ascii_hexdigit()) {
            return Err(changed());
        }
        self.db
            .lock()
            .unwrap()
            .jobs
            .iter()
            .find(|j| j.id == id && j.finished())
            .cloned()
            .ok_or_else(|| io::Error::other("Передача ещё идёт или уже удалена"))
    }

    pub fn review(&self, id: &str) -> io::Result<Value> {
        let job = self.finished_job(id)?;
        let mut rows = vec![];
        if !job.sending && job.state == "done" {
            let path = self.receipt_path(id);
            if !job.direct && !path.try_exists()? {
                // Older versions only recorded a dedicated, dated folder.
                // Never scan the shared inbox or infer ownership from a name alone.
                let folder = job
                    .folder
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("");
                if !(folder.starts_with("Orbita ") || folder.starts_with("Orbit "))
                    || !folder.ends_with(&format!(" {}", &id[..8]))
                {
                    return Err(changed());
                }
                if job.folder.try_exists()? {
                    files::verify_dir(&job.folder)?;
                    let roots = fs::read_dir(&job.folder)?
                        .map(|e| e.map(|d| d.path()))
                        .collect::<io::Result<Vec<_>>>()?;
                    if roots.is_empty() {
                        return Ok(json!({"review":{"id":id,"count":job.count,"files":[]}}));
                    }
                    let root_count = roots.len();
                    let package = files::collect(roots)?;
                    if package.items.len() != job.count
                        || files::validate(&package.items)? != job.total
                        || !package
                            .items
                            .iter()
                            .filter(|i| !i.path.contains('/'))
                            .any(|i| {
                                if root_count == 1 {
                                    i.path == job.title
                                } else {
                                    format!("{} и ещё {}", i.path, root_count - 1) == job.title
                                }
                            })
                    {
                        return Err(changed());
                    }
                    save(&path, &Receipt::record(&job.folder, &package.items, None)?)?;
                }
            }
            if job.direct || path.try_exists()? {
                let receipt = Receipt::read(&path)?;
                for i in receipt.leaves() {
                    let item = &receipt.items[i];
                    rows.push(json!({"index":i,"name":item.path,"dir":item.dir,"size":item.size}));
                }
            }
        }
        Ok(json!({"review":{"id":id,"count":job.count,"files":rows}}))
    }

    pub fn delete_history(&self, id: &str, count: usize, selected: &[usize]) -> io::Result<Value> {
        let mut job = self.finished_job(id)?;
        if count != job.count {
            return Err(changed());
        }
        if !self.active.lock().unwrap().insert(id.to_owned()) {
            return Err(io::Error::other(
                "Передача завершается. Повторите через несколько секунд.",
            ));
        }
        let result = (|| {
            let path = self.receipt_path(id);
            let mut remove_job = true;
            if !job.sending && job.state == "done" {
                if !job.direct && !path.try_exists()? {
                    if !selected.is_empty()
                        || (job.folder.try_exists()? && fs::read_dir(&job.folder)?.next().is_some())
                    {
                        return Err(changed());
                    }
                } else {
                    let mut receipt = Receipt::read(&path)?;
                    if receipt.items.len() != count {
                        return Err(changed());
                    }
                    receipt.erase(&job.folder, selected)?;
                    remove_job = receipt.items.is_empty();
                    if !remove_job {
                        job.total = files::validate(&receipt.items)?;
                        job.done = job.total;
                        job.count = receipt.items.len();
                        job.title = transfer::summary(&receipt.items);
                        save(&path, &receipt)?;
                    } else if !job.direct {
                        let _ = fs::remove_dir(&job.folder);
                    }
                }
            } else if !selected.is_empty() {
                return Err(changed());
            }
            let mut db = self.db.lock().unwrap();
            let index = db
                .jobs
                .iter()
                .position(|j| j.id == id && j.finished())
                .ok_or_else(changed)?;
            let previous = db.jobs.remove(index);
            if !remove_job {
                db.jobs.insert(index, job);
            }
            if let Err(e) = self.persist(&db) {
                if !remove_job {
                    db.jobs.remove(index);
                }
                db.jobs.insert(index, previous);
                return Err(e);
            }
            if remove_job {
                let _ = fs::remove_file(self.job_path(id));
                let _ = fs::remove_file(path);
            }
            Ok(json!({"deleted":true,"files":selected.len()}))
        })();
        self.active.lock().unwrap().remove(id);
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interrupted_publication_resumes_without_overwriting_or_duplicating() {
        let home = std::env::var_os("ORBITA_CHECK_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("checks"))
            .join(random());
        let inbox = home.join("inbox");
        let root = inbox.join(".test.partial");
        let app = App::new(home, inbox.clone(), net::PORT).unwrap();
        let id = random();
        app.db.lock().unwrap().jobs.push(Job {
            id: id.clone(),
            ..Job::default()
        });
        fs::create_dir_all(&root).unwrap();
        fs::write(inbox.join("book.pdf"), b"mine").unwrap();
        fs::write(root.join("book.pdf"), b"theirs").unwrap();
        fs::write(root.join("two"), b"second").unwrap();
        let list = files::collect(vec![root.join("book.pdf"), root.join("two")])
            .unwrap()
            .items;
        let receipt = Receipt::record(&root, &list, Some(&inbox)).unwrap();
        save(&app.receipt_path(&id), &receipt).unwrap();
        assert!(move_new(&root.join("book.pdf"), &inbox.join("book.pdf")).is_err());
        move_new(&root.join("book.pdf"), &inbox.join("book (2).pdf")).unwrap();
        app.publish(&id, &root, &inbox, &list).unwrap();
        app.publish(&id, &root, &inbox, &list).unwrap();
        assert_eq!(fs::read(inbox.join("book.pdf")).unwrap(), b"mine");
        assert_eq!(fs::read(inbox.join("book (2).pdf")).unwrap(), b"theirs");
        assert_eq!(fs::read(inbox.join("two")).unwrap(), b"second");
        assert_eq!(fs::read_dir(inbox).unwrap().count(), 3);
    }
}
