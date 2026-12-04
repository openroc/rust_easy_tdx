"""D 组回归测试：配置层与 GIL。

覆盖的问题：

* D-1（P2-7）配置里的时间戳格式不统一：Rust 侧写的是 UTC ``...Z``，参考实现
  写的是上海时区 ISO 8601（微秒 + ``+08:00``）；现在统一为后者；
* D-2（P2-6）配置文件损坏时的备份会**覆盖**已有备份，第一次损坏的原始内容
  丢失；现在依次使用 ``config.json.corrupt`` / ``config.json.corrupt.1`` …；
* D-3（新增）PyO3 绑定在**连接**路径上持有 GIL，连接期间（最长一个超时）
  整个解释器的其它线程都被冻住；现在连接 / 测速路径都释放 GIL。

前两条只用临时目录，不访问外网；第三条用本地 mock 服务器（独立进程）。
"""

from __future__ import annotations

import calendar
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import threading
import time
import unittest

from easy_tdx.client import TdxClient
from easy_tdx.config import get_best_host, save_best_host

_MOCK_SERVER = os.path.join(os.path.dirname(os.path.abspath(__file__)), "_mock_tdx_server.py")

# 形如 2026-12-04T11:28:01.123456+08:00
_STAMP_RE = re.compile(r"^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}\.\d{6}\+08:00$")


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


class _ConfigDirCase(unittest.TestCase):
    """把配置目录指向临时目录的基类。"""

    def setUp(self) -> None:
        self._old = os.environ.get("EASY_TDX_CONFIG_DIR")
        self.dir = tempfile.mkdtemp(prefix="easy_tdx_d_")
        os.environ["EASY_TDX_CONFIG_DIR"] = self.dir

    def tearDown(self) -> None:
        if self._old is None:
            os.environ.pop("EASY_TDX_CONFIG_DIR", None)
        else:
            os.environ["EASY_TDX_CONFIG_DIR"] = self._old
        shutil.rmtree(self.dir, ignore_errors=True)

    def config_path(self) -> str:
        return os.path.join(self.dir, "config.json")


class TestConfigTimestamp(_ConfigDirCase):
    """配置里的时间戳必须是上海时区的 ISO 8601（微秒精度）。"""

    def test_timestamp_uses_shanghai_offset(self):
        save_best_host("1.2.3.4")
        with open(self.config_path(), encoding="utf-8") as handle:
            data = json.load(handle)
        stamp = data["best_host_updated_at"]
        self.assertRegex(stamp, _STAMP_RE)
        # 时间戳应当就是「当前时间 + 8 小时」，不能是 UTC。
        # timegm 把解析结果当作 UTC，再用 -8h 换算成真实时间点（与本机时区无关）。
        parsed = calendar.timegm(time.strptime(stamp[:19], "%Y-%m-%dT%H:%M:%S")) - 8 * 3600
        self.assertLess(abs(time.time() - parsed), 5, f"时间戳不对: {stamp}")

    def test_ex_timestamp_uses_the_same_format(self):
        from easy_tdx.config import save_best_ex_host

        save_best_ex_host("5.6.7.8")
        with open(self.config_path(), encoding="utf-8") as handle:
            data = json.load(handle)
        self.assertRegex(data["best_ex_host_updated_at"], _STAMP_RE)


class TestCorruptedConfigBackup(_ConfigDirCase):
    """配置文件损坏时的备份不能覆盖已有备份。"""

    def test_backup_is_not_overwritten(self):
        with open(self.config_path(), "w", encoding="utf-8") as handle:
            handle.write("{ broken one")
        get_best_host()  # 触发读取与备份
        first = os.path.join(self.dir, "config.json.corrupt")
        self.assertTrue(os.path.exists(first), "应当生成损坏备份")
        with open(first, encoding="utf-8") as handle:
            self.assertEqual(handle.read(), "{ broken one")

        with open(self.config_path(), "w", encoding="utf-8") as handle:
            handle.write("{ broken two")
        get_best_host()
        with open(first, encoding="utf-8") as handle:
            self.assertEqual(handle.read(), "{ broken one", "已有备份不能被覆盖")
        second = os.path.join(self.dir, "config.json.corrupt.1")
        self.assertTrue(os.path.exists(second), "应当另存一份备份")
        with open(second, encoding="utf-8") as handle:
            self.assertEqual(handle.read(), "{ broken two")


class TestGilRelease(unittest.TestCase):
    """连接（阻塞网络调用）期间必须释放 GIL。"""

    def test_other_threads_run_while_connecting(self):
        server = _MockServer("silent")
        counter = 0
        running = True
        ready = threading.Event()

        def spin() -> None:
            nonlocal counter
            ready.wait()
            while running:
                counter += 1

        worker = threading.Thread(target=spin, daemon=True)
        worker.start()
        ready.set()
        client = None
        try:
            # 服务器接受连接但完全不回应 → 客户端在握手阶段会一直等到读超时
            # （两个 setup 命令各等一个超时），这段时间必须释放 GIL。
            client = TdxClient(
                host="127.0.0.1",
                port=server.port,
                timeout=1.0,
                heartbeat_interval=0,
                strict_host=True,
            )
        finally:
            running = False
            worker.join(timeout=5)
            if client is not None:
                client.close()
            server.close()
        self.assertGreater(counter, 0, "连接期间 GIL 未释放：其它线程被冻住了")


if __name__ == "__main__":
    unittest.main()
