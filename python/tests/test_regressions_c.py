"""C 组回归测试：流与连接健壮性。

覆盖的问题：

* C-1（P1-6）握手阶段服务器只回**半截**响应时，之前会继续用这条已经错位的
  连接，第一个业务命令会读到错位的响应（把握手的响应当成业务响应）且不报错；
  现在连接会明确失败；
* C-2（P2-1）``close()`` 之前先 join 心跳线程，而心跳线程可能正阻塞在 socket
  读上，关闭连接会被拖住整个读超时；现在关闭最多等待 2 秒；
* C-3（P2-8）连接已被心跳判定为损坏时，之前仍然往死 socket 上写，白等一个
  完整的读超时；现在立即失败（Rust 侧单测覆盖）。

这些用例都用本地 mock 服务器（独立进程，不访问外网）。
"""

from __future__ import annotations

import os
import subprocess
import sys
import time
import unittest

from easy_tdx.client import TdxClient
from easy_tdx.exceptions import TdxConnectionError

_MOCK_SERVER = os.path.join(os.path.dirname(os.path.abspath(__file__)), "_mock_tdx_server.py")


class _MockServer:
    """启动独立进程里的 mock 行情服务器。"""

    def __init__(self, mode: str):
        self.proc = subprocess.Popen(
            [sys.executable, _MOCK_SERVER, mode],
            stdout=subprocess.PIPE,
            stderr=subprocess.DEVNULL,
            text=True,
        )
        line = self.proc.stdout.readline()
        if not line.startswith("PORT"):
            raise RuntimeError(f"mock 服务器启动失败: {line!r}")
        self.port = int(line.split()[1])

    def close(self) -> None:
        try:
            self.proc.terminate()
            self.proc.wait(timeout=5)
        except Exception:  # noqa: BLE001 - 清理用的兜底
            self.proc.kill()
        finally:
            if self.proc.stdout is not None:
                self.proc.stdout.close()


class TestTruncatedHandshake(unittest.TestCase):
    """握手响应被截断时必须让连接失败，而不是继续用错位的流。"""

    def test_truncated_handshake_fails_the_connect(self):
        server = _MockServer("truncated")
        try:
            with self.assertRaises(TdxConnectionError):
                TdxClient(host="127.0.0.1", port=server.port, timeout=1.0, strict_host=True)
        finally:
            server.close()


class TestHandshakeSucceeds(unittest.TestCase):
    """正常握手（服务器回应握手）必须仍然能连上。"""

    def test_connect_succeeds_against_a_responding_server(self):
        server = _MockServer("setup_only")
        try:
            client = TdxClient(
                host="127.0.0.1",
                port=server.port,
                timeout=5.0,
                heartbeat_interval=0,
                strict_host=True,
            )
            try:
                self.assertTrue(client.is_connected())
            finally:
                client.close()
        finally:
            server.close()


class TestCloseIsBounded(unittest.TestCase):
    """``close()`` 不能被阻塞在读上的心跳线程拖住。"""

    def test_close_does_not_wait_for_the_full_socket_timeout(self):
        server = _MockServer("setup_only")
        try:
            client = TdxClient(
                host="127.0.0.1",
                port=server.port,
                timeout=10.0,
                heartbeat_interval=0.05,
                strict_host=True,
            )
            # 让心跳线程进入读阻塞（服务器不回应心跳）。
            time.sleep(0.3)
            started = time.monotonic()
            client.close()
            elapsed = time.monotonic() - started
            # 旧实现会一直等到心跳读超时（5 秒）；现在最多等 2 秒。
            self.assertLess(elapsed, 3.5, f"close() 等待了 {elapsed:.2f} 秒")
        finally:
            server.close()


if __name__ == "__main__":
    unittest.main()
