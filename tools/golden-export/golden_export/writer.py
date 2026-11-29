"""黄金样例的写出与清单。"""

from __future__ import annotations

from datetime import date, datetime
from pathlib import Path
import json
import os

from . import paths

# 输出根目录。真实冒烟用 --out（环境变量 BILI23_GOLDEN_OUT）写到 .cache/，不进仓库（P2 清单 Q9）
GOLDEN = Path(os.environ["BILI23_GOLDEN_OUT"]) if os.environ.get("BILI23_GOLDEN_OUT") else paths.FIXTURES / "golden"


def jsonable(obj):
    if isinstance(obj, dict):
        return {k: jsonable(v) for k, v in obj.items()}
    if isinstance(obj, (list, tuple)):
        return [jsonable(v) for v in obj]
    if isinstance(obj, (datetime, date)):
        return {"$datetime": obj.isoformat()}
    if isinstance(obj, bytes):
        return {"$bytes_len": len(obj)}
    return obj


def write(category: str, case: str, *, compare: str, input, output, notes: str = "") -> Path:
    path = GOLDEN / category / f"{case}.json"
    path.parent.mkdir(parents=True, exist_ok=True)
    doc = {"category": category, "case": case, "compare": compare,
           "input": jsonable(input), "output": jsonable(output), "notes": notes}
    path.write_text(json.dumps(doc, ensure_ascii=False, indent=1, sort_keys=True) + "\n", encoding="utf-8", newline="\n")
    return path
