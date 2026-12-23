//! 卷识别（草案 03 §5.2；ADR-004：放在 platform 层）。
//!
//! 用来区分"未接入"和"已删除"：根目录不见了时，看它所在的卷还在不在、是不是登记时的那个卷。
//!
//! | 平台 | 标识 | 挂载位置 |
//! |---|---|---|
//! | Windows | 卷 GUID（`\\?\Volume{…}\`）；没有 GUID 时（`subst` 盘符）用卷序列号与指向的文件夹；网络共享用 UNC | 盘符或挂载目录 |
//! | macOS | 设备号 + `statfs` 的 `f_mntfromname`（来源设备） | `f_mntonname`（例如 `/Volumes/<名称>`） |
//! | Linux | mountinfo 中的文件系统 UUID（`/dev/disk/by-uuid`），没有时用设备号与文件系统类型 | 挂载点 |
//!
//! `path` 本身可以不存在：从最近一个存在的上级目录判断；一直到根都不存在（例如盘符已经消失）时返回 `None`。
//! 会阻塞（离线的网络盘上可能很久），调用方放在阻塞线程中并设超时。

use std::path::{Path, PathBuf};

/// 卷的标识与挂载位置。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VolumeInfo {
    /// 稳定的标识
    pub id: String,
    /// 挂载位置
    pub mount: String,
}

/// 最近一个存在的上级（含自身）。
fn existing_ancestor(path: &Path) -> Option<PathBuf> {
    let mut p = Some(path);
    while let Some(cur) = p {
        if cur.as_os_str().is_empty() {
            return None;
        }
        if cur.symlink_metadata().is_ok() {
            return Some(cur.to_path_buf());
        }
        p = cur.parent();
    }
    None
}

/// `path` 所在的卷。
pub fn volume_of(path: &Path) -> Option<VolumeInfo> {
    let existing = existing_ancestor(path)?;
    imp::volume_of(&existing)
}

/// 当前接入的本地卷（硬盘、U 盘等；不含网络共享与光驱），用来找"换了盘符的那块盘"。
/// 只列出有自己盘符或挂载点的卷。
pub fn mounted() -> Vec<VolumeInfo> {
    imp::mounted()
}

/// `path` 是否在固定安装的本地磁盘上。监听文件只用于这种磁盘：监听要一直打开文件夹，
/// 在 USB 硬盘、U 盘、虚拟磁盘上会让系统无法安全弹出，网络盘上则不可靠。判断不了时返回 `false`。
pub fn is_fixed_disk(path: &Path) -> bool {
    existing_ancestor(path).is_some_and(|p| imp::is_fixed_disk(&real_path(&p)))
}

