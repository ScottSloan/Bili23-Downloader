//! 文件监听（草案 03 §4，P6）。
//!
//! 只报告哪些路径变了，以及变的是内容还是目录结构（[`Change`]），不进一步区分新建、改名、删除：
//! 三个平台给出的事件不一样，调用方重新检查这些路径即可。
//! 系统来不及送达（缓冲区溢出）、或者监听失效时，报告整个文件夹有变化。
//!
//! Windows 上监听要一直打开一个文件夹，打开期间它的**上级**都不能改名（它自己和下级不受影响）。所以不直接监听
//! 媒体库文件夹，而是监听最靠近盘符的那一层（在用户目录里时，是用户目录的下一层），再按路径过滤：
//! 往上只剩盘符或用户目录，本来就不会去改名。
//!
//! 监听期间要一直打开文件夹，只应用于固定安装的本地磁盘（[`crate::volume::is_fixed_disk`]）。

use std::path::{Component, Path, PathBuf};

use bili23_domain::{CoreError, ErrorCode};
use notify::event::ModifyKind;
use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher as _};

use crate::volume::real_path;

/// 一个正在进行的监听；丢弃时停止。
#[derive(Debug)]
pub struct Watch {
    _inner: RecommendedWatcher,
    target: Target,
}

impl Watch {
    /// 开始监听时的文件夹，与 [`target`] 现在的结果不同时，这个监听已经失效。
    pub const fn target(&self) -> &Target {
        &self.target
    }
}

/// 认出"还是不是同一个文件夹"：删掉重建、换成另一个同名的，都不是。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    /// 媒体库文件夹自己
    dir: imp::DirId,
    /// 实际监听的上层文件夹
    top: imp::DirId,
}

/// `dir` 现在是哪个文件夹；不存在时为 `None`。会阻塞，调用方放在阻塞线程中并设超时。
///
/// # Errors
///
/// 读不了（没有权限、磁盘出错），不能断定它不在了。
pub fn target(dir: &Path) -> std::io::Result<Option<Target>> {
    target_in(dir, dirs::home_dir().as_deref())
}

fn target_in(dir: &Path, home: Option<&Path>) -> std::io::Result<Option<Target>> {
    let real = real_path(dir);
    let top = anchor(&real, home.map(real_path).as_deref());
    let ids = imp::dir_id(&real).and_then(|dir| Ok((dir, imp::dir_id(top)?)));
    match ids {
        Ok((dir, top)) => Ok(Some(Target { dir, top })),
        Err(e)
            if matches!(
                e.kind(),
                std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory
            ) =>
        {
            Ok(None)
        }
        Err(e) => Err(e),
    }
}

#[cfg(windows)]
mod imp {
    use std::os::windows::fs::OpenOptionsExt as _;
    use std::os::windows::io::AsRawHandle as _;
    use std::path::Path;

    use windows_sys::Win32::Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, FILE_FLAG_BACKUP_SEMANTICS, GetFileInformationByHandle,
    };

    /// 卷序列号与文件编号。NTFS 的编号带有使用次数，删掉之后不会原样再用。
    pub(super) type DirId = (u32, u32, u32);

    #[allow(unsafe_code)] // 文件编号只有 C 接口（ADR-004 §4：platform 中的 FFI 逐处豁免）
    pub(super) fn dir_id(path: &Path) -> std::io::Result<DirId> {
        // 不申请任何访问权限，只查询属性；打开文件夹需要这个标志
        let f = std::fs::OpenOptions::new()
            .access_mode(0)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
            .open(path)?;
        // SAFETY: 全是整数的结构体，全零是合法的初值
        let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
        // SAFETY: 句柄在 `f` 存活期间有效，结构体指针有效
        if unsafe { GetFileInformationByHandle(f.as_raw_handle(), &raw mut info) } == 0 {
            return Err(std::io::Error::last_os_error());
        }
        Ok((
            info.dwVolumeSerialNumber,
            info.nFileIndexHigh,
            info.nFileIndexLow,
        ))
    }
}

