"""
命令行入口：python -m golden_export <命令>

  prepare-oracle          以 git archive 只读解包 2.22 代码到 .cache/，并建立 oracle-venv
  cred set <账号>         录入测试账号 Cookie（test-normal / test-vip），只存系统凭据库
  cred show               查看是否已录入（不回显内容）
  cred delete <账号>      删除
  record [--identity I] [--only ID]   按 samples.toml 联网录制（I = anon / normal / vip）
  export [--only C1,C2]   回放录制 + 纯函数，导出全部黄金样例到 fixtures/golden/；
                          --only 只导出指定的纯函数类别（如 url,naming），不回放录制
  fetch <清单> [--identity I]  按请求清单（JSON Lines，`bili23 dev parse --record-missing` 生成）补录
  verify                  脱敏与体积复查

公共选项（P2 清单 Q9，真实冒烟用；会传给子进程）：
  --samples <文件>        用别的样例清单代替 samples.toml（例如 smoke.toml）
  --store <目录>          录制读写的根目录（代替 fixtures/api，例如 .cache/smoke-<日期>/api）
  --out <目录>            导出的根目录（代替 fixtures/golden；指定时只回放录制，不导出纯函数类别）
  coverage                覆盖率报告（ADR-001 必须等价的类别）

需要 2.x 代码的命令会自动切换到 .cache/oracle-venv 的解释器执行。
"""

from __future__ import annotations

from pathlib import Path
import os
import subprocess
import sys

HERE = Path(__file__).resolve().parent.parent
NEEDS_ORACLE = {"record", "export", "fetch", "_inner"}

# 公共选项 → 环境变量（子进程继承）
OPTION_ENV = {"--samples": "BILI23_SAMPLES", "--store": "BILI23_API_STORE", "--out": "BILI23_GOLDEN_OUT"}


def _in_oracle_venv() -> bool:
    from . import paths
    return Path(sys.prefix).resolve() == paths.VENV.resolve()


def _reexec(args: list[str]) -> int:
    from . import oracle
    oracle.current()
    py = oracle.venv_python()
    if not py.exists():
        raise SystemExit("还没有 oracle-venv，请先运行 prepare-oracle")
    env = dict(os.environ, PYTHONDONTWRITEBYTECODE="1", PYTHONPATH=str(HERE))
    return subprocess.call([str(py), "-B", "-m", "golden_export", *args], env=env)


def main(argv: list[str]) -> int:
    if not argv:
        print(__doc__)
        return 2
    cmd, rest = argv[0], argv[1:]
    for opt, env in OPTION_ENV.items():
        if opt in rest:
            i = rest.index(opt)
            os.environ[env] = str(Path(rest[i + 1]).resolve())
            rest = rest[:i] + rest[i + 2:]
    argv = [cmd, *rest]

    if cmd in NEEDS_ORACLE and not _in_oracle_venv():
        return _reexec(argv)

    if cmd == "prepare-oracle":
        from . import oracle
        d = oracle.prepare(force="--force" in rest)
        print(oracle.ensure_venv(d))
        return 0

    if cmd == "cred":
        from . import cred
        sub = rest[0] if rest else "show"
        if sub == "set":
            cred.set_interactive(rest[1])
        elif sub == "delete":
            cred.delete(rest[1])
        else:
            cred.show()
        return 0

    if cmd == "record":
        from . import record
        identity = rest[rest.index("--identity") + 1] if "--identity" in rest else "anon"
        only = rest[rest.index("--only") + 1] if "--only" in rest else None
        return record.run(identity, only)

    if cmd == "fetch":
        from . import fetch
        identity = rest[rest.index("--identity") + 1] if "--identity" in rest else "anon"
        return fetch.run(identity, Path(rest[0]))

    if cmd == "export":
        from . import export
        return export.run(rest[rest.index("--only") + 1] if "--only" in rest else None)

    if cmd == "verify":
        from . import redact, cred, paths
        mids = []
        for account in cred.ACCOUNTS:
            cookie = cred.get_cookie(account)
            if cookie and "DedeUserID=" in cookie:
                mids.append(cookie.split("DedeUserID=", 1)[1].split(";", 1)[0].strip())
        problems = redact.verify(paths.FIXTURES, mids)
        for p in problems:
            print("问题：", p)
        print(f"verify：{len(problems)} 个问题（已对 {len(mids)} 个测试账号 mid 做残留检查）")
        return 1 if problems else 0

    if cmd == "_inner":
        from . import export
        return export.inner(rest)

    if cmd == "coverage":
        from . import coverage
        return coverage.run()

    print(__doc__)
    return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