/// 解析链接、短文件名（`PROGRA~1`）之后的路径；Windows 上去掉 `\\?\` 前缀。解析不了时原样返回。
pub(crate) fn real_path(path: &Path) -> PathBuf {
    let Ok(real) = std::fs::canonicalize(path) else {
        return path.to_path_buf();
    };
    if cfg!(windows)
        && let Some(s) = real.to_str().and_then(|s| s.strip_prefix(r"\\?\"))
        && s.as_bytes().get(1) == Some(&b':')
    {
        return PathBuf::from(s);
    }
    real
}

#[cfg(windows)]
mod imp {
    use std::os::windows::ffi::OsStrExt;
    use std::path::{Component, Path, Prefix};

    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Storage::FileSystem::{
        BusType1394, BusTypeFileBackedVirtual, BusTypeMmc, BusTypeSd, BusTypeUsb, BusTypeVirtual,
        CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, GetDriveTypeW, GetLogicalDrives,
        GetVolumeInformationW, GetVolumeNameForVolumeMountPointW, GetVolumePathNameW,
        OPEN_EXISTING,
    };
    use windows_sys::Win32::System::IO::DeviceIoControl;
    use windows_sys::Win32::System::Ioctl::{
        IOCTL_STORAGE_QUERY_PROPERTY, PropertyStandardQuery, STORAGE_DEVICE_DESCRIPTOR,
        STORAGE_PROPERTY_QUERY, StorageDeviceProperty,
    };

    /// `GetDriveTypeW` 的返回值（windows-sys 把这几个常量放在另一个 feature 里）。
    const DRIVE_REMOVABLE: u32 = 2;
    const DRIVE_FIXED: u32 = 3;

    use super::VolumeInfo;

    fn wide(s: &std::ffi::OsStr) -> Vec<u16> {
        s.encode_wide().chain(std::iter::once(0)).collect()
    }

    fn from_wide(buf: &[u16]) -> String {
        let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        String::from_utf16_lossy(&buf[..end])
    }

    #[allow(unsafe_code)] // Win32 卷信息只有 C 接口（ADR-004 §4：platform 中的 FFI 逐处豁免）
    pub(super) fn volume_of(path: &Path) -> Option<VolumeInfo> {
        let p = wide(path.as_os_str());
        let mut mount = [0u16; 1024];
        // SAFETY: 缓冲区长度与传入的长度一致，字符串以 0 结尾
        let ok = unsafe { GetVolumePathNameW(p.as_ptr(), mount.as_mut_ptr(), 1024) };
        if ok == 0 {
            return subst_drive(path);
        }
        let mount_s = from_wide(&mount);
        if mount_s.starts_with("\\\\") && !mount_s.starts_with("\\\\?\\") {
            return Some(VolumeInfo {
                id: format!("unc:{}", mount_s.to_lowercase()),
                mount: mount_s,
            });
        }
        let mut guid = [0u16; 64];
        // SAFETY: 同上；挂载点以反斜杠结尾（GetVolumePathNameW 的输出满足）
        let ok =
            unsafe { GetVolumeNameForVolumeMountPointW(mount.as_ptr(), guid.as_mut_ptr(), 64) };
        if ok != 0 {
            return Some(VolumeInfo {
                id: from_wide(&guid).to_lowercase(),
                mount: mount_s,
            });
        }
        subst_drive(path)
    }

    /// `subst` 盘符没有卷 GUID，对它问挂载点得到的也不是盘符：用盘符根目录的卷序列号，加上它指向的文件夹
    /// （同一块盘上可以有几个 `subst` 盘符，序列号都一样）。
    #[allow(unsafe_code)] // 同上
    fn subst_drive(path: &Path) -> Option<VolumeInfo> {
        let Some(Component::Prefix(prefix)) = path.components().next() else {
            return None;
        };
        let Prefix::Disk(letter) = prefix.kind() else {
            return None;
        };
        let mount = format!("{}:\\", char::from(letter).to_ascii_uppercase());
        let root = wide(std::ffi::OsStr::new(&mount));
        let mut serial = 0u32;
        // SAFETY: 不需要的输出都传空指针与 0 长度
        let ok = unsafe {
            GetVolumeInformationW(
                root.as_ptr(),
                std::ptr::null_mut(),
                0,
                &raw mut serial,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                0,
            )
        };
        let target = super::real_path(Path::new(&mount));
        (ok != 0).then(|| VolumeInfo {
            id: format!(
                "serial:{serial:08x}:{}",
                target.to_string_lossy().to_lowercase()
            ),
            mount,
        })
    }

    #[allow(unsafe_code)] // 同上
    fn drive_type(root: &str) -> u32 {
        let r = wide(std::ffi::OsStr::new(root));
        // SAFETY: 以 0 结尾的字符串
        unsafe { GetDriveTypeW(r.as_ptr()) }
    }

    #[allow(unsafe_code)] // 同上
    pub(super) fn mounted() -> Vec<VolumeInfo> {
        // SAFETY: 没有参数
        let mask = unsafe { GetLogicalDrives() };
        (0u8..26)
            .filter(|i| mask & (1 << i) != 0)
            .map(|i| format!("{}:\\", char::from(b'A' + i)))
            .filter(|root| matches!(drive_type(root), DRIVE_FIXED | DRIVE_REMOVABLE))
            .filter_map(|root| volume_of(Path::new(&root)))
            .collect()
    }

    pub(super) fn is_fixed_disk(path: &Path) -> bool {
        let Some(v) = volume_of(path) else {
            return false;
        };
        // USB 硬盘的盘符类型也是"固定"，还要看总线。没有卷 GUID 的（subst、网络共享）不算
        v.id.starts_with("\\\\?\\volume{")
            && drive_type(&v.mount) == DRIVE_FIXED
            && bus_is_internal(&v.id)
    }

    /// 卷所在的设备是否接在内部总线上。只查询设备属性，不需要管理员权限。
    #[allow(unsafe_code)] // 同上
    fn bus_is_internal(volume: &str) -> bool {
        let name = wide(std::ffi::OsStr::new(volume.trim_end_matches('\\')));
        // SAFETY: 字符串以 0 结尾；访问权限为 0，只用来查询属性
        let handle = unsafe {
            CreateFileW(
                name.as_ptr(),
                0,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                std::ptr::null(),
                OPEN_EXISTING,
                0,
                std::ptr::null_mut(),
            )
        };
        if handle == INVALID_HANDLE_VALUE {
            return false;
        }
        let query = STORAGE_PROPERTY_QUERY {
            PropertyId: StorageDeviceProperty,
            QueryType: PropertyStandardQuery,
            AdditionalParameters: [0],
        };
        // 描述符后面跟着变长的厂商信息；用 u64 数组保证对齐
        let mut buf = [0u64; 128];
        let mut read = 0u32;
        // SAFETY: 输入、输出缓冲区的长度与传入的一致，句柄有效
        let ok = unsafe {
            DeviceIoControl(
                handle,
                IOCTL_STORAGE_QUERY_PROPERTY,
                (&raw const query).cast(),
                u32::try_from(size_of::<STORAGE_PROPERTY_QUERY>()).unwrap_or(0),
                buf.as_mut_ptr().cast(),
                u32::try_from(size_of_val(&buf)).unwrap_or(0),
                &raw mut read,
                std::ptr::null_mut(),
            )
        };
        // SAFETY: 句柄由上面打开，只关闭一次
        unsafe { CloseHandle(handle) };
        if ok == 0 || (read as usize) < size_of::<STORAGE_DEVICE_DESCRIPTOR>() {
            return false;
        }
        // SAFETY: 缓冲区足够大、已对齐，内容由系统写入
        let desc = unsafe { &*buf.as_ptr().cast::<STORAGE_DEVICE_DESCRIPTOR>() };
        #[allow(non_upper_case_globals)] // 系统头文件中的名字
        let external = matches!(
            desc.BusType,
            BusTypeUsb
                | BusType1394
                | BusTypeSd
                | BusTypeMmc
                | BusTypeVirtual
                | BusTypeFileBackedVirtual
        );
        !external && !desc.RemovableMedia
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::MetadataExt;
    use std::path::Path;

    use super::VolumeInfo;

    fn c_text(buf: &[libc::c_char]) -> String {
        let bytes: Vec<u8> = buf
            .iter()
            .take_while(|&&b| b != 0)
            .map(|&b| b.cast_unsigned())
            .collect();
        String::from_utf8_lossy(&bytes).into_owned()
    }

    #[allow(unsafe_code)] // statfs 只有 C 接口（ADR-004 §4：platform 中的 FFI 逐处豁免）
    pub(super) fn volume_of(path: &Path) -> Option<VolumeInfo> {
        // `fsid_t` 的字段在 macOS 的 libc 绑定中不公开：设备号取自 std，statfs 只用来取挂载点与来源设备
        let dev = std::fs::metadata(path).ok()?.dev();
        let c = CString::new(path.as_os_str().as_bytes()).ok()?;
        // SAFETY: statfs 结构体全零是合法的初值；c 以 0 结尾
        let mut st: libc::statfs = unsafe { std::mem::zeroed() };
        // SAFETY: 传入有效的路径与结构体指针
        if unsafe { libc::statfs(c.as_ptr(), &raw mut st) } != 0 {
            return None;
        }
        Some(VolumeInfo {
            id: format!("dev:{dev:x}:{}", c_text(&st.f_mntfromname)),
            mount: c_text(&st.f_mntonname),
        })
    }

    pub(super) fn mounted() -> Vec<VolumeInfo> {
        let mut out: Vec<VolumeInfo> = volume_of(Path::new("/")).into_iter().collect();
        for e in std::fs::read_dir("/Volumes")
            .into_iter()
            .flatten()
            .flatten()
        {
            if let Some(v) = volume_of(&e.path())
                && v.id.contains(":/dev/")
                && !out.contains(&v)
            {
                out.push(v);
            }
        }
        out
    }

    /// 外接的盘都挂在 `/Volumes` 下（内部的其他分区也在，一并不监听）。
    pub(super) fn is_fixed_disk(path: &Path) -> bool {
        volume_of(path).is_some_and(|v| v.id.contains(":/dev/") && !v.mount.starts_with("/Volumes"))
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
mod imp {
    use std::os::unix::fs::MetadataExt;
    use std::path::Path;

    use super::VolumeInfo;

    /// mountinfo 中的转义（`\040` 等八进制）。
    fn unescape(s: &str) -> String {
        let b = s.as_bytes();
        let mut out = Vec::with_capacity(b.len());
        let mut i = 0;
        while i < b.len() {
            if b[i] == b'\\' && i + 4 <= b.len() && b[i + 1..i + 4].iter().all(u8::is_ascii_digit) {
                let v = u8::from_str_radix(&s[i + 1..i + 4], 8).unwrap_or(b'?');
                out.push(v);
                i += 4;
            } else {
                out.push(b[i]);
                i += 1;
            }
        }
        String::from_utf8_lossy(&out).into_owned()
    }

    /// 解析 mountinfo，找到设备号为 `majmin`、挂载点是 `path` 前缀中最长的那一行：返回（挂载点, 文件系统类型, 来源）。
    pub(crate) fn find_mount(
        mountinfo: &str,
        majmin: &str,
        path: &Path,
    ) -> Option<(String, String, String)> {
        let mut best: Option<(String, String, String)> = None;
        for line in mountinfo.lines() {
            let Some((left, right)) = line.split_once(" - ") else {
                continue;
            };
            let f: Vec<&str> = left.split(' ').collect();
            let r: Vec<&str> = right.split(' ').collect();
            if f.len() < 5 || r.len() < 2 || f[2] != majmin {
                continue;
            }
            let mp = unescape(f[4]);
            if !path.starts_with(&mp) {
                continue;
            }
            if best.as_ref().is_none_or(|b| mp.len() > b.0.len()) {
                best = Some((mp, r[0].to_owned(), unescape(r[1])));
            }
        }
        best
    }

    fn uuid_of(source: &str) -> Option<String> {
        let target = std::fs::canonicalize(source).ok()?;
        for e in std::fs::read_dir("/dev/disk/by-uuid").ok()?.flatten() {
            if std::fs::canonicalize(e.path()).ok().as_ref() == Some(&target) {
                return Some(e.file_name().to_string_lossy().into_owned());
            }
        }
        None
    }

    pub(super) fn volume_of(path: &Path) -> Option<VolumeInfo> {
        let md = std::fs::metadata(path).ok()?;
        let dev = md.dev();
        let major = ((dev >> 8) & 0xfff) | ((dev >> 32) & !0xfff);
        let minor = (dev & 0xff) | ((dev >> 12) & !0xff);
        let majmin = format!("{major}:{minor}");
        let canon = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        let info = std::fs::read_to_string("/proc/self/mountinfo")
            .ok()
            .and_then(|m| find_mount(&m, &majmin, &canon));
        let (mount, fstype, source) =
            info.unwrap_or_else(|| ("/".into(), String::new(), String::new()));
        let id = uuid_of(&source)
            .map_or_else(|| format!("dev:{majmin}:{fstype}"), |u| format!("uuid:{u}"));
        Some(VolumeInfo { id, mount })
    }

    /// 来源是块设备的挂载：（挂载点, 设备）。
    fn block_mounts(mountinfo: &str) -> Vec<(String, String)> {
        mountinfo
            .lines()
            .filter_map(|line| {
                let (left, right) = line.split_once(" - ")?;
                let mp = left.split(' ').nth(4)?;
                let source = unescape(right.split(' ').nth(1)?);
                source.starts_with("/dev/").then(|| (unescape(mp), source))
            })
            .collect()
    }

    pub(super) fn mounted() -> Vec<VolumeInfo> {
        let info = std::fs::read_to_string("/proc/self/mountinfo").unwrap_or_default();
        block_mounts(&info)
            .into_iter()
            .filter_map(|(mp, _)| volume_of(Path::new(&mp)))
            .collect()
    }

    pub(super) fn is_fixed_disk(path: &Path) -> bool {
        let Some(v) = volume_of(path) else {
            return false;
        };
        let info = std::fs::read_to_string("/proc/self/mountinfo").unwrap_or_default();
        let Some((_, source)) = block_mounts(&info)
            .into_iter()
            .find(|(mp, _)| *mp == v.mount)
        else {
            return false;
        };
        let Some(dev) = std::fs::canonicalize(source)
            .ok()
            .and_then(|p| Some(p.file_name()?.to_string_lossy().into_owned()))
        else {
            return false;
        };
        // `/sys/class/block/sdb1` 指向 `…/usb2/…/block/sdb/sdb1`；`removable` 在整块盘的目录里
        std::fs::canonicalize(format!("/sys/class/block/{dev}")).is_ok_and(|p| {
            let removable = [Some(p.as_path()), p.parent()]
                .into_iter()
                .flatten()
                .any(|d| {
                    std::fs::read_to_string(d.join("removable")).is_ok_and(|s| s.trim() == "1")
                });
            !removable && !p.to_string_lossy().contains("/usb")
        })
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn block_devices_only() {
            let m = "22 1 8:1 / / rw shared:1 - ext4 /dev/sda1 rw\n\
                     40 22 0:45 / /mnt/my\\040disk rw - tmpfs tmpfs rw\n\
                     41 22 8:17 / /media/my\\040usb rw - ext4 /dev/sdb1 rw\n";
            assert_eq!(
                block_mounts(m),
                [
                    ("/".to_owned(), "/dev/sda1".to_owned()),
                    ("/media/my usb".to_owned(), "/dev/sdb1".to_owned())
                ]
            );
        }

        #[test]
        fn mountinfo_parsing() {
            let m = "22 1 8:1 / / rw,relatime shared:1 - ext4 /dev/sda1 rw\n\
                     40 22 0:45 / /mnt/my\\040disk rw - tmpfs tmpfs rw,size=4096k\n";
            assert_eq!(
                find_mount(m, "0:45", Path::new("/mnt/my disk/lib")),
                Some(("/mnt/my disk".into(), "tmpfs".into(), "tmpfs".into()))
            );
            assert_eq!(
                find_mount(m, "8:1", Path::new("/home/x")),
                Some(("/".into(), "ext4".into(), "/dev/sda1".into()))
            );
            assert_eq!(find_mount(m, "9:9", Path::new("/")), None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_volume_for_dir_file_and_missing_child() {
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("a.txt");
        std::fs::write(&f, b"x").unwrap();
        let a = volume_of(dir.path()).unwrap();
        let b = volume_of(&f).unwrap();
        let c = volume_of(&dir.path().join("missing").join("deeper")).unwrap();
        assert_eq!(a, b);
        assert_eq!(a, c);
        assert!(!a.id.is_empty() && !a.mount.is_empty());
        assert_eq!(existing_ancestor(Path::new("")), None);
    }

    #[test]
    fn mounted_volumes_are_distinct() {
        // 容器与沙箱里可能一个都没有，所以只检查列出来的能对上
        for v in mounted() {
            assert_eq!(volume_of(Path::new(&v.mount)), Some(v));
        }
        assert!(!is_fixed_disk(Path::new("")));
    }
}
