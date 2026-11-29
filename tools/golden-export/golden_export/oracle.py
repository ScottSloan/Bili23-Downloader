"""
取得 2.22 代码的只读副本，并建立独立的 Python 环境。

用 `git archive` 而不是 worktree：worktree 会在 2.x 的 .git 中写入元数据，
archive 只读取对象库，更严格地满足"2.x 仓库只读"（相对 ADR-001 的有意偏离，见 P0 报告）。
"""

from __future__ import annotations

from pathlib import Path
import hashlib
import io
import json
import shutil
import subprocess
import sys
import tarfile

from . import paths


def _git(*args: str) -> str:
    return subprocess.run(
        ["git", "-C", str(paths.V2_REPO), *args],
        check=True, capture_output=True, text=True, encoding="utf-8",
    ).stdout


def repo_state() -> dict:
    """2.x 仓库的状态快照，用于证明执行前后没有被改动。"""
    return {
        "head": _git("rev-parse", "HEAD").strip(),
        "branch": _git("rev-parse", "--abbrev-ref", "HEAD").strip(),
        "status_porcelain": _git("status", "--porcelain"),
        "worktrees": _git("worktree", "list", "--porcelain"),
        "stash": _git("stash", "list"),
    }


def resolve_ref(ref: str) -> str:
    return _git("rev-parse", "--verify", f"{ref}^{{commit}}").strip()


def prepare(ref: str = paths.ORACLE_REF, force: bool = False) -> Path:
    sha = resolve_ref(ref)
    dest = paths.oracle_dir(sha)
    marker = dest / ".oracle.json"
    if marker.exists() and not force:
        print(f"对照副本已存在：{dest}")
        return dest

    before = repo_state()
    if dest.exists():
        shutil.rmtree(dest)
    dest.mkdir(parents=True)

    data = subprocess.run(
        ["git", "-C", str(paths.V2_REPO), "archive", "--format=tar", sha],
        check=True, capture_output=True,
    ).stdout
    with tarfile.open(fileobj=io.BytesIO(data)) as tar:
        tar.extractall(dest, filter="data")

    after = repo_state()
    if before != after:
        raise SystemExit("2.x 仓库状态在导出前后不一致，停止。请人工检查。")

    marker.write_text(json.dumps({"ref": ref, "sha": sha, "repo_state": after},
                                 ensure_ascii=False, indent=2), encoding="utf-8", newline="\n")
    print(f"已解包 {sha} 到 {dest}")
    return dest


def venv_python() -> Path:
    return paths.VENV / ("Scripts/python.exe" if sys.platform == "win32" else "bin/python")


def ensure_venv(oracle: Path) -> Path:
    """在 .cache/oracle-venv 中按 2.x 的 requirements.txt 建立独立环境（不复用 2.x 的 .venv）。"""
    py = venv_python()
    stamp = paths.VENV / ".requirements.sha"
    req = oracle / "requirements.txt"
    want = hashlib.sha256(req.read_bytes()).hexdigest()
    if py.exists() and stamp.exists() and stamp.read_text().strip() == want:
        return py
    if not py.exists():
        subprocess.run([sys.executable, "-m", "venv", str(paths.VENV)], check=True)
    subprocess.run([str(py), "-m", "pip", "install", "--disable-pip-version-check", "-q",
                    "-r", str(req)], check=True)
    stamp.write_text(want)
    return py


def current() -> Path:
    sha = resolve_ref(paths.ORACLE_REF)
    dest = paths.oracle_dir(sha)
    if not (dest / ".oracle.json").exists():
        raise SystemExit("还没有对照副本，请先运行：python -m golden_export prepare-oracle")
    return dest
