"""异常类型测试（对齐 easy_tdx 原实现的 exceptions 层次）。"""

import os
import socket
import tempfile
import threading
import unittest
from pathlib import Path

from easy_tdx import _core
from easy_tdx.exceptions import (
    TdxCommandError,
    TdxConnectionError,
    TdxDecodeError,
    TdxError,
    TdxFileNotFoundError,
    TdxOfflineError,
)


def _closed_port() -> int:
    """取一个当前没人监听的端口（连接会被立即拒绝）。"""
    sock = socket.socket()
    sock.bind(("127.0.0.1", 0))
    port = sock.getsockname()[1]
    sock.close()
    return port


class _DummyServer:
    """接受连接但不回应的哑服务器（用于测试参数校验路径）。"""

    def __init__(self) -> None:
        self._sock = socket.socket()
        self._sock.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
        self._sock.bind(("127.0.0.1", 0))
        self._sock.listen(4)
        self.port = self._sock.getsockname()[1]
        self._stop = threading.Event()
        self._thread = threading.Thread(target=self._serve, daemon=True)
        self._thread.start()

    def _serve(self) -> None:
        while not self._stop.is_set():
            try:
                conn, _ = self._sock.accept()
            except OSError:
                return
            threading.Thread(target=self._hold, args=(conn,), daemon=True).start()

    def _hold(self, conn: socket.socket) -> None:
        try:
            conn.settimeout(0.2)
            while not self._stop.is_set():
                try:
                    if not conn.recv(4096):
                        return
                except socket.timeout:
                    continue
                except OSError:
                    return
        finally:
            conn.close()

    def close(self) -> None:
        self._stop.set()
        try:
            self._sock.close()
        except OSError:
            pass


class ExceptionHierarchyTest(unittest.TestCase):
    def test_all_inherit_base(self):
        for exc in (
            TdxConnectionError,
            TdxDecodeError,
            TdxCommandError,
            TdxFileNotFoundError,
            TdxOfflineError,
        ):
            self.assertTrue(issubclass(exc, TdxError), exc)

    def test_base_is_exception(self):
        self.assertTrue(issubclass(TdxError, Exception))

    def test_same_objects_as_extension(self):
        self.assertIs(TdxError, _core.TdxError)
        self.assertIs(TdxConnectionError, _core.TdxConnectionError)
        self.assertIs(TdxDecodeError, _core.TdxDecodeError)


class RaisedExceptionTest(unittest.TestCase):
    def test_decode_error(self):
        # 截断的 K 线报文 -> 解析失败
        with self.assertRaises(TdxDecodeError):
            _core.parse_security_bars(b"\x00\x01", 4)

    def test_decode_error_is_catchable_as_base(self):
        with self.assertRaises(TdxError):
            _core.parse_security_bars(b"\x00\x01", 4)

    def test_connection_error(self):
        from easy_tdx import TdxClient

        # strict_host=True：不做故障转移，连接被拒后立即报错
        port = _closed_port()
        with self.assertRaises(TdxConnectionError):
            TdxClient("127.0.0.1", port, 1.0, strict_host=True)

    def test_invalid_argument_is_value_error(self):
        from easy_tdx import TdxClient

        server = _DummyServer()
        try:
            client = TdxClient("127.0.0.1", server.port, 0.3, strict_host=True)
            with self.assertRaises(ValueError):
                client.get_security_count(9)
        finally:
            server.close()

    def test_config_write_error_is_oserror(self):
        with tempfile.TemporaryDirectory() as tmp:
            # 把配置目录指向一个已存在的文件 -> 创建目录失败
            blocker = Path(tmp) / "not-a-dir"
            blocker.write_text("x", encoding="utf-8")
            os.environ["EASY_TDX_CONFIG_DIR"] = str(blocker)
            try:
                with self.assertRaises(OSError):
                    _core.save_best_host("1.2.3.4")
            finally:
                os.environ.pop("EASY_TDX_CONFIG_DIR", None)


if __name__ == "__main__":
    unittest.main()
