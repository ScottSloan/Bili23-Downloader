"""
用打包产物里的启动器跑一遍自检（--self-check），供发布流水线在打包之后调用。

    python scripts/verify_package.py <启动器路径> [--timeout 秒]

自检的内容见 src/util/misc/self_check.py。这里只负责：在启动器所在目录拉起它、
把输出原样打出来、超时则结束进程，并以自检的退出码退出 —— 非零即让这一步失败。
在 GitHub Actions 里还会把 [FAIL] / [WARN] 行转成注释，失败原因直接显示在运行摘要上，
不必翻完整日志。

调用方应当在产物的副本上跑（解压出来的便携包、拷出来的 .app）：自检会正常启动程序，
在构建目录里跑可能留下运行期文件，进而混进安装包，或破坏 macOS 的签名封印。
"""

from pathlib import Path
import argparse
import os
import subprocess
import sys

def annotate(line: str):
    if not os.environ.get("GITHUB_ACTIONS"):
        return

    # 注释的内容里换行要转义，否则只显示第一行
    text = line.replace("%", "%25").replace("\r", "%0D").replace("\n", "%0A")

    if line.startswith("[FAIL]"):
        print(f"::error title=打包产物自检::{text}")

    elif line.startswith("[WARN]"):
        print(f"::warning title=打包产物自检::{text}")

def main() -> int:
    # Windows runner 的控制台编码是 cp1252，打印中文直接 UnicodeEncodeError。
    # Actions 的日志按 UTF-8 解读，这里统一按 UTF-8 输出
    for stream in (sys.stdout, sys.stderr):
        stream.reconfigure(encoding = "utf-8", errors = "replace")

    parser = argparse.ArgumentParser(description = "用打包产物里的启动器跑自检")
    parser.add_argument("launcher", type = Path, help = "启动器路径（Bili23.exe 或 bili23-downloader）")
    parser.add_argument("--timeout", type = int, default = 300, help = "超时秒数（默认 300）")
    args = parser.parse_args()

    launcher: Path = args.launcher.resolve()

    if not launcher.is_file():
        print(f"::error::找不到启动器：{launcher}")
        return 1

    print(f"运行：{launcher} --self-check", flush = True)

    try:
        # 合并 stdout 与 stderr：Qt 与 faulthandler 写 stderr，分开收会打乱先后顺序
        result = subprocess.run(
            [str(launcher), "--self-check"],
            cwd = launcher.parent,
            stdout = subprocess.PIPE,
            stderr = subprocess.STDOUT,
            timeout = args.timeout,
        )

    except subprocess.TimeoutExpired as e:
        # 自检自带看门狗（180 秒），走到这里说明连看门狗都没能结束进程，
        # 多半是卡在了 Python 起来之前（启动器、动态库加载）
        print((e.output or b"").decode("utf-8", errors = "replace"))
        print(f"::error title=打包产物自检::{args.timeout} 秒内没有结束（自检的看门狗也没能生效）")
        return 1

    output = result.stdout.decode("utf-8", errors = "replace")

    print(output, flush = True)

    for line in output.splitlines():
        annotate(line)

    if "自检结果" not in output:
        # 进程退出了却没有报告：没走到自检就崩了，或者 --self-check 根本没传进程序
        print(f"::error title=打包产物自检::进程退出（退出码 {result.returncode}），但没有输出自检报告")
        return result.returncode or 1

    if result.returncode != 0:
        print(f"::error title=打包产物自检::自检失败，退出码 {result.returncode}")

    return result.returncode

if __name__ == "__main__":
    sys.exit(main())
