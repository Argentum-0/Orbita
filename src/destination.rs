use crate::*;
use files::Item;

pub struct Destination {
    root: PathBuf,
    dest: PathBuf,
    direct: bool,
    finalizing: bool,
}

impl Destination {
    pub fn prepare(app: &App, id: &str, list: &[Item]) -> io::Result<Self> {
        let (dest, direct) = {
            let mut db = app.db.lock().unwrap();
            let job = db.job(id);
            (job.folder.clone(), job.direct)
        };
        // Keep the original staging path for jobs started by older Windows versions.
        let (inbox, root) = if direct {
            (
                dest.as_path(),
                dest.join(format!(".orbita-{}.partial", &id[..32])),
            )
        } else {
            (
                dest.parent()
                    .ok_or_else(|| io::Error::other("Папка не выбрана"))?,
                transfer::partial_dir(&dest, id)?,
            )
        };
        fs::create_dir_all(inbox)?;
        files::verify_dir(inbox)?;
        let finalizing = if direct {
            app.receipt_path(id).try_exists()?
        } else if dest.try_exists()? {
            if root.try_exists()?
                || !list.iter().all(|i| {
                    files::target(&dest, &i.path)
                        .and_then(fs::symlink_metadata)
                        .is_ok_and(|m| {
                            files::check_link(&m).is_ok()
                                && m.is_dir() == i.dir
                                && (i.dir || m.len() == i.size)
                        })
                })
            {
                return Err(io::Error::other("Папка назначения уже существует"));
            }
            true
        } else {
            false
        };
        if !finalizing {
            if !root.try_exists()? {
                fs::create_dir(&root)?;
            }
            files::verify_dir(&root)?;
        }
        Ok(Self {
            root,
            dest,
            direct,
            finalizing,
        })
    }
    pub fn finalizing(&self) -> bool {
        self.finalizing
    }
    pub fn directory(&self, item: &Item) -> io::Result<()> {
        let path = files::target(&self.root, &item.path)?;
        if !path.try_exists()? {
            fs::create_dir(&path)?
        }
        files::verify_dir(&path)
    }
    pub fn open(&self, item: &Item) -> io::Result<File> {
        files::open_dest(&self.root, &item.path)
    }
    pub fn available_space(&self) -> io::Result<u64> {
        fs2::available_space(&self.root)
    }
    pub fn publish(&self, app: &App, id: &str, list: &[Item]) -> io::Result<()> {
        if self.direct {
            return app.publish(id, &self.root, &self.dest, list);
        }
        if self.finalizing {
            return Ok(());
        }
        if self.dest.try_exists()? {
            return Err(io::Error::other("Папка назначения занята"));
        }
        fs::rename(&self.root, &self.dest)
    }
}
