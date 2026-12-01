//! 收紧数据文件的权限（ledger 第 17 行后半；P4 清单 Q8，P4-03）。
//!
//! 非 Windows 平台上，配置、数据库、状态文件、日志与崩溃报告设为 0600，所在目录设为 0700，避免同机的其他用户读取。
//! Windows 上不做处理：这些文件都在用户目录下，默认 ACL 已经只允许本用户（与管理员）访问。
//! 失败只忽略（例如文件系统不支持权限位），不影响正常使用。

use std::path::Path;

/// 把文件权限收紧为 0600（Windows 上什么也不做）。文件不存在时忽略。
pub fn harden_file(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
    }
    #[cfg(not(unix))]
    let _ = path;
}

/// 把目录权限收紧为 0700（Windows 上什么也不做）。目录不存在时忽略。
pub fn harden_dir(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700));
    }
    #[cfg(not(unix))]
    let _ = path;
}

/// 收紧 SQLite 数据库及其 `-wal`、`-shm` 文件。
pub fn harden_db(path: &Path) {
    harden_file(path);
    for suffix in ["-wal", "-shm"] {
        let mut p = path.as_os_str().to_owned();
        p.push(suffix);
        harden_file(Path::new(&p));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_files_are_ignored() {
        let dir = tempfile::tempdir().unwrap();
        harden_file(&dir.path().join("none"));
        harden_db(&dir.path().join("none.db"));
        harden_dir(&dir.path().join("none"));
    }

    #[cfg(unix)]
    #[test]
    fn unix_modes() {
        use std::os::unix::fs::PermissionsExt;
        let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("config.toml");
        std::fs::write(&f, "x").unwrap();
        harden_file(&f);
        assert_eq!(mode(&f), 0o600);
        let db = dir.path().join("tasks.db");
        std::fs::write(&db, "x").unwrap();
        std::fs::write(dir.path().join("tasks.db-wal"), "x").unwrap();
        harden_db(&db);
        assert_eq!(mode(&dir.path().join("tasks.db-wal")), 0o600);
        harden_dir(dir.path());
        assert_eq!(mode(dir.path()), 0o700);
    }
}
