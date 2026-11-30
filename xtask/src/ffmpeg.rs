//! `cargo xtask ffmpeg`：随包 FFmpeg 的获取与组件核对（ADR-005 §3，P3 清单第 2 项、Q8）。
//!
//! - `cargo xtask ffmpeg fetch [--target <triple>]`：按 `tools/ffmpeg.lock.toml` 下载 ffmpeg-build 的
//!   Release 归档，校验 SHA-256（不一致即失败），解压到 `.cache/ffmpeg/<tag>/<target>/`；
//!   已存在且两个可执行文件都在时直接复用。最后一行输出解压目录，供 CI 写入环境变量。
//! - `cargo xtask ffmpeg check [--dir <目录>]`：用该目录（默认同上）中的 ffmpeg 按
//!   `docs/ffmpeg-components.md` 中的组件需求清单核对（解析与核对复用 `bili23_media::components`）。
//!
//! - `cargo xtask ffmpeg stage --target <triple> --out <目录> [--sidecar]`：取得后把 `ffmpeg`、`ffprobe`
//!   复制到目录；`--sidecar` 时按 Tauri sidecar 的规则命名为 `ffmpeg-<triple>[.exe]`（发布流程，P3 第 3 项）。
//! - `cargo xtask ffmpeg notices --out <目录>`：下载并校验 `COPYING.GPLv2`，生成 `THIRD-PARTY-NOTICES.txt`（R4 §3.3）。
//! - `cargo xtask ffmpeg verify --target <triple> <目录> [--signed]`：在目录（递归）中找到 `ffmpeg`、`ffprobe`，
//!   核对与锁定归档解压出的文件逐字节一致；`--signed` 时（签名会改写文件）改为核对存在、大小与版本号。
//!   输出一行结果，供发布流程写入 `verification.tsv`。
//!
//! 下载用 `curl`，解压用 `tar`（Windows 上用系统自带的 bsdtar，它能解 zip），三个平台的 runner 都自带。

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};
use bili23_media::components;
use serde::Deserialize;
use sha2::{Digest, Sha256};

const USAGE: &str = "用法：cargo xtask ffmpeg <fetch [--target <triple>] | check [--dir <目录>] \
                     | dir [--target <triple>] | stage --target <triple> --out <目录> [--sidecar] \
                     | notices --out <目录> | verify --target <triple> <目录> [--signed]>";

/// 锁定文件（只读取用得到的字段）。
#[derive(Debug, Deserialize)]
pub struct Lock {
    /// Release 信息
    pub release: Release,
    /// 各 target 的归档
    pub artifacts: BTreeMap<String, Artifact>,
    /// 对应源码
    #[serde(default)]
    pub sources: BTreeMap<String, Artifact>,
    /// 许可文本等随包文件
    #[serde(default)]
    pub extras: BTreeMap<String, Artifact>,
}

/// `[release]`
#[derive(Debug, Deserialize)]
pub struct Release {
    /// 仓库
    pub repo: String,
    /// tag
    pub tag: String,
    /// FFmpeg 版本
    pub ffmpeg_version: String,
    /// 产物的许可证
    #[serde(default)]
    pub license: String,
}

/// `[artifacts.<triple>]`
#[derive(Debug, Deserialize)]
pub struct Artifact {
    /// 文件名
    pub file: String,
    /// SHA-256
    pub sha256: String,
}

/// 读取锁定文件。
pub fn load_lock(root: &Path) -> Result<Lock> {
    let path = root.join("tools/ffmpeg.lock.toml");
    let text =
        std::fs::read_to_string(&path).with_context(|| format!("读取 {} 失败", path.display()))?;
    toml::from_str(&text).with_context(|| format!("解析 {} 失败", path.display()))
}

/// 当前主机对应的锁定键。Linux 的 GUI（gnu）与 CLI（musl）共用静态 musl 构建。
pub fn host_target() -> Result<&'static str> {
    Ok(match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "x86_64") => "x86_64-pc-windows-msvc",
        ("macos", "aarch64") => "aarch64-apple-darwin",
        ("macos", "x86_64") => "x86_64-apple-darwin",
        ("linux", "x86_64") => "x86_64-unknown-linux-musl",
        ("linux", "aarch64") => "aarch64-unknown-linux-musl",
        (os, arch) => bail!("没有 {os}/{arch} 的随包 FFmpeg（ADR-005 §1）"),
    })
}

