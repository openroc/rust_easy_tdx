"""Rust 实现与 easy-tdx 原 Python 实现的协议性能对比。

语料（真实服务器响应 body）随仓库提交在 ``tests/fixtures/bench/*.hex``，
所以离线解码基准不需要联网；只有 ``live`` 阶段需要服务器。

分三步（两个包同名 `easy_tdx`，需在不同进程里跑）::

    # 1) 抓取真实响应 body（用原 Python 包构造请求 + 裸 socket 收帧）
    #    默认写到 bench/bodies/（临时数据，不入库）
    python scripts/bench_protocol.py capture --host 111.229.247.189

    # 2) 离线解码基准（相同 body 字节，两边各自解析）
    python scripts/bench_protocol.py decode --side ref --out bench/ref.json
    set PYTHONPATH=python
    python scripts/bench_protocol.py decode --side rust --out bench/rust.json

    # 3) 线上端到端延迟基准（同一台服务器，同样的请求）
    python scripts/bench_protocol.py live --side ref --host 111.229.247.189 --out bench/ref_live.json
    set PYTHONPATH=python
    python scripts/bench_protocol.py live --side rust --host 111.229.247.189 --out bench/rust_live.json

    # 汇总对比
    python scripts/bench_protocol.py compare bench/ref.json bench/rust.json
"""

from __future__ import annotations

import argparse
import json
import socket
import statistics
import struct
import sys
import time
import zlib
from pathlib import Path
from typing import Any

ROOT = Path(__file__).resolve().parents[1]
# 随仓库提交的语料：真实服务器返回的响应 body（hex），离线解码基准直接用它，
# 不需要联网，也不需要原 Python 包即可复现 Rust 侧的数字。
BODIES = ROOT / "tests" / "fixtures" / "bench"
# 线上抓取时的落盘目录（临时数据，不入库）
CAPTURE_DIR = ROOT / "bench" / "bodies"

SETUP_CMD1 = bytes.fromhex("0c0218930001030003000d0001")
SETUP_CMD2 = bytes.fromhex("0c0218940001030003000d0002")
HEADER_SIZE = 16

# 参与对比的协议：名字 → (请求构造, 解析入口标记)
PROTOCOLS = [
    "quotes",
    "bars",
    "index_bars",
    "minute_time",
    "transaction",
    "security_list",
    "xdxr_info",
    "finance_info",
]

MARKET = {"SH": 1, "SZ": 0}
STOCKS = [
    (MARKET["SH"], "600000"),
    (MARKET["SH"], "600519"),
    (MARKET["SH"], "601318"),
    (MARKET["SH"], "600036"),
    (MARKET["SH"], "600030"),
    (MARKET["SH"], "601899"),
    (MARKET["SH"], "600028"),
    (MARKET["SH"], "601988"),
    (MARKET["SH"], "600887"),
    (MARKET["SH"], "601166"),
    (MARKET["SZ"], "000001"),
    (MARKET["SZ"], "000002"),
    (MARKET["SZ"], "000651"),
    (MARKET["SZ"], "000858"),
    (MARKET["SZ"], "002594"),
    (MARKET["SZ"], "300750"),
    (MARKET["SZ"], "002415"),
    (MARKET["SZ"], "000333"),
    (MARKET["SZ"], "300059"),
    (MARKET["SZ"], "600276"),
]


# --------------------------------------------------------------------------- #
# 帧收发（裸 socket，与两边实现无关）
# --------------------------------------------------------------------------- #
def _recv_exact(sock: socket.socket, n: int) -> bytes:
    buf = bytearray()
    while len(buf) < n:
        chunk = sock.recv(n - len(buf))
        if not chunk:
            raise RuntimeError("连接被关闭")
        buf.extend(chunk)
    return bytes(buf)


def _read_frame(sock: socket.socket) -> bytes:
    header = _recv_exact(sock, HEADER_SIZE)
    zipsize, unzipsize = struct.unpack("<HH", header[12:16])
    raw = _recv_exact(sock, zipsize)
    if zipsize == unzipsize:
        return raw
    body = zlib.decompress(raw)
    if len(body) != unzipsize:
        raise RuntimeError("解压长度不符")
    return body


