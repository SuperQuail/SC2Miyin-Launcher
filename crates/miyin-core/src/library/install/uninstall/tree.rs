//! Windows 大组件撤装。固定已校验的目录，在单个组件内并行清理普通文件。
//! 目录、只读文件和不适合分批的树仍交给标准库处理。
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
const FILE_SHARE_READ: u32 = 1;

struct Batch {
    // 一直持有到全部工作线程退出，防止扫描之后有人重命名目录或换成 junction。
    directories: Vec<File>,
    files: Vec<PathBuf>,
}

fn collect(root: &Path) -> io::Result<Option<Batch>> {
    let mut batch = Batch {
        directories: Vec::new(),
        files: Vec::new(),
    };
    let mut pending = vec![root.to_owned()];
    while let Some(dir) = pending.pop() {
        let handle = OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
            .open(&dir)?;
        let meta = handle.metadata()?;
        if !meta.is_dir() || meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return Ok(None);
        }
        batch.directories.push(handle);
        for entry in fs::read_dir(&dir)? {
            let entry = entry?;
            let meta = entry.metadata()?;
            if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
                return Ok(None);
            }
            if meta.is_dir() {
                pending.push(entry.path());
            } else if meta.is_file() && !meta.permissions().readonly() {
                batch.files.push(entry.path());
            }
            // 超大目录树沿用标准库的流式处理，限制句柄和路径占用。
            if batch.files.len() > 32768 || batch.directories.len() + pending.len() > 2048 {
                return Ok(None);
            }
        }
    }
    Ok(Some(batch))
}

pub(super) fn remove_files(root: &Path) -> io::Result<()> {
    let threads = std::thread::available_parallelism()
        .map_or(1, usize::from)
        .min(8);
    if threads < 2 || !root.is_absolute() {
        return Ok(());
    }
    // 扫描未完成时尚未写盘，继续走标准库原有流程。
    let Ok(Some(batch)) = collect(root) else {
        return Ok(());
    };
    if batch.files.len() < 32 {
        return Ok(());
    }
    if crate::safety::resolve(root).as_deref().ok() != Some(root) {
        return Err(io::Error::other("组件目录在撤装前发生变化"));
    }
    let _ = writeln!(
        io::stderr(),
        "Removing installed component: {}",
        root.display()
    );
    std::thread::scope(|scope| {
        let mut tasks = Vec::new();
        for paths in batch.files.chunks(batch.files.len().div_ceil(threads)) {
            tasks.push(std::thread::Builder::new().spawn_scoped(
                scope,
                move || -> io::Result<()> {
                    for file in paths {
                        match fs::remove_file(file) {
                            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
                            result => result?,
                        }
                    }
                    Ok(())
                },
            )?);
        }
        for task in tasks {
            task.join()
                .map_err(|_| io::Error::other("组件清理线程异常退出"))??;
        }
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn directory_handles_keep_scanned_paths_in_place_until_workers_finish() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("assets");
        fs::create_dir(&dir).unwrap();
        fs::write(dir.join("sample"), b"data").unwrap();
        let pinned = collect(temp.path()).unwrap().unwrap();
        assert_eq!(pinned.files, [dir.join("sample")]);
        let new_path = temp.path().join("moved");
        assert!(fs::rename(&dir, &new_path).is_err());
        drop(pinned);
        fs::rename(&dir, &new_path).unwrap();
    }

    #[test]
    fn links_never_enter_a_worker_batch() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("component");
        fs::create_dir(&dir).unwrap();
        let outside = temp.path().join("outside");
        fs::create_dir(&outside).unwrap();
        fs::write(outside.join("keep"), b"original").unwrap();
        if let Err(e) = std::os::windows::fs::symlink_dir(&outside, dir.join("link")) {
            // 未开启开发者模式的 Windows 可能不授予创建符号链接的权限。
            if e.raw_os_error() == Some(1314) {
                return;
            }
            panic!("{e}");
        }
        assert!(collect(&dir).unwrap().is_none());
        super::super::remove_tree(&dir).unwrap();
        assert_eq!(fs::read(outside.join("keep")).unwrap(), b"original");
    }
}