#[cfg(unix)]
mod imp {
    use std::os::unix::fs::MetadataExt as _;
    use std::path::Path;

    /// 设备号、inode 与创建时间：inode 删掉之后可能马上再用，创建时间（文件系统支持时）用来区分。
    pub(super) type DirId = (u64, u64, Option<std::time::SystemTime>);

    pub(super) fn dir_id(path: &Path) -> std::io::Result<DirId> {
        let md = std::fs::metadata(path)?;
        Ok((md.dev(), md.ino(), md.created().ok()))
    }
}

/// 一处变化。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    /// 路径，前面部分的写法与传给 [`watch`] 的一致；上级文件夹改名、删除时，就是被监听的文件夹自己
    pub path: PathBuf,
    /// 新建、改名、删除，或者不知道具体变了什么：如果是文件夹，里面的文件都受影响。
    /// 为假时只是这个路径自己的内容或属性变了（文件夹里增减文件时，文件夹自己也会有这样一条）
    pub tree: bool,
}

/// 实际监听的文件夹：`dir` 本身，Windows 上见模块说明。
fn anchor<'a>(dir: &'a Path, home: Option<&Path>) -> &'a Path {
    if !cfg!(windows) {
        return dir;
    }
    let above = home
        .filter(|h| dir.starts_with(h) && dir != *h)
        .map_or(2, |h| h.components().count());
    // 盘符与根目录是两个部分（`D:`、`\\`）；从下往上找到恰好多一层的那个
    dir.ancestors()
        .find(|a| a.components().count() == above + 1)
        .unwrap_or(dir)
}

/// `path` 与 `real`（被监听文件夹的真实路径）的关系：在里面或就是它时，返回换成 `dir` 写法的路径
/// （Windows 不分大小写）；是它的上级时返回 `dir`（上级改名、删除时它也跟着变）；无关时为 `None`。
fn within(path: &Path, real: &Path, dir: &Path) -> Option<(PathBuf, bool)> {
    let same = |a: Component<'_>, b: Component<'_>| {
        a == b
            || (cfg!(windows)
                && a.as_os_str().to_string_lossy().to_lowercase()
                    == b.as_os_str().to_string_lossy().to_lowercase())
    };
    let mut rest = path.components();
    let mut want = real.components();
    loop {
        let Some(d) = want.next() else {
            let rest = rest.as_path();
            // `join("")` 会在末尾多一个分隔符
            return Some(if rest.as_os_str().is_empty() {
                (dir.to_path_buf(), true)
            } else {
                (dir.join(rest), true)
            });
        };
        match rest.next() {
            Some(p) if same(p, d) => {}
            Some(_) => return None,
            None => return Some((dir.to_path_buf(), false)),
        }
    }
}

/// 监听 `dir` 及其全部子文件夹；它的上级改名或删除时也会报告（能不能报告到最上面一层因平台而异，
/// 调用方应另外定时确认文件夹还在）。`on_change` 在监听线程中调用，应尽快返回。
///
/// # Errors
///
/// 文件夹不存在（`IO_NOT_FOUND`）、系统的监听数量用完（Linux 的 inotify 上限）等（`IO_OTHER`）。
pub fn watch(
    dir: &Path,
    on_change: impl Fn(Vec<Change>) + Send + 'static,
) -> Result<Watch, CoreError> {
    watch_in(dir, dirs::home_dir().as_deref(), on_change)
}