# --------------------------------------------------------------------------- #
# 抓取 body
# --------------------------------------------------------------------------- #
def _ref_requests() -> dict[str, bytes]:
    """用原 Python 包构造各协议的请求字节。"""
    from easy_tdx.commands.finance_info import GetFinanceInfoCmd
    from easy_tdx.commands.minute_time import GetMinuteTimeDataCmd
    from easy_tdx.commands.security_bars import GetIndexBarsCmd, GetSecurityBarsCmd
    from easy_tdx.commands.security_list import GetSecurityListCmd
    from easy_tdx.commands.security_quotes import GetSecurityQuotesCmd
    from easy_tdx.commands.transaction import GetTransactionDataCmd
    from easy_tdx.commands.xdxr_info import GetXdxrInfoCmd
    from easy_tdx.models.enums import KlineCategory, Market

    return {
        "quotes": GetSecurityQuotesCmd([(Market.SH, c) for _, c in STOCKS]).build_request(),
        "bars": GetSecurityBarsCmd(Market.SH, "600000", KlineCategory.DAY, 0, 800).build_request(),
        "index_bars": GetIndexBarsCmd(Market.SH, "000001", KlineCategory.DAY, 0, 800).build_request(),
        "minute_time": GetMinuteTimeDataCmd(Market.SH, "600000").build_request(),
        "transaction": GetTransactionDataCmd(Market.SH, "600000", 0, 800).build_request(),
        "security_list": GetSecurityListCmd(Market.SH, 0).build_request(),
        "xdxr_info": GetXdxrInfoCmd(Market.SH, "600000").build_request(),
        "finance_info": GetFinanceInfoCmd(Market.SH, "600000").build_request(),
    }


def _capture_one(host: str, port: int, timeout: float, request: bytes) -> bytes:
    """单条请求一条连接：服务器可能在中途断开，逐条重连更稳。"""
    last: Exception | None = None
    for _ in range(3):
        sock = None
        try:
            sock = socket.create_connection((host, port), timeout=timeout)
            sock.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
            # 只发 cmd1 + cmd2：cmd3 会让部分服务器关闭行情供数。
            for setup in (SETUP_CMD1, SETUP_CMD2):
                sock.sendall(setup)
                _read_frame(sock)
            sock.sendall(request)
            return _read_frame(sock)
        except OSError as e:  # 超时 / 连接断开
            last = e
        finally:
            if sock is not None:
                sock.close()
    raise RuntimeError(f"抓取失败: {last}")


def capture(host: str, port: int, timeout: float, out_dir: Path) -> int:
    """把各协议的响应 body 落盘，供离线解码基准复用。"""
    out_dir.mkdir(parents=True, exist_ok=True)
    requests = _ref_requests()

    for name, request in requests.items():
        body = _capture_one(host, port, timeout, request)
        (out_dir / f"{name}.hex").write_text(body.hex(), encoding="utf-8")
        print(f"{name}: {len(body)} bytes")
    return 0


def load_bodies(bodies_dir: Path | None = None) -> dict[str, bytes]:
    directory = bodies_dir or BODIES
    if not directory.exists():
        raise SystemExit(
            f"未找到 body 样本目录 {directory}，请先执行 capture --out {directory}"
        )
    out = {}
    for name in PROTOCOLS:
        path = directory / f"{name}.hex"
        if path.exists():
            out[name] = bytes.fromhex(path.read_text(encoding="utf-8").strip())
    if not out:
        raise SystemExit(f"{directory} 下没有样本")
    return out


# --------------------------------------------------------------------------- #
# 离线解码基准
# --------------------------------------------------------------------------- #
def _ref_parsers():
    from easy_tdx.commands.finance_info import GetFinanceInfoCmd
    from easy_tdx.commands.minute_time import GetMinuteTimeDataCmd
    from easy_tdx.commands.security_bars import GetIndexBarsCmd, GetSecurityBarsCmd
    from easy_tdx.commands.security_list import GetSecurityListCmd
    from easy_tdx.commands.security_quotes import GetSecurityQuotesCmd
    from easy_tdx.commands.transaction import GetTransactionDataCmd
    from easy_tdx.commands.xdxr_info import GetXdxrInfoCmd
    from easy_tdx.models.enums import KlineCategory, Market

    return {
        "quotes": GetSecurityQuotesCmd([(Market.SH, c) for _, c in STOCKS]),
        "bars": GetSecurityBarsCmd(Market.SH, "600000", KlineCategory.DAY, 0, 800),
        "index_bars": GetIndexBarsCmd(Market.SH, "000001", KlineCategory.DAY, 0, 800),
        "minute_time": GetMinuteTimeDataCmd(Market.SH, "600000"),
        "transaction": GetTransactionDataCmd(Market.SH, "600000", 0, 800),
        "security_list": GetSecurityListCmd(Market.SH, 0),
        "xdxr_info": GetXdxrInfoCmd(Market.SH, "600000"),
        "finance_info": GetFinanceInfoCmd(Market.SH, "600000"),
    }


