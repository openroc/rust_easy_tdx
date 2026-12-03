"""从通达信客户端的 ``connect.cfg`` 读取扩展行情（ex）节点，并测试 ex 协议功能。

通达信金融终端把扩展市场（DS = 扩展市场）节点写在 ``connect.cfg`` 的
``[DSHOST]`` 段里::

    [DSHOST]
    HostNum=16
    PrimaryHost=9
    HostName01=扩展市场深圳双线1
    IPAddress01=112.74.214.43
    Port01=7727

本脚本会：

1. 解析该文件，取出全部 ex 节点（地址 + 端口）和主站；
2. 用 ex 协议逐个测速（TCP 连接 + ``get_instrument_count``）；
3. 对可达节点跑一遍全部 ex 命令，逐条报告结果。

用法::

    python scripts/test_ex_from_connect_cfg.py
    python scripts/test_ex_from_connect_cfg.py --cfg S:\\win-apps\\new_tdx\\connect.cfg
"""

from __future__ import annotations

import argparse
import configparser
import sys
from dataclasses import asdict, is_dataclass
from pathlib import Path
from typing import Any

DEFAULT_CFG = r"S:\win-apps\new_tdx\connect.cfg"

MARKET = 31  # 香港主板
CODE = "00700"
CATEGORY = 3  # 期货类别
DATE = 20250108


def _read_text(path: str) -> str:
    """按 UTF-8 / GBK 顺序尝试解码 connect.cfg。"""
    raw = Path(path).read_bytes()
    for enc in ("utf-8-sig", "gbk", "latin-1"):
        try:
            return raw.decode(enc)
        except UnicodeDecodeError:
            continue
    return raw.decode("utf-8", errors="replace")


def read_ex_hosts(cfg_path: str) -> tuple[list[tuple[str, int]], int]:
    """从 connect.cfg 的 ``[DSHOST]`` 段读取 ex 节点。

    Returns:
        (节点列表 [(host, port), ...], 主站序号)
    """
    parser = configparser.ConfigParser(interpolation=None)
    parser.optionxform = str  # 保留大小写
    parser.read_string(_read_text(cfg_path))

    if not parser.has_section("DSHOST"):
        return [], -1

    section = parser["DSHOST"]
    try:
        host_num = int(section.get("HostNum", "0"))
    except ValueError:
        host_num = 0
    try:
        primary = int(section.get("PrimaryHost", "-1"))
    except ValueError:
        primary = -1

    hosts: list[tuple[str, int]] = []
    for i in range(1, host_num + 1):
        ip = section.get(f"IPAddress{i:02d}", "").strip()
        if not ip:
            continue
        try:
            port = int(section.get(f"Port{i:02d}", "7727").strip())
        except ValueError:
            port = 7727
        hosts.append((ip, port))
    return hosts, primary


def _plain(value: Any) -> Any:
    if is_dataclass(value) and not isinstance(value, type):
        return {k: _plain(v) for k, v in asdict(value).items() if not k.startswith("_")}
    if isinstance(value, dict):
        return {k: _plain(v) for k, v in value.items()}
    if isinstance(value, (list, tuple)):
        return [_plain(v) for v in value]
    if hasattr(value, "strftime"):
        return value.strftime("%Y-%m-%d %H:%M:%S")
    if isinstance(value, (int, float, str, bool)) or value is None:
        return value
    return str(value)


def _call(fn, *args, **kwargs) -> Any:
    try:
        return _plain(fn(*args, **kwargs))
    except Exception as exc:  # noqa: BLE001 - 测试脚本需要记录失败原因
        return {"__error__": type(exc).__name__, "detail": str(exc)[:120]}


def _summary(value: Any) -> str:
    if isinstance(value, list):
        return f"{len(value)} 条"
    if isinstance(value, dict):
        if "__error__" in value:
            return f"异常 {value['__error__']}"
        return f"{len(value)} 字段"
    return str(value)


