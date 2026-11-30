//! `cargo xtask ffmpeg`：随包 FFmpeg 的获取与组件核对（ADR-005 §3，P3 清单第 2 项、Q8）。
//!
//! - `cargo xtask ffmpeg fetch [--target <triple>]`：按 `tools/ffmpeg.lock.toml` 下载 ffmpeg-build 的
//!   Release 归档，校验 SHA-256（不一致即失败），解压到 `.cache/ffmpeg/<tag>/<target>/`；
//!   已存在且两个可执行文件都在时直接复用。最后一行输出解压目录，供 CI 写入环境变量。
//! - `cargo xtask ffmpeg check [--dir <目录>]`：用该目录（默认同上）中的 ffmpeg 按
//!   `docs/ffmpeg-components.md` 中的组件需求清单核对（解析与核对复用 `bili23_media::components`）。
//!
//! 下载用 `curl`，解压用 `tar`（Windows 上用系统自带的 bsdtar，它能解 zip），三个平台的 runner 都自带。

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};
use bili23_media::components;
use serde::Deserialize;
use sha2::{Digest, Sha256};

const USAGE: &str = "用法：cargo xtask ffmpeg <fetch [--target <triple>] | check [--dir <目录>] | dir [--target <triple>]>";

/// 锁定文件（只读取用得到的字段）。
#[derive(Debug, Deserialize)]
pub struct Lock {
    /// Release 信息
    pub release: Release,
    /// 各 target 的归档
    pub artifacts: BTreeMap<String, Artifact>,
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
        _ => {
            eprintln!("{USAGE}");
            Ok(false)
        }
    }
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
    let dl_dir = root.join(".cache/ffmpeg/downloads").join(&lock.release.tag);
    std::fs::create_dir_all(&dl_dir)?;
    let archive = dl_dir.join(&art.file);
    let fresh = !archive.is_file() || sha256_file(&archive)? != art.sha256;
    if fresh {
        let url = format!(
            "https://github.com/{}/releases/download/{}/{}",
            lock.release.repo, lock.release.tag, art.file
        );
        eprintln!("下载 {url}");
        run_ok(
            Command::new("curl")
                .args(["-sSLf", "--retry", "3", "--retry-delay", "5", "-o"])
                .arg(&archive)
                .arg(&url),
            "curl",
        )?;
    }
    let actual = sha256_file(&archive)?;
    if actual != art.sha256 {
        let _ = std::fs::remove_file(&archive);
        bail!(
            "{} 的 SHA-256 与锁定文件不一致：期望 {}，实际 {actual}",
            art.file,
            art.sha256
        );
    }
    eprintln!("SHA-256 一致：{}", art.file);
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
    fn exe_names() {
        assert_eq!(exe("x86_64-pc-windows-msvc", "ffmpeg"), "ffmpeg.exe");
        assert_eq!(exe("aarch64-apple-darwin", "ffmpeg"), "ffmpeg");
    }
}