def _rust_parsers():
    from easy_tdx import _core
    from easy_tdx.models.enums import KlineCategory, Market

    return {
        "quotes": lambda body: _core.parse_security_quotes(body),
        "bars": lambda body: _core.parse_security_bars(body, int(KlineCategory.DAY)),
        "index_bars": lambda body: _core.parse_index_bars(body, int(KlineCategory.DAY)),
        "minute_time": lambda body: _core.parse_minute_time(body),
        "transaction": lambda body: _core.parse_transaction_data(body),
        "security_list": lambda body: _core.parse_security_list(body, int(Market.SH)),
        "xdxr_info": lambda body: _core.parse_xdxr_info(body),
        "finance_info": lambda body: _core.parse_finance_info(body),
    }


def _count(result: Any) -> int:
    if isinstance(result, dict):
        return 1
    try:
        return len(result)
    except TypeError:
        return 1


def _df_parsers(side: str):
    """解析 body → pandas DataFrame（两边最终产物一致，可直接比较）。

    参考实现按其客户端实际使用的链路构造：
    K 线走 ``_merge_bar_datetime``、分时走 ``_add_minute_datetime``、
    逐笔走 ``_merge_txn_datetime``；Rust 侧走 ``easy_tdx._df`` 的对应函数。
    """
    if side == "ref":
        from easy_tdx._df import (
            _add_minute_datetime,
            _merge_bar_datetime,
            _merge_txn_datetime,
            _to_df,
        )

        cmds = _ref_parsers()
        date = 20250108
        return {
            "quotes": lambda body: _to_df(cmds["quotes"].parse_response(body)),
            "bars": lambda body: _merge_bar_datetime(
                _to_df(cmds["bars"].parse_response(body)), True
            ),
            "index_bars": lambda body: _merge_bar_datetime(
                _to_df(cmds["index_bars"].parse_response(body)), True
            ),
            "minute_time": lambda body: _add_minute_datetime(
                _to_df(cmds["minute_time"].parse_response(body)), date
            ),
            "transaction": lambda body: _merge_txn_datetime(
                _to_df(cmds["transaction"].parse_response(body)), date
            ),
            "security_list": lambda body: _to_df(
                cmds["security_list"].parse_response(body)
            ),
            "xdxr_info": lambda body: _to_df(cmds["xdxr_info"].parse_response(body)),
            "finance_info": lambda body: _to_df(
                cmds["finance_info"].parse_response(body)
            ),
        }

    from easy_tdx import _core, _df
    from easy_tdx.models.enums import KlineCategory, Market

    sh, day = int(Market.SH), int(KlineCategory.DAY)
    date = 20250108
    return {
        "quotes": lambda body: _df.quotes_df(_core.parse_security_quotes(body)),
        "bars": lambda body: _df.bars_df(_core.parse_security_bars(body, day), day),
        "index_bars": lambda body: _df.bars_df(_core.parse_index_bars(body, day), day),
        "minute_time": lambda body: _df.minute_df(
            _core.parse_minute_time(body), date
        ),
        "transaction": lambda body: _df.transaction_df(
            _core.parse_transaction_data(body), date
        ),
        "security_list": lambda body: _df.security_list_df(
            _core.parse_security_list(body, sh)
        ),
        "xdxr_info": lambda body: _df.xdxr_df(_core.parse_xdxr_info(body)),
        "finance_info": lambda body: _df.finance_df(_core.parse_finance_info(body)),
    }


