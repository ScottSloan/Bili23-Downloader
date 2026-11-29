"""路径约定。所有可写位置都在 next 检出目录的 .cache/ 与 fixtures/ 下。"""

from pathlib import Path
import os

# tools/golden-export/golden_export/paths.py → 仓库根目录
REPO_ROOT = Path(__file__).resolve().parents[3]

CACHE = REPO_ROOT / ".cache"
FIXTURES = REPO_ROOT / "fixtures"

# 2.x 仓库（只读）。可用环境变量覆盖
V2_REPO = Path(os.environ.get("BILI23_V2_REPO", r"D:\Projects\Python\Bili23_Downloader_V2.2"))

# 对照基准：v2.22.0 tag 打出之前用开发分支的冻结点（ADR-001、STATUS E1）
ORACLE_REF = os.environ.get("BILI23_ORACLE_REF", "492b87eb")

VENV = CACHE / "oracle-venv"


def oracle_dir(sha: str) -> Path:
    return CACHE / f"oracle-{sha[:8]}"
