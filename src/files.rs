use crate::*;
use std::collections::HashSet;
use std::io::{Seek, SeekFrom};
#[cfg(windows)]
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};

pub const BLOCK: usize = 1024 * 1024;
pub const MAX_ITEMS: usize = 100_000;
pub const MAX_FRAME: usize = 32 * 1024 * 1024;

#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
pub struct Item {
    pub path: String,
    pub dir: bool,
    pub size: u64,
    pub modified: u64,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Package {
    pub items: Vec<Item>,
    // Absolute source paths never leave the sending computer.
    pub sources: Vec<PathBuf>,
}

fn invalid(s: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, s.into())
}

pub fn safe_part(s: &str) -> bool {
    let base = s
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end()
        .to_ascii_uppercase();
    !(s.is_empty()
        || s.ends_with(['.', ' '])
        || s.encode_utf16().count() > 255
        || s.chars().any(|c| {
            c.is_control()
                || "<>:\"/\\|?*".contains(c)
                || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
        })
        || matches!(
            base.as_str(),
            "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
        )
        || (base.starts_with("COM") || base.starts_with("LPT"))
            && base.chars().count() == 4
            && base.ends_with([
                '0', '1', '2', '3', '4', '5', '6', '7', '8', '9', '¹', '²', '³',
            ]))
}

pub fn validate(list: &[Item]) -> io::Result<u64> {
    if list.is_empty() || list.len() > MAX_ITEMS {
        return Err(invalid("Выберите от 1 до 100 000 файлов и папок"));
    }
    let mut names = HashSet::new();
    let mut dirs = HashSet::new();
    let mut total = 0u64;
    for item in list {
        let name = item.path.to_lowercase();
        if item.path.encode_utf16().count() > 30_000
            || !item.path.split('/').all(safe_part)
            || !names.insert(name.clone())
            || item.dir && item.size != 0
            || name
                .rsplit_once('/')
                .is_some_and(|(p, _)| !dirs.contains(p))
        {
            return Err(invalid(format!(
                "Повторяющееся или недопустимое имя для Windows — {}",
                item.path
            )));
        }
        if item.dir {
            dirs.insert(name);
        }
        total = total
            .checked_add(item.size)
            .ok_or_else(|| invalid("Суммарный размер слишком велик"))?;
    }
    Ok(total)
}

#[cfg(windows)]
pub fn check_link(m: &fs::Metadata) -> io::Result<()> {
    if m.file_attributes() & 0x400 != 0 {
        Err(invalid(
            "Ссылки, точки соединения и облачные файлы не поддерживаются",
        ))
    } else {
        Ok(())
    }
}

#[cfg(windows)]
pub fn collect(paths: Vec<PathBuf>) -> io::Result<Package> {
    let mut package = Package {
        items: vec![],
        sources: vec![],
    };
    let mut todo: Vec<_> = paths
        .into_iter()
        .rev()
        .map(|p| (p, String::new()))
        .collect();
    let mut meta_bytes = 0;
    while let Some((path, parent)) = todo.pop() {
        let name = path
            .file_name()
            .and_then(|v| v.to_str())
            .ok_or_else(|| invalid("Выберите файл или папку внутри диска"))?;
        let rel = if parent.is_empty() {
            name.into()
        } else {
            format!("{parent}/{name}")
        };
        let m = fs::symlink_metadata(&path)?;
        check_link(&m)?;
        meta_bytes += rel.len() + 100;
        if package.items.len() >= MAX_ITEMS || meta_bytes > MAX_FRAME - 65536 {
            return Err(invalid(
                "Слишком много объектов. Разделите отправку на части",
            ));
        }
        if m.is_dir() {
            let mut children = fs::read_dir(&path)?
                .map(|e| e.map(|d| d.path()))
                .collect::<io::Result<Vec<_>>>()?;
            children.sort();
            todo.extend(children.into_iter().rev().map(|p| (p, rel.clone())));
        } else if !m.is_file() {
            return Err(invalid("Можно отправлять только обычные файлы и папки"));
        }
        package.items.push(Item {
            path: rel,
            dir: m.is_dir(),
            size: if m.is_dir() { 0 } else { m.len() },
            modified: m.last_write_time(),
        });
        package.sources.push(path);
    }
    validate(&package.items)?;
    Ok(package)
}

#[cfg(windows)]
pub fn open_source(path: &Path, item: &Item) -> io::Result<File> {
    check_link(&fs::symlink_metadata(path)?)?;
    let f = fs::OpenOptions::new().read(true).share_mode(1).open(path)?;
    let m = f.metadata()?;
    if m.len() != item.size || m.last_write_time() != item.modified {
        return Err(invalid(format!("Исходный файл изменился — {}", item.path)));
    }
    Ok(f)
}

// All incoming paths are relative to a private per-transfer directory. Check each
// ancestor again when resuming. Never follow junctions or reuse files with hard links.
#[cfg(windows)]
pub fn verify_dir(path: &Path) -> io::Result<()> {
    let m = fs::symlink_metadata(path)?;
    check_link(&m)?;
    if !m.is_dir() {
        return Err(invalid("Ожидалась папка"));
    }
    Ok(())
}
#[cfg(windows)]
pub fn target(root: &Path, rel: &str) -> io::Result<PathBuf> {
    verify_dir(root)?;
    let mut path = root.to_path_buf();
    let mut parts = rel.split('/').peekable();
    while let Some(part) = parts.next() {
        if !safe_part(part) {
            return Err(invalid("Недопустимый путь"));
        }
        path.push(part);
        if parts.peek().is_some() {
            verify_dir(&path)?;
        }
    }
    Ok(path)
}

#[cfg(windows)]
pub fn open_dest(root: &Path, rel: &str) -> io::Result<File> {
    use std::{mem::zeroed, os::windows::io::AsRawHandle};
    use windows_sys::Win32::Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, GetFileInformationByHandle,
    };
    let path = target(root, rel)?;
    let file = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .custom_flags(0x00200000)
        .share_mode(1)
        .open(path)?;
    check_link(&file.metadata()?)?;
    let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { zeroed() };
    if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } == 0 {
        return Err(io::Error::last_os_error());
    }
    if info.nNumberOfLinks != 1 {
        return Err(invalid("Небезопасный файл в папке приёма"));
    }
    Ok(file)
}

pub fn tail_hash(file: &mut File, offset: u64) -> io::Result<String> {
    let start = offset.saturating_sub(BLOCK as u64);
    file.seek(SeekFrom::Start(start))?;
    let mut buf = vec![0; (offset - start) as usize];
    file.read_exact(&mut buf)?;
    Ok(hash(&buf))
}

#[cfg(windows)]
pub fn avatar(path: &Path) -> io::Result<String> {
    use image::{ImageReader, Limits, codecs::jpeg::JpegEncoder, imageops::FilterType};
    let mut reader = ImageReader::open(path)?.with_guessed_format()?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(12000);
    limits.max_image_height = Some(12000);
    limits.max_alloc = Some(300_000_000);
    reader.limits(limits);
    let pic = reader
        .decode()
        .map_err(|_| invalid("Выберите изображение PNG, JPEG или WebP до 12 000 пикселей"))?;
    let mut bytes = Vec::new();
    let small = pic.resize_to_fill(80, 80, FilterType::Lanczos3).to_rgb8();
    JpegEncoder::new_with_quality(&mut bytes, 76)
        .encode_image(&small)
        .map_err(io::Error::other)?;
    Ok(BASE64.encode(bytes))
}

#[cfg(target_os = "android")]
pub use crate::destination::open_source;