def decode(
    side: str,
    iters: int,
    repeats: int,
    stage: str,
    bodies_dir: Path | None = None,
) -> dict[str, Any]:
    bodies = load_bodies(bodies_dir)
    if stage == "decode":
        if side == "ref":
            parsers = {
                k: (lambda body, c=v: c.parse_response(body))
                for k, v in _ref_parsers().items()
            }
        else:
            parsers = _rust_parsers()
    else:
        parsers = _df_parsers(side)

    results: dict[str, Any] = {}
    for name, body in bodies.items():
        parse = parsers[name]
        parsed = parse(body)
        records = _count(parsed)
        best = None
        for _ in range(repeats):
            start = time.perf_counter()
            for _ in range(iters):
                parse(body)
            elapsed = time.perf_counter() - start
            best = elapsed if best is None else min(best, elapsed)
        results[name] = {
            "bytes": len(body),
            "records": records,
            "us_per_call": best / iters * 1e6,
            "records_per_sec": records * iters / best,
        }
        print(
            f"{name}: {records} 条 / {len(body)} B → "
            f"{results[name]['us_per_call']:.1f} us/call"
        )
    return {"side": side, "mode": stage, "iters": iters, "results": results}


# --------------------------------------------------------------------------- #
# 线上端到端基准
# --------------------------------------------------------------------------- #
def _live_calls(client: Any, side: str) -> dict[str, Any]:
    """返回 {协议名: 无参可调用对象}。

    两边都走各自的高层客户端 API，返回值都是 pandas DataFrame，
    因此测到的是「网络往返 + 解码 + DataFrame 构造」的整体耗时。
    """
    if side == "ref":
        from easy_tdx.models.enums import KlineCategory, Market

        return {
            "quotes": lambda: client.get_security_quotes(
                [(Market.SH, c) for _, c in STOCKS]
            ),
            "bars": lambda: client.get_security_bars(
                Market.SH, "600000", KlineCategory.DAY, 0, 800
            ),
            "index_bars": lambda: client.get_index_bars(
                Market.SH, "000001", KlineCategory.DAY, 0, 800
            ),
            "minute_time": lambda: client.get_minute_time_data(Market.SH, "600000"),
            "transaction": lambda: client.get_transaction_data(
                Market.SH, "600000", 0, 800
            ),
            "security_list": lambda: client.get_security_list(Market.SH, 0),
            "xdxr_info": lambda: client.get_xdxr_info(Market.SH, "600000"),
            "finance_info": lambda: client.get_finance_info(Market.SH, "600000"),
        }

    from easy_tdx.models.enums import KlineCategory, Market

    sh, day = int(Market.SH), int(KlineCategory.DAY)
    return {
        "quotes": lambda: client.get_security_quotes([(m, c) for m, c in STOCKS]),
        "bars": lambda: client.get_security_bars(sh, "600000", day, 0, 800),
        "index_bars": lambda: client.get_index_bars(sh, "000001", day, 0, 800),
        "minute_time": lambda: client.get_minute_time_data(sh, "600000"),
        "transaction": lambda: client.get_transaction_data(sh, "600000", 0, 800),
        "security_list": lambda: client.get_security_list(sh, 0),
        "xdxr_info": lambda: client.get_xdxr_info(sh, "600000"),
        "finance_info": lambda: client.get_finance_info(sh, "600000"),
    }


def _patch_ref_setup() -> None:
    """原 Python 包握手会多发一条 setup cmd3，多数服务器因此不供 K 线。

    为了只对比协议实现本身的性能，这里把两边的握手统一成 cmd1 + cmd2。
    """
    from easy_tdx.transport import sync as ref_sync

    ref_sync.SETUP_COMMANDS = (SETUP_CMD1, SETUP_CMD2)


def live(side: str, host: str, port: int, timeout: float, iters: int) -> dict[str, Any]:
    """每个协议用独立连接测量。

    两个注意点：
    1. 实测部分服务器在返回一次 security_list 响应后会关闭连接，
       复用同一连接测后续协议会全部退化成超时（与实现无关），
       因此 security_list 每次迭代都重新建连。
    2. 原 Python 客户端是惰性连接（首次请求才 connect，失败重试含
       0.1s 退避），Rust 客户端构造即连接。为公平起见，两边都先显式
       建连再开始计时。
    """
    from easy_tdx import TdxClient

    if side == "ref":
        _patch_ref_setup()

    def _open():
        client = TdxClient(host=host, port=port, timeout=timeout)
        if side == "ref":
            client.connect()
        else:
            client.ensure_connected()
        return client

    results: dict[str, Any] = {}
    for name in PROTOCOLS:
        reconnect_each = name == "security_list"
        client = _open()
        try:
            call = _live_calls(client, side)[name]
            call()  # 预热
            samples = []
            for _ in range(iters):
                if reconnect_each:
                    client.close()
                    client = _open()
                    call = _live_calls(client, side)[name]
                start = time.perf_counter()
                call()
                samples.append((time.perf_counter() - start) * 1000)
            results[name] = {
                "median_ms": statistics.median(samples),
                "min_ms": min(samples),
                "p90_ms": sorted(samples)[int(len(samples) * 0.9) - 1],
            }
            print(f"{name}: 中位 {results[name]['median_ms']:.1f} ms")
        finally:
            client.close()
    return {"side": side, "mode": "live", "host": host, "iters": iters, "results": results}


