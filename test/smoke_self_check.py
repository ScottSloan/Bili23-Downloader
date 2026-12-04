"""
打包产物自检（--self-check）的冒烟测试。

发布流水线靠它判断产物能不能发（见 scripts/verify_package.py 与 publish.yml 的
Verify 步骤），而那条流水线只在发版时才跑。自检本身坏掉 —— 在源码上就跑不通，
或者该报的错没报出来 —— 平时不会有任何征兆，要等到发版那天才被发现，
那时它要么拦下一个好的版本，要么放行一个坏的。这里在每次提交时把两头都钉住。

必须在子进程中执行：自检会构造真正的 Application 与 MainWindow，
结束时直接终止进程（见 main.py 的 shutdown_process）。
"""

from pathlib import Path
import subprocess
import sys
import textwrap

ROOT = Path(__file__).resolve().parent.parent

# 自检的看门狗是 180 秒，这里留出余量，让卡住时看到的是自检自己打印的线程栈
TIMEOUT = 240


def _run_self_check(prelude: str = ""):
    # 与三个平台的启动器一致：import main 后调用 _main()，不以 __main__ 运行 main.py
    code = textwrap.dedent(f"""
        import sys
        sys.path.insert(0, "src")
        sys.argv = ["main.py", "--self-check"]
        {prelude}
        from main import _main
        _main()
    """)

    return subprocess.run(
        [sys.executable, "-c", code],
        cwd = ROOT,
        capture_output = True,
        text = True,
        encoding = "utf-8",
        errors = "replace",
        timeout = TIMEOUT,
    )


def _report(result) -> str:
    output = result.stdout + result.stderr

    assert "自检结果" in output, f"没有输出自检报告，退出码 {result.returncode}\n{output}"

    return output[output.index("自检结果"):]


def test_self_check_passes_from_source():
    result = _run_self_check()
    report = _report(result)

    assert result.returncode == 0, f"从源码运行自检失败：\n{report}"
    assert "[FAIL]" not in report


def test_self_check_reports_missing_dependency():
    # 置为 None 的模块在导入时抛 ImportError，模拟运行时漏带了这个包。
    # verhub_sdk 只在检查更新时才惰性导入，正是遍历应用模块碰不到、需要点名检查的那一类
    result = _run_self_check("sys.modules['verhub_sdk'] = None")
    report = _report(result)

    assert result.returncode != 0, f"缺少依赖时自检仍然通过：\n{report}"
    assert "verhub_sdk" in report
