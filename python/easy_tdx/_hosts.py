"""节点挑选（``from_best_host`` 的共用逻辑）。

参考实现在所有候选节点都测不通时**回退到第一个候选**，而不是直接抛错；
本项目的 8 个 ``from_best_host``（同步 / 异步 × A 股 / ex / mac-ex / mac）
统一采用同一策略：

* 候选列表为空 → 抛 :class:`~easy_tdx.exceptions.TdxConnectionError`；
* 测速全部失败 → 回退到第一个候选（真正的连接失败会在首次使用时暴露）。

策略集中在这里，避免各处各写一套而出现行为漂移。
"""

from __future__ import annotations

from typing import Callable, Sequence

from .exceptions import TdxConnectionError

__all__ = ["select_best_host"]


def select_best_host(
    hosts: Sequence[str],
    ranked: Sequence[tuple[str, float]],
    save: Callable[[str], None],
) -> str:
    """从测速结果里挑一台主机，并记录到配置文件。

    Args:
        hosts: 候选节点列表（测速全部失败时回退到第一个）。
        ranked: 测速结果，按延迟升序（空表示全部节点都测不通）。
        save: 保存最佳主机的回调（不同市场写不同的配置项）。

    Returns:
        选中的主机地址。

    Raises:
        TdxConnectionError: 候选节点列表为空。
    """
    if not hosts:
        raise TdxConnectionError("没有候选节点")
    best = ranked[0][0] if ranked else hosts[0]
    save(best)
    return best