/// 把 Rust target triple（含 gnu）映射到锁定键。
pub fn lock_key(triple: &str) -> String {
    triple.replace("-unknown-linux-gnu", "-unknown-linux-musl")
}

/// 解压目录。
pub fn cache_dir(root: &Path, lock: &Lock, key: &str) -> PathBuf {
    root.join(".cache/ffmpeg").join(&lock.release.tag).join(key)
}

fn exe(key: &str, name: &str) -> String {
    if key.contains("windows") {
        format!("{name}.exe")
    } else {
        name.to_owned()
    }
}

fn arg_value<'a>(args: &'a [String], flag: &str) -> Result<Option<&'a str>> {
    match args.iter().position(|a| a == flag) {
        Some(i) => Ok(Some(
            args.get(i + 1)
                .with_context(|| format!("{flag} 后缺少值"))?
                .as_str(),
        )),
        None => Ok(None),
    }
}

/// 命令入口。
pub fn run(root: &Path, args: &[String]) -> Result<bool> {
    match args.first().map(String::as_str) {
        Some("fetch") => {
            let lock = load_lock(root)?;
            let key = match arg_value(args, "--target")? {
                Some(t) => lock_key(t),
                None => host_target()?.to_owned(),
            };
            let dir = fetch(root, &lock, &key)?;
            println!("{}", dir.display());
            Ok(true)
        }
        Some("dir") => {
            let lock = load_lock(root)?;
            let key = match arg_value(args, "--target")? {
                Some(t) => lock_key(t),
                None => host_target()?.to_owned(),
            };
            println!("{}", cache_dir(root, &lock, &key).display());
            Ok(true)
        }
        Some("check") => {
            let lock = load_lock(root)?;
            let dir = match arg_value(args, "--dir")? {
                Some(d) => PathBuf::from(d),
                None => cache_dir(root, &lock, host_target()?),
            };
            check(root, &lock, &dir)
        }
        Some("stage") => {
            let lock = load_lock(root)?;
            let triple = arg_value(args, "--target")?.context("stage 需要 --target")?;
            let out = PathBuf::from(arg_value(args, "--out")?.context("stage 需要 --out")?);
            let sidecar = args.iter().any(|a| a == "--sidecar");
            for f in stage(root, &lock, triple, &out, sidecar)? {
                println!("{}", f.display());
            }
            Ok(true)
        }
        Some("notices") => {
            let lock = load_lock(root)?;
            let out = PathBuf::from(arg_value(args, "--out")?.context("notices 需要 --out")?);
            notices(root, &lock, &out)?;
            Ok(true)
        }
        Some("verify") => {
            let lock = load_lock(root)?;
            let triple = arg_value(args, "--target")?.context("verify 需要 --target")?;
            let dir = positional(&args[1..], &["--target"]).context("verify 需要目录参数")?;
            let signed = args.iter().any(|a| a == "--signed");
            let (ok, line) = verify(root, &lock, triple, Path::new(dir), signed)?;
            println!("{line}");
            Ok(ok)
        }
        _ => {
            eprintln!("{USAGE}");
            Ok(false)
        }
    }
}

/// 第一个不是选项、也不是选项值的参数。
fn positional<'a>(args: &'a [String], with_value: &[&str]) -> Option<&'a str> {
    let mut skip = false;
    for a in args {
        if skip {
            skip = false;
            continue;
        }
        if with_value.contains(&a.as_str()) {
            skip = true;
            continue;
        }
        if !a.starts_with("--") {
            return Some(a);
        }
    }
    None
}

fn sha256_file(path: &Path) -> Result<String> {
    use std::fmt::Write as _;
    let bytes = std::fs::read(path).with_context(|| format!("读取 {} 失败", path.display()))?;
    Ok(Sha256::digest(&bytes)
        .iter()
        .fold(String::with_capacity(64), |mut s, b| {
            let _ = write!(s, "{b:02x}");
            s
        }))
}

/// tar：Windows 上优先用系统目录中的 bsdtar（Git Bash 的 GNU tar 解不了 zip）。
fn tar_program() -> PathBuf {
    if let Some(sys) = std::env::var_os("SystemRoot") {
        let p = Path::new(&sys).join("System32").join("tar.exe");
        if p.is_file() {
            return p;
        }
    }
    PathBuf::from("tar")
}

fn run_ok(cmd: &mut Command, what: &str) -> Result<()> {
    let status = cmd.status().with_context(|| format!("无法运行 {what}"))?;
    if !status.success() {
        bail!("{what} 失败：{status}");
    }
    Ok(())
}

