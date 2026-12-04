"""本地 mock 行情服务器（测试辅助脚本，不参与 unittest 收集）。

用法::

    python _mock_tdx_server.py <mode>

启动后在 stdout 打印 ``PORT <port>``，随后开始服务。

之所以用**独立进程**而不是线程：Rust 侧的 PyO3 绑定在执行阻塞调用时持有
GIL，同进程内的 mock 服务器线程会因此无法运行（无法回应握手）。

模式：

* ``setup_only``：回应握手（两个请求各回一个空帧），之后保持沉默；
* ``truncated``：第一个握手请求正常回应，第二个只回半截帧头；
* ``silent``：接受连接但完全不回应（客户端会等到读超时）；
* ``count``：回应握手，之后对每个 security_count 请求回一个计数帧。
"""

from __future__ import annotations

import socket
import struct
import sys
import threading
import time

# 握手命令的字节数（cmd1 / cmd2 固定 13 字节）。
_SETUP_REQUEST_SIZE = 13

# security_count 命令的字节数（12 字节头 + 2 字节市场 + 4 字节校验）。
_COUNT_REQUEST_SIZE = 18

# security_count 请求的固定头部与校验位（与 Rust 侧 GetSecurityCountCmd 一致）。
_COUNT_HEADER = bytes(
    [0x0C, 0x0C, 0x18, 0x6C, 0x00, 0x01, 0x08, 0x00, 0x08, 0x00, 0x4E, 0x04]
)
_COUNT_TRAILER = bytes([0x75, 0xC7, 0x33, 0x01])


def _empty_frame() -> bytes:
    """构造一个合法的空响应帧（无压缩、无数据）。"""
    return struct.pack("<IIIHH", 0, 0, 0, 0, 0)


def _recv_exact(conn: socket.socket, size: int) -> bytes | None:
    buf = b""
    while len(buf) < size:
        try:
            chunk = conn.recv(size - len(buf))
        except OSError:
            return None
        if not chunk:
            return None
        buf += chunk
    return buf


def _setup_only(conn: socket.socket) -> None:
    """回应握手，之后保持沉默（模拟不回应心跳的服务器）。"""
    conn.settimeout(30.0)
    for _ in range(2):
        if _recv_exact(conn, _SETUP_REQUEST_SIZE) is None:
            return
        try:
            conn.sendall(_empty_frame())
        except OSError:
            return
    # 之后不再回应，但保持连接，直到客户端关闭。
    while True:
        try:
            data = conn.recv(4096)
        except socket.timeout:
            continue
        except OSError:
            break
        if not data:
            break


def _truncated(conn: socket.socket) -> None:
    """第一个握手请求正常回应，第二个只回半截帧头。"""
    conn.settimeout(30.0)
    if _recv_exact(conn, _SETUP_REQUEST_SIZE) is None:
        return
    try:
        conn.sendall(_empty_frame())
    except OSError:
        return
    if _recv_exact(conn, _SETUP_REQUEST_SIZE) is None:
        return
    try:
        conn.sendall(b"\x00" * 8)  # 只有半个帧头：流已经错位
    except OSError:
        return
    time.sleep(10.0)


def _count(conn: socket.socket) -> None:
    """回应握手，随后对每个 security_count 请求返回固定计数。

    会**校验请求内容**：头部、市场与校验字节必须正确，否则直接断开连接，
    让测试立刻失败（否则任意 18 字节都能蒙混过关，测不出「请求字节是否正确」）。
    """
    conn.settimeout(30.0)
    for _ in range(2):
        if _recv_exact(conn, _SETUP_REQUEST_SIZE) is None:
            return
        try:
            conn.sendall(_empty_frame())
        except OSError:
            return
    count = struct.pack("<H", 26885)
    frame = struct.pack("<IIIHH", 0, 0, 0, len(count), len(count)) + count
    while True:
        request = _recv_exact(conn, _COUNT_REQUEST_SIZE)
        if request is None:
            return
        if not _is_valid_count_request(request):
            return
        try:
            conn.sendall(frame)
        except OSError:
            return


def _is_valid_count_request(request: bytes) -> bool:
    """校验 security_count 请求：12 字节头 + 2 字节市场 + 4 字节校验位。"""
    if len(request) != _COUNT_REQUEST_SIZE:
        return False
    if request[:12] != _COUNT_HEADER:
        return False
    # 市场：0=深圳、1=上海。
    if request[12:14] not in (b"\x00\x00", b"\x01\x00"):
        return False
    return request[14:] == _COUNT_TRAILER


def _silent(conn: socket.socket) -> None:
    """接受连接后完全不回应（模拟无响应服务器），用于观察客户端的超时行为。"""
    conn.settimeout(30.0)
    while True:
        try:
            data = conn.recv(4096)
        except socket.timeout:
            continue
        except OSError:
            break
        if not data:
            break


_MODES = {
    "setup_only": _setup_only,
    "truncated": _truncated,
    "silent": _silent,
    "count": _count,
}


def main() -> None:
    mode = sys.argv[1] if len(sys.argv) > 1 else "setup_only"
    handler = _MODES[mode]
    server = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
    server.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    server.bind(("127.0.0.1", 0))
    server.listen(8)
    print("PORT", server.getsockname()[1], flush=True)
    while True:
        try:
            conn, _ = server.accept()
        except OSError:
            break
        threading.Thread(target=handler, args=(conn,), daemon=True).start()


if __name__ == "__main__":
    main()
