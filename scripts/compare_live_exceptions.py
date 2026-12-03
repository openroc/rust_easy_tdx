"""实盘对比：异常类型与 easy_tdx 原实现一致。

    set PYTHONPATH=<easy_tdx>/src
    python scripts/compare_live_exceptions.py --side ref
    set PYTHONPATH=<rust-easy-tdx>/python
    python scripts/compare_live_exceptions.py --side rust
"""

from __future__ import annotations

import argparse
import json
import socket
import sys


def _closed_port() -> int:
    sock = socket.socket()
    sock.bind(("127.0.0.1", 0))
    port = sock.getsockname()[1]
    sock.close()
    return port


def collect_ref() -> dict:
    import easy_tdx.transport.sync as sync
    from easy_tdx.commands.setup import SETUP_CMD1, SETUP_CMD2

    sync.SETUP_COMMANDS = (SETUP_CMD1, SETUP_CMD2)

    from easy_tdx.commands.security_bars import GetSecurityBarsCmd
    from easy_tdx.models.enums import Market

    out: dict = {}

    # 1) 连接失败
    try:
        sync.TdxConnection("127.0.0.1", _closed_port(), 1.0).connect()
        out["connect"] = "no-error"
    except Exception as e:  # noqa: BLE001
        out["connect"] = type(e).__name__

    # 2) 响应解析失败
    try:
        GetSecurityBarsCmd(Market.SH, "600000", 4, 0, 5).parse_response(b"\x00\x01")
        out["decode"] = "no-error"
    except Exception as e:  # noqa: BLE001
        out["decode"] = type(e).__name__

    return out


def collect_rust() -> dict:
    from easy_tdx import TdxClient
    from easy_tdx import _core

    out: dict = {}

    # 1) 连接失败
    try:
        TdxClient("127.0.0.1", _closed_port(), 1.0, strict_host=True)
        out["connect"] = "no-error"
    except Exception as e:  # noqa: BLE001
        out["connect"] = type(e).__name__

    # 2) 响应解析失败
    try:
        _core.parse_security_bars(b"\x00\x01", 4)
        out["decode"] = "no-error"
    except Exception as e:  # noqa: BLE001
        out["decode"] = type(e).__name__

    return out


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--side", choices=["ref", "rust"], required=True)
    args = parser.parse_args()

    data = collect_ref() if args.side == "ref" else collect_rust()
    print(json.dumps(data, ensure_ascii=False))
    return 0


if __name__ == "__main__":
    sys.exit(main())