/// 下载 Release 中的一个文件到 `.cache/ffmpeg/downloads/<tag>/` 并校验 SHA-256（已下载且一致时复用）。
///
/// # Errors
///
/// 下载失败，或 SHA-256 与锁定文件不一致（不一致的文件会被删除）。
pub fn download_verified(root: &Path, lock: &Lock, art: &Artifact) -> Result<PathBuf> {
    let dl_dir = root.join(".cache/ffmpeg/downloads").join(&lock.release.tag);
    std::fs::create_dir_all(&dl_dir)?;
    let path = dl_dir.join(&art.file);
    let fresh = !path.is_file() || sha256_file(&path)? != art.sha256;
    if fresh {
        let url = format!(
            "https://github.com/{}/releases/download/{}/{}",
            lock.release.repo, lock.release.tag, art.file
        );
        eprintln!("下载 {url}");
        run_ok(
            Command::new("curl")
                .args(["-sSLf", "--retry", "3", "--retry-delay", "5", "-o"])
                .arg(&path)
                .arg(&url),
            "curl",
        )?;
    }
    let actual = sha256_file(&path)?;
    if actual != art.sha256 {
        let _ = std::fs::remove_file(&path);
        bail!(
            "{} 的 SHA-256 与锁定文件不一致：期望 {}，实际 {actual}",
            art.file,
            art.sha256
        );
    }
    eprintln!("SHA-256 一致：{}", art.file);
    Ok(path)
}