def run_commands(host: str, port: int, timeout: float) -> dict:
    """在指定节点上跑一遍全部 ex 命令。"""
    from easy_tdx.ex import ExTdxClient

    out: dict = {}
    with ExTdxClient(host, port, timeout, auto_reconnect=False) as c:
        out["instrument_count"] = _call(c.get_instrument_count)
        out["markets"] = _call(c.get_markets)
        out["instrument_info"] = _call(c.get_instrument_info, 0, 5)
        out["instrument_quote"] = _call(c.get_instrument_quote, MARKET, CODE)
        out["instrument_quote_list"] = _call(
            c.get_instrument_quote_list, MARKET, CATEGORY, 0, 5
        )
        out["instrument_bars"] = _call(c.get_instrument_bars, 9, MARKET, CODE, 0, 5)
        out["history_bars_range"] = _call(
            c.get_history_instrument_bars_range, MARKET, CODE, DATE, DATE
        )
        out["minute_time"] = _call(c.get_minute_time_data, MARKET, CODE)
        out["history_minute_time"] = _call(c.get_history_minute_time_data, MARKET, CODE, DATE)
        out["transaction"] = _call(c.get_transaction_data, MARKET, CODE, 0, 5)
        out["history_transaction"] = _call(
            c.get_history_transaction_data, MARKET, CODE, DATE, 0, 5
        )
    return out


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--cfg", default=DEFAULT_CFG, help="通达信 connect.cfg 路径")
    parser.add_argument("--timeout", type=float, default=10.0, help="单条命令超时（秒）")
    parser.add_argument("--ping-timeout", type=float, default=5.0, help="测速超时（秒）")
    parser.add_argument("--only", help="只测这一个节点 host:port")
    parser.add_argument("--skip-ping", action="store_true", help="跳过测速，直接测全部节点")
    args = parser.parse_args()

    if not Path(args.cfg).exists():
        print(f"配置文件不存在: {args.cfg}")
        return 2

    hosts, primary = read_ex_hosts(args.cfg)
    if not hosts:
        print(f"{args.cfg} 中没有 [DSHOST] 段，无法获取 ex 节点")
        return 2

    ports = {p for _, p in hosts}
    print(f"配置文件: {args.cfg}")
    print(f"[DSHOST] 节点数: {len(hosts)}  端口: {sorted(ports)}  主站序号: {primary}")
    if primary >= 0 and primary < len(hosts):
        print(f"主站: {hosts[primary][0]}:{hosts[primary][1]}")
    print()

    if args.only:
        hp = args.only.split(":")
        hosts = [(hp[0], int(hp[1]) if len(hp) > 1 else 7727)]
        primary = 0

    from easy_tdx.ex import ExTdxClient

    reachable: list[tuple[str, int, float]] = []
    if not args.skip_ping:
        print("--- 测速 ---")
        for host, port in hosts:
            try:
                ranked = ExTdxClient.ping_all([host], port, args.ping_timeout)
            except Exception as exc:  # noqa: BLE001
                print(f"  {host}:{port}  测速异常 {type(exc).__name__}")
                continue
            if ranked:
                latency = ranked[0][1]
                reachable.append((host, port, latency))
                print(f"  {host}:{port}  可达  {latency:.0f} ms")
            else:
                print(f"  {host}:{port}  不可达")
        print()

    targets = reachable if not args.skip_ping else [(h, p, 0.0) for h, p in hosts]
    if not targets:
        print("没有可达的 ex 节点")
        return 1

    print("--- 功能测试 ---")
    ok_count = 0
    for host, port, latency in targets:
        print(f"[{host}:{port}]  {latency:.0f} ms")
        results = run_commands(host, port, args.timeout)
        for name, value in results.items():
            if isinstance(value, dict) and "__error__" in value:
                print(f"  {name:22s} 失败  {value['__error__']}: {value.get('detail', '')}")
            else:
                ok_count += 1
                print(f"  {name:22s} 成功  {_summary(value)}")
        print()

    print(f"合计成功 {ok_count} / {len(targets) * len(results)}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