fn watch_in(
    dir: &Path,
    home: Option<&Path>,
    on_change: impl Fn(Vec<Change>) + Send + 'static,
) -> Result<Watch, CoreError> {
    let root = dir.to_path_buf();
    // 目标不存在时直接报错，不能因为上级存在就当作监听成功。系统报告的是真实路径
    // 先记下是哪个文件夹再开始监听：这中间换掉了的，下次核对时能发现
    let target = target_in(dir, home)
        .and_then(|t| t.ok_or_else(|| std::io::ErrorKind::NotFound.into()))
        .map_err(|e| watch_err(&notify::Error::io(e), dir))?;
    let real = real_path(dir);
    let top = anchor(&real, home.map(real_path).as_deref()).to_path_buf();
    let everything = {
        let root = root.clone();
        move || {
            vec![Change {
                path: root.clone(),
                tree: true,
            }]
        }
    };
    let mut inner = notify::recommended_watcher(move |r: notify::Result<Event>| match r {
        Ok(e) if e.need_rescan() || e.paths.is_empty() => on_change(everything()),
        // 只是读取或打开文件，内容没有变
        Ok(e) if matches!(e.kind, EventKind::Access(_)) => {}
        Ok(e) => {
            let tree = !matches!(
                e.kind,
                EventKind::Modify(ModifyKind::Any | ModifyKind::Data(_) | ModifyKind::Metadata(_))
            );
            let changes: Vec<Change> = e
                .paths
                .iter()
                .filter_map(|p| within(p, &real, &root))
                // 上级文件夹自己的内容变化（旁边多了个文件）与被监听的文件夹无关
                .filter(|(_, inside)| tree || *inside)
                .map(|(path, _)| Change { path, tree })
                .collect();
            if !changes.is_empty() {
                on_change(changes);
            }
        }
        Err(_) => on_change(everything()),
    })
    .map_err(|e| watch_err(&e, dir))?;
    inner
        .watch(&top, RecursiveMode::Recursive)
        .map_err(|e| watch_err(&e, dir))?;
    Ok(Watch {
        _inner: inner,
        target,
    })
}

