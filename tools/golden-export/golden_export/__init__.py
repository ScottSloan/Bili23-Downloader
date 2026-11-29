"""
Bili23 Downloader 3.x 的黄金样例导出工具（ADR-001）。

以只读方式取得 2.22 的代码（git archive 解包到 .cache/，不碰 2.x 仓库），
调用其中的纯逻辑函数，把"必须等价"类别的输出导出到 fixtures/。
"""

__version__ = "0.1.0"