/// 下载、校验、解压。已经解压过时直接返回目录。
pub fn fetch(root: &Path, lock: &Lock, key: &str) -> Result<PathBuf> {
    let art = lock
        .artifacts
        .get(key)
        .with_context(|| format!("锁定文件中没有 {key}"))?;
    let dir = cache_dir(root, lock, key);
    let ffmpeg = dir.join(exe(key, "ffmpeg"));
    let ffprobe = dir.join(exe(key, "ffprobe"));
    if ffmpeg.is_file() && ffprobe.is_file() {
        eprintln!("已存在：{}", dir.display());
        return Ok(dir);
    }
    let archive = download_verified(root, lock, art)?;
    let staging = dir.with_extension("partial");
    let _ = std::fs::remove_dir_all(&staging);
    std::fs::create_dir_all(&staging)?;
    run_ok(
        Command::new(tar_program())
            .arg("-xf")
            .arg(&archive)
            .arg("-C")
            .arg(&staging)
            .args(["--strip-components", "1"]),
        "tar",
    )?;
    for f in [exe(key, "ffmpeg"), exe(key, "ffprobe")] {
        if !staging.join(&f).is_file() {
            bail!("归档中没有 {f}");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::rename(&staging, &dir).with_context(|| format!("无法移动到 {}", dir.display()))?;
    Ok(dir)
}

/// 取得 `triple` 对应的 FFmpeg，把 `ffmpeg`、`ffprobe` 复制到 `out`。`sidecar` 时按 Tauri sidecar 命名
/// （`ffmpeg-<triple>[.exe]`，triple 用 GUI 实际的 Rust target）。返回复制出的文件。
///
/// # Errors
///
/// 下载、校验或复制失败。
pub fn stage(
    root: &Path,
    lock: &Lock,
    triple: &str,
    out: &Path,
    sidecar: bool,
) -> Result<Vec<PathBuf>> {
    let key = lock_key(triple);
    let dir = fetch(root, lock, &key)?;
    std::fs::create_dir_all(out).with_context(|| format!("无法创建 {}", out.display()))?;
    let mut copied = Vec::new();
    for stem in ["ffmpeg", "ffprobe"] {
        let src = dir.join(exe(&key, stem));
        let name = if sidecar {
            exe(&key, &format!("{stem}-{triple}"))
        } else {
            exe(&key, stem)
        };
        let dst = out.join(name);
        std::fs::copy(&src, &dst)
            .with_context(|| format!("复制 {} → {} 失败", src.display(), dst.display()))?;
        copied.push(dst);
    }
    Ok(copied)
}

/// `THIRD-PARTY-NOTICES.txt` 的内容（R4 §3.3：许可证、构建来源、对应源码的获取方式）。
pub fn notices_text(lock: &Lock) -> String {
    use std::fmt::Write as _;
    let r = &lock.release;
    let mut t = String::new();
    let _ = writeln!(
        t,
        "Bili23 Downloader Next - 第三方组件说明 / Third-party notices"
    );
    let _ = writeln!(
        t,
        "================================================================"
    );
    let _ = writeln!(t);
    let _ = writeln!(
        t,
        "Bili23 Downloader Next 本身以 GPL-3.0-only 发布，见 LICENSE。"
    );
    let _ = writeln!(
        t,
        "Bili23 Downloader Next itself is licensed under GPL-3.0-only (see LICENSE)."
    );
    let _ = writeln!(t);
    let _ = writeln!(t, "FFmpeg {}（ffmpeg、ffprobe）", r.ffmpeg_version);
    let _ = writeln!(
        t,
        "----------------------------------------------------------------"
    );
    let _ = writeln!(
        t,
        "许可证 / License: {}（全文见 COPYING.GPLv2 / full text in COPYING.GPLv2）",
        r.license
    );
    let _ = writeln!(
        t,
        "构建来源 / Built by: https://github.com/{}/releases/tag/{}",
        r.repo, r.tag
    );
    let _ = writeln!(
        t,
        "  构建过程全部在公开的 GitHub Actions 中完成；构建参数与环境见该 Release 中的 buildinfo.json。"
    );
    let _ = writeln!(
        t,
        "  Built entirely by public GitHub Actions; see buildinfo.json in that release for the configuration."
    );
    let _ = writeln!(t);
    let _ = writeln!(
        t,
        "对应的完整源码随同一个 Release 提供 / Corresponding source code, published in the same release:"
    );
    for a in lock.sources.values() {
        let _ = writeln!(t, "  {}  sha256:{}", a.file, a.sha256);
        let _ = writeln!(
            t,
            "    https://github.com/{}/releases/download/{}/{}",
            r.repo, r.tag, a.file
        );
    }
    let _ = writeln!(t);
    let _ = writeln!(
        t,
        "本程序以独立进程调用 ffmpeg / ffprobe，没有修改它们的源码。"
    );
    let _ = writeln!(
        t,
        "This program runs ffmpeg / ffprobe as separate processes; their source code is unmodified."
    );
    t
}

/// 下载并校验 GPL 许可文本，写出 `COPYING.GPLv2` 与 `THIRD-PARTY-NOTICES.txt`。
///
/// # Errors
///
/// 锁定文件缺少 `extras.license_text`、下载或校验失败、写文件失败。
pub fn notices(root: &Path, lock: &Lock, out: &Path) -> Result<()> {
    let lic = lock
        .extras
        .get("license_text")
        .context("锁定文件中没有 extras.license_text")?;
    let src = download_verified(root, lock, lic)?;
    std::fs::create_dir_all(out)?;
    std::fs::copy(&src, out.join("COPYING.GPLv2"))?;
    std::fs::write(out.join("THIRD-PARTY-NOTICES.txt"), notices_text(lock))?;
    println!("{}", out.join("COPYING.GPLv2").display());
    println!("{}", out.join("THIRD-PARTY-NOTICES.txt").display());
    Ok(())
}

fn find_named(dir: &Path, name: &str) -> Option<PathBuf> {
    walkdir::WalkDir::new(dir)
        .into_iter()
        .filter_map(Result::ok)
        .find(|e| e.file_type().is_file() && e.file_name() == name)
        .map(walkdir::DirEntry::into_path)
}

/// 核对目录（递归）中的随包 FFmpeg。返回是否通过与一行结果（`verification.tsv` 的第 3 列）。
///
/// 不带 `signed`：与锁定归档解压出的文件逐字节一致（Linux 的产物，以及签名前的暂存目录）。
/// 带 `signed`：签名会改写文件。macOS 上去掉两边的签名后比较内容；没有 `codesign` 的主机（Windows）改为核对存在、
/// 大小不小于原件。当前主机能运行该 target 时再核对版本号。
///
/// # Errors
///
/// 取得参照文件失败或读文件失败。
pub fn verify(
    root: &Path,
    lock: &Lock,
    triple: &str,
    dir: &Path,
    signed: bool,
) -> Result<(bool, String)> {
    let key = lock_key(triple);
    let reference = fetch(root, lock, &key)?;
    let runnable = host_target().is_ok_and(|h| h == key);
    let mut notes = Vec::new();
    let mut ok = true;
    let mut total: u64 = 0;
    for stem in ["ffmpeg", "ffprobe"] {
        let name = exe(&key, stem);
        let Some(found) = find_named(dir, &name) else {
            ok = false;
            notes.push(format!("{name} missing"));
            continue;
        };
        let expected = reference.join(&name);
        let len = std::fs::metadata(&found)?.len();
        total += len;
        if signed {
            let same = unsigned_equal(&found, &expected)?;
            let size_ok = len >= std::fs::metadata(&expected)?.len();
            let version_ok = !runnable
                || ffmpeg_output(&found, &["-version"]).is_ok_and(|v| {
                    v.starts_with(&format!("{stem} version {} ", lock.release.ffmpeg_version))
                });
            // 能去掉签名比较时（macOS 的 codesign）以内容为准；否则（Windows 的 Authenticode）退回到大小与版本号
            let content_ok = same.unwrap_or(size_ok);
            if content_ok && version_ok {
                let how = if same.is_some() {
                    "unsigned sha256 ok"
                } else {
                    "present"
                };
                let v = if runnable { ", version ok" } else { "" };
                notes.push(format!("{name} {how}{v}"));
            } else {
                ok = false;
                let what = match same {
                    Some(false) => "unsigned sha256 MISMATCH",
                    _ if !version_ok => "version mismatch",
                    _ => "size mismatch",
                };
                notes.push(format!("{name} {what}"));
            }
        } else if sha256_file(&found)? == sha256_file(&expected)? {
            notes.push(format!("{name} sha256 ok"));
        } else {
            ok = false;
            notes.push(format!("{name} sha256 MISMATCH"));
        }
    }
    #[allow(clippy::cast_precision_loss)] // 体积远小于 2^52
    let mib = total as f64 / 1024.0 / 1024.0;
    let line = format!(
        "{} FFmpeg {} ({}; +{mib:.1} MiB)",
        if ok { "ok" } else { "FAILED" },
        lock.release.ffmpeg_version,
        notes.join(", ")
    );
    Ok((ok, line))
}

/// 去掉签名后比较两个 Mach-O 文件的内容（macOS）。在副本上执行 `codesign --remove-signature`：
/// 锁定归档中的 arm64 产物本身带有链接器生成的临时签名，重新签名后体积可能变小，所以不能按大小判断（P3 测试 tag 实测）。
/// 主机上没有 `codesign` 时返回 `Ok(None)`。
fn unsigned_equal(found: &Path, expected: &Path) -> Result<Option<bool>> {
    if Command::new("codesign").arg("-h").output().is_err() {
        return Ok(None);
    }
    let tmp = std::env::temp_dir().join(format!("bili23-ffmpeg-verify-{}", std::process::id()));
    std::fs::create_dir_all(&tmp)?;
    let strip = |src: &Path, name: &str| -> Result<String> {
        let copy = tmp.join(name);
        std::fs::copy(src, &copy)?;
        // 没有签名的文件会报错，这时文件本身就是"去掉签名后"的样子
        let _ = Command::new("codesign")
            .arg("--remove-signature")
            .arg(&copy)
            .output();
        sha256_file(&copy)
    };
    let a = strip(found, "found");
    let b = strip(expected, "expected");
    let _ = std::fs::remove_dir_all(&tmp);
    Ok(Some(a? == b?))
}

fn ffmpeg_output(ffmpeg: &Path, args: &[&str]) -> Result<String> {
    let out = Command::new(ffmpeg)
        .arg("-hide_banner")
        .args(args)
        .output()
        .with_context(|| format!("无法运行 {}", ffmpeg.display()))?;
    Ok(String::from_utf8_lossy(&out.stdout).replace('\r', ""))
}

/// 按清单核对。
pub fn check(root: &Path, lock: &Lock, dir: &Path) -> Result<bool> {
    let md = std::fs::read_to_string(root.join("docs/ffmpeg-components.md"))
        .context("读取 docs/ffmpeg-components.md 失败")?;
    let reqs = components::parse(&md).map_err(anyhow::Error::msg)?;
    let ffmpeg = dir.join(format!("ffmpeg{}", std::env::consts::EXE_SUFFIX));
    let ffprobe = dir.join(format!("ffprobe{}", std::env::consts::EXE_SUFFIX));
    let version = ffmpeg_output(&ffmpeg, &["-version"])?;
    let mut ok = true;
    let want = format!("ffmpeg version {} ", lock.release.ffmpeg_version);
    if version.starts_with(&want) {
        println!("✓ ffmpeg {}", lock.release.ffmpeg_version);
    } else {
        println!(
            "✗ 版本不是 {}：{}",
            lock.release.ffmpeg_version,
            version.lines().next().unwrap_or_default()
        );
        ok = false;
    }
    let probe_version = ffmpeg_output(&ffprobe, &["-version"])?;
    if probe_version.starts_with(&format!("ffprobe version {} ", lock.release.ffmpeg_version)) {
        println!("✓ ffprobe {}", lock.release.ffmpeg_version);
    } else {
        println!("✗ ffprobe 不可用或版本不符");
        ok = false;
    }
    let missing = components::find_missing(&reqs, |arg| {
        ffmpeg_output(&ffmpeg, &[arg]).unwrap_or_default()
    });
    for req in &reqs {
        match missing.iter().find(|m| m.kind == req.kind) {
            None => println!("✓ {}：{}", req.kind, req.names.join(" ")),
            Some(m) => {
                println!("✗ {} 缺少：{}", m.kind, m.names.join(" "));
                ok = false;
            }
        }
    }
    Ok(ok)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lock_parses_and_has_all_targets() {
        let root = crate::workspace_root();
        let lock = load_lock(&root).unwrap();
        for k in [
            "x86_64-pc-windows-msvc",
            "aarch64-apple-darwin",
            "x86_64-apple-darwin",
            "x86_64-unknown-linux-musl",
            "aarch64-unknown-linux-musl",
        ] {
            let a = &lock.artifacts[k];
            assert_eq!(a.sha256.len(), 64, "{k}");
        }
        assert!(host_target().is_ok());
        assert_eq!(
            lock_key("x86_64-unknown-linux-gnu"),
            "x86_64-unknown-linux-musl"
        );
        assert!(cache_dir(&root, &lock, "k").ends_with("k"));
    }

    #[test]
    fn notices_and_positional() {
        let root = crate::workspace_root();
        let lock = load_lock(&root).unwrap();
        let t = notices_text(&lock);
        assert!(t.contains("FFmpeg 9.0.1"));
        assert!(t.contains("GPL-2.0-or-later"));
        assert!(t.contains("https://github.com/ScottSloan/ffmpeg-build/releases/tag/v9.0.1-1"));
        assert_eq!(lock.sources.len(), 3);
        for a in lock.sources.values() {
            assert!(t.contains(&a.sha256), "{}", a.file);
        }
        assert!(lock.extras.contains_key("license_text"));
        let args: Vec<String> = ["--target", "t", "--signed", "dir"]
            .iter()
            .map(|s| (*s).to_owned())
            .collect();
        assert_eq!(positional(&args, &["--target"]), Some("dir"));
        assert_eq!(positional(&args[..2], &["--target"]), None);
    }

    /// 需要本机已有随包 FFmpeg 的缓存（`cargo xtask ffmpeg fetch`；CI 的 ffmpeg-products job 会缓存），没有时跳过。
    #[test]
    fn stage_and_verify() {
        let root = crate::workspace_root();
        let lock = load_lock(&root).unwrap();
        let host = host_target().unwrap();
        if !cache_dir(&root, &lock, host)
            .join(exe(host, "ffmpeg"))
            .is_file()
        {
            eprintln!("跳过：没有缓存的随包 FFmpeg");
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let triple = host.replace("-unknown-linux-musl", "-unknown-linux-gnu");
        let files = stage(&root, &lock, &triple, &dir.path().join("sidecar"), true).unwrap();
        assert!(
            files[0]
                .file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with(&format!("ffmpeg-{triple}"))
        );
        stage(&root, &lock, &triple, &dir.path().join("plain/sub"), false).unwrap();
        let (ok, line) = verify(&root, &lock, &triple, &dir.path().join("plain"), false).unwrap();
        assert!(ok, "{line}");
        let (ok, line) = verify(&root, &lock, &triple, &dir.path().join("plain"), true).unwrap();
        assert!(ok && line.contains("version ok"), "{line}");
        // sidecar 命名的文件不算（安装后会去掉 triple）
        let (ok, line) = verify(&root, &lock, &triple, &dir.path().join("sidecar"), false).unwrap();
        assert!(!ok && line.contains("missing"), "{line}");
        std::fs::write(
            dir.path().join("plain/sub").join(exe(host, "ffprobe")),
            b"x",
        )
        .unwrap();
        let (ok, line) = verify(&root, &lock, &triple, &dir.path().join("plain"), false).unwrap();
        assert!(!ok && line.contains("MISMATCH"), "{line}");
    }

    #[test]
    fn exe_names() {
        assert_eq!(exe("x86_64-pc-windows-msvc", "ffmpeg"), "ffmpeg.exe");
        assert_eq!(exe("aarch64-apple-darwin", "ffmpeg"), "ffmpeg");
    }
}
