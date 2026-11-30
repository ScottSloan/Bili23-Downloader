//! 卷识别（草案 03 §5.2；ADR-004：放在 platform 层）。
//!
//! 用来区分"未接入"和"已删除"：根目录不见了时，看它所在的卷还在不在、是不是登记时的那个卷。
//!
//! | 平台 | 标识 | 挂载位置 |
//! |---|---|---|
//! | Windows | 卷 GUID（`\\?\Volume{…}\`）；没有 GUID 时（`subst` 盘符等）用卷序列号；网络共享用 UNC | 盘符或挂载目录 |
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

#[cfg(windows)]
mod imp {
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;

    use windows_sys::Win32::Storage::FileSystem::{
        GetVolumeInformationW, GetVolumeNameForVolumeMountPointW, GetVolumePathNameW,
    };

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
            return None;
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
        // subst 盘符等没有卷 GUID：用卷序列号
        let mut serial = 0u32;
        // SAFETY: 不需要的输出都传空指针与 0 长度
        let ok = unsafe {
            GetVolumeInformationW(
                mount.as_ptr(),
                std::ptr::null_mut(),
                0,
                &raw mut serial,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                0,
            )
        };
        (ok != 0).then(|| VolumeInfo {
            id: format!("serial:{serial:08x}"),
            mount: mount_s,
        })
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

    #[cfg(test)]
    mod tests {
        use super::*;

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
}