fn watch_err(e: &notify::Error, dir: &Path) -> CoreError {
    let code = match &e.kind {
        notify::ErrorKind::PathNotFound => ErrorCode::IoNotFound,
        notify::ErrorKind::Io(io) if io.kind() == std::io::ErrorKind::NotFound => {
            ErrorCode::IoNotFound
        }
        notify::ErrorKind::Io(io) if io.kind() == std::io::ErrorKind::PermissionDenied => {
            ErrorCode::IoPermission
        }
        _ => ErrorCode::IoOther,
    };
    CoreError::new(code, e.to_string()).with("path", dir.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    use super::*;

    /// 等到有事件的路径满足条件。
    fn wait_for(rx: &mpsc::Receiver<Vec<Change>>, hit: impl Fn(&Path) -> bool) -> bool {
        wait_for_ms(rx, 5000, hit)
    }

    fn wait_for_ms(rx: &mpsc::Receiver<Vec<Change>>, ms: u64, hit: impl Fn(&Path) -> bool) -> bool {
        let end = Instant::now() + Duration::from_millis(ms);
        while let Some(left) = end.checked_duration_since(Instant::now()) {
            match rx.recv_timeout(left) {
                Ok(paths) if paths.iter().any(|c| hit(&c.path)) => return true,
                Ok(_) => {}
                Err(_) => return false,
            }
        }
        false
    }

    #[test]
    fn target_tells_a_recreated_folder_apart() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("top").join("lib");
        let now = || target_in(&dir, Some(tmp.path())).unwrap();
        assert_eq!(now(), None);
        std::fs::create_dir_all(&dir).unwrap();
        let first = now().unwrap();
        std::fs::write(dir.join("a"), b"x").unwrap();
        assert_eq!(now().unwrap(), first, "里面的变化不算");
        // 改名再改回来仍是同一个；删掉重建、换掉上层文件夹的不是
        let away = tmp.path().join("away");
        std::fs::rename(tmp.path().join("top"), &away).unwrap();
        assert_eq!(now(), None);
        std::fs::rename(&away, tmp.path().join("top")).unwrap();
        assert_eq!(now().unwrap(), first);
        std::fs::remove_dir_all(&dir).unwrap();
        std::fs::create_dir(&dir).unwrap();
        let second = now().unwrap();
        assert_ne!(second, first);
        std::fs::rename(tmp.path().join("top"), &away).unwrap();
        std::fs::create_dir(tmp.path().join("top")).unwrap();
        std::fs::rename(away.join("lib"), &dir).unwrap();
        // 只有 Windows 监听上层文件夹
        assert_eq!(now().unwrap() == second, !cfg!(windows));
    }

    #[test]
    fn reports_changes_and_does_not_block_the_folder() {
        let tmp = tempfile::tempdir().unwrap();
        // 不解析真实路径：Windows 上临时目录常常是短文件名，macOS 上经过链接，正好一并验证
        let base = tmp.path().to_path_buf();
        let parent = base.join("parent");
        let root = parent.join("root");
        std::fs::create_dir_all(root.join("sub")).unwrap();
        let file = root.join("sub").join("a.mp4");
        std::fs::write(&file, b"x").unwrap();

        let (tx, rx) = mpsc::channel();
        // 临时目录在用户目录里很深的地方；把 `base` 当作用户目录，等同于媒体库在 `用户目录\parent\root`
        let guard = watch_in(&root, Some(&base), move |p| {
            let _ = tx.send(p);
        })
        .unwrap();
        std::thread::sleep(Duration::from_millis(200));

        std::fs::rename(&file, root.join("b.mp4")).unwrap();
        assert!(wait_for(&rx, |p| p.ends_with("a.mp4")), "改名");
        std::fs::remove_file(root.join("b.mp4")).unwrap();
        assert!(wait_for(&rx, |p| p.ends_with("b.mp4")), "删除");

        // 监听期间，用户仍能改名、删除子文件夹，以及被监听的文件夹自己和它的上级
        std::fs::rename(root.join("sub"), root.join("sub2")).expect("子文件夹改名");
        std::fs::remove_dir(root.join("sub2")).expect("子文件夹删除");
        std::fs::rename(&root, parent.join("root2")).expect("被监听的文件夹改名");
        std::fs::rename(&parent, base.join("parent2")).expect("上级文件夹改名");
        // 改回来之后仍能收到变化
        std::fs::rename(base.join("parent2"), &parent).unwrap();
        std::fs::rename(parent.join("root2"), &root).unwrap();
        while rx.try_recv().is_ok() {}
        std::fs::write(root.join("c.mp4"), b"x").unwrap();
        assert!(wait_for(&rx, |p| p.ends_with("c.mp4")), "改回来之后");
        std::fs::write(parent.join("other.txt"), b"x").unwrap();
        assert!(
            !wait_for_ms(&rx, 300, |p| p.ends_with("other.txt")),
            "媒体库文件夹以外的不报告"
        );
        std::fs::rename(&parent, base.join("parent2")).unwrap();
        std::fs::remove_dir_all(base.join("parent2")).expect("删除");
        drop(guard);

        assert_eq!(
            watch(&base.join("missing"), |_| {}).unwrap_err().code,
            ErrorCode::IoNotFound
        );
    }

    #[cfg(windows)]
    #[test]
    fn anchors_below_drive_or_home() {
        let home = Path::new(r"C:\Users\me");
        for (dir, want) in [
            (r"D:\Media\Anime\Bili", r"D:\Media"),
            (r"D:\Media", r"D:\Media"),
            (r"D:\", r"D:\"),
            (r"C:\Users\me\Downloads\Bili", r"C:\Users\me\Downloads"),
            (r"C:\Users\me", r"C:\Users"),
        ] {
            assert_eq!(anchor(Path::new(dir), Some(home)), Path::new(want), "{dir}");
        }
        for (path, real, want) in [
            // 前面部分换成传入的写法，后面部分保留磁盘上的写法
            (
                r"D:\media\A.mp4",
                r"D:\Media",
                Some((r"X:\lnk\A.mp4", true)),
            ),
            (r"D:\media", r"D:\Media", Some((r"X:\lnk", true))),
            (r"D:\Media", r"D:\Media\Bili", Some((r"X:\lnk", false))),
            (r"D:\Media2", r"D:\Media", None),
            (r"D:\Other\Bili", r"D:\Media\Bili", None),
        ] {
            assert_eq!(
                within(Path::new(path), Path::new(real), Path::new(r"X:\lnk")),
                want.map(|(p, inside)| (PathBuf::from(p), inside)),
                "{path} {real}"
            );
        }
    }
}