# --------------------------------------------------------------------------- #
# 对比输出
# --------------------------------------------------------------------------- #
def compare(paths: list[str]) -> int:
    if len(paths) != 2:
        raise SystemExit("compare 需要两个 JSON 文件")
    left = json.loads(Path(paths[0]).read_text(encoding="utf-8"))
    right = json.loads(Path(paths[1]).read_text(encoding="utf-8"))
    lname, rname = left.get("side", "A"), right.get("side", "B")

    if left.get("mode") in ("decode", "df"):
        print(f"{'协议':<14}{lname:>12}{rname:>12}{'倍数':>10}   说明")
        for name in left["results"]:
            if name not in right["results"]:
                continue
            a = left["results"][name]
            b = right["results"][name]
            ratio = a["us_per_call"] / b["us_per_call"]
            print(
                f"{name:<14}{a['us_per_call']:>10.1f}us{b['us_per_call']:>10.1f}us"
                f"{ratio:>9.1f}x   {a['records']} 条 / {a['bytes']} B"
            )
        return 0

    print(f"{'协议':<14}{lname+' 中位':>14}{rname+' 中位':>14}{'倍数':>10}")
    for name in left["results"]:
        if name not in right["results"]:
            continue
        a = left["results"][name]["median_ms"]
        b = right["results"][name]["median_ms"]
        print(f"{name:<14}{a:>12.1f}ms{b:>12.1f}ms{a / b:>9.2f}x")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser()
    sub = parser.add_subparsers(dest="cmd", required=True)

    p_cap = sub.add_parser("capture", help="抓取真实响应 body")
    p_cap.add_argument("--host", required=True)
    p_cap.add_argument("--port", type=int, default=7709)
    p_cap.add_argument("--timeout", type=float, default=10.0)
    p_cap.add_argument(
        "--out",
        default=str(CAPTURE_DIR),
        help="body 落盘目录（默认 bench/bodies，不入库）",
    )

    p_dec = sub.add_parser("decode", help="离线解码基准")
    p_dec.add_argument("--side", choices=["ref", "rust"], required=True)
    p_dec.add_argument(
        "--stage",
        choices=["decode", "df"],
        default="decode",
        help="decode=只解析协议; df=解析并构造 DataFrame",
    )
    p_dec.add_argument("--iters", type=int, default=200)
    p_dec.add_argument("--repeats", type=int, default=3)
    p_dec.add_argument(
        "--bodies",
        default=str(BODIES),
        help="body 样本目录（默认 tests/fixtures/bench，随仓库提交）",
    )
    p_dec.add_argument("--out")

    p_live = sub.add_parser("live", help="线上端到端基准")
    p_live.add_argument("--side", choices=["ref", "rust"], required=True)
    p_live.add_argument("--host", required=True)
    p_live.add_argument("--port", type=int, default=7709)
    p_live.add_argument("--timeout", type=float, default=10.0)
    p_live.add_argument("--iters", type=int, default=20)
    p_live.add_argument("--out")

    p_cmp = sub.add_parser("compare", help="对比两份结果")
    p_cmp.add_argument("paths", nargs=2)

    args = parser.parse_args()

    if args.cmd == "capture":
        return capture(args.host, args.port, args.timeout, Path(args.out))

    if args.cmd == "decode":
        data = decode(
            args.side, args.iters, args.repeats, args.stage, Path(args.bodies)
        )
    elif args.cmd == "live":
        data = live(args.side, args.host, args.port, args.timeout, args.iters)
    else:
        return compare(args.paths)

    if args.out:
        Path(args.out).parent.mkdir(parents=True, exist_ok=True)
        Path(args.out).write_text(json.dumps(data, ensure_ascii=False, indent=1), encoding="utf-8")
    return 0


if __name__ == "__main__":
    sys.exit(main())
