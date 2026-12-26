use crate::*;
use files::Item;
use std::os::fd::FromRawFd;

fn storage(request: Value) -> io::Result<Value> {
    let (vm, bridge) = BRIDGE
        .get()
        .ok_or_else(|| io::Error::other("Нет доступа к хранилищу"))?;
    let mut env = vm.attach_current_thread().map_err(io::Error::other)?;
    let result = env
        .with_local_frame(8, |env| -> jni::errors::Result<String> {
            let input = env.new_string(request.to_string())?;
            let out = env
                .call_method(
                    bridge.as_obj(),
                    "storage",
                    "(Ljava/lang/String;)Ljava/lang/String;",
                    &[(&input).into()],
                )?
                .l()?;
            let reply = JString::from(out);
            let s: String = env.get_string(&reply)?.into();
            Ok(s)
        })
        .map_err(io::Error::other)?;
    let answer: Value = serde_json::from_str(&result)?;
    if let Some(error) = answer["error"].as_str() {
        return Err(io::Error::other(error.to_owned()));
    }
    Ok(answer)
}

fn open(request: Value) -> io::Result<File> {
    let fd = storage(request)?["fd"]
        .as_i64()
        .filter(|n| *n >= 0 && *n <= i32::MAX as i64)
        .ok_or_else(|| io::Error::other("Не удалось открыть файл"))?;
    // The Kotlin bridge relinquishes sole ownership via ParcelFileDescriptor.detachFd.
    Ok(unsafe { File::from_raw_fd(fd as i32) })
}

pub fn open_source(uri: &Path, item: &Item) -> io::Result<File> {
    open(json!({"op":"source","uri":uri,"size":item.size,"modified":item.modified}))
}

pub struct Destination {
    id: String,
}
impl Destination {
    pub fn prepare(app: &App, id: &str, _: &[Item]) -> io::Result<Self> {
        let tree = app.db.lock().unwrap().job(id).folder.clone();
        storage(json!({"op":"begin","id":id,"tree":tree}))?;
        Ok(Self { id: id.into() })
    }
    pub fn finalizing(&self) -> bool {
        false
    }
    pub fn directory(&self, item: &Item) -> io::Result<()> {
        storage(json!({"op":"directory","id":self.id,"item":item}))?;
        Ok(())
    }
    pub fn open(&self, item: &Item) -> io::Result<File> {
        open(json!({"op":"file","id":self.id,"item":item}))
    }
    pub fn available_space(&self) -> io::Result<u64> {
        Ok(storage(json!({"op":"space","id":self.id}))?["bytes"]
            .as_u64()
            .unwrap_or(u64::MAX))
    }
    pub fn publish(&self, app: &App, id: &str, _: &[Item]) -> io::Result<()> {
        let result = storage(json!({"op":"finish","id":id}))?;
        if let Some(title) = result["title"].as_str() {
            app.change(id, |j| j.title = title.into());
        }
        Ok(())
    }
}
