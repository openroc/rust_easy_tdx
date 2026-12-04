"""本地缓存（沪深 A 股证券列表）。

与 `easy_tdx` 原实现共用同一份缓存目录：``~/.easy_tdx/cache/security_list_all.json``，
缓存有效期 1 天。
"""

from __future__ import annotations

import json
import os
import tempfile
from datetime import datetime
from pathlib import Path
from typing import Any
from zoneinfo import ZoneInfo

__all__ = [
    "CACHE_DIR",
    "CACHE_MAX_AGE",
    "load_security_list_cache",
    "save_security_list_cache",
]

_SHANGHAI_TZ = ZoneInfo("Asia/Shanghai")

def _cache_dir() -> Path:
    """缓存目录：优先 ``EASY_TDX_CONFIG_DIR``，其次 ``~/.easy_tdx/cache``。"""
    override = os.environ.get("EASY_TDX_CONFIG_DIR")
    if override:
        return Path(override) / "cache"
    return Path.home() / ".easy_tdx" / "cache"


CACHE_DIR = _cache_dir()
CACHE_MAX_AGE = 86400  # 1 天
_CACHE_FILE = "security_list_all.json"


def load_security_list_cache() -> list[dict[str, Any]] | None:
    """读取缓存的证券列表；缓存不存在或过期时返回 ``None``。"""
    path = _cache_dir() / _CACHE_FILE
    if not path.exists():
        return None
    try:
        raw = json.loads(path.read_text("utf-8"))
        updated = datetime.fromisoformat(raw["updated"])
        # 旧缓存可能是 naive datetime，统一按上海时区比较，避免跨时区误判过期。
        if updated.tzinfo is None:
            updated = updated.replace(tzinfo=_SHANGHAI_TZ)
        if (datetime.now(_SHANGHAI_TZ) - updated).total_seconds() > CACHE_MAX_AGE:
            return None
        return list(raw["data"])
    except Exception:
        return None


def save_security_list_cache(stocks: list[dict[str, Any]]) -> None:
    """把证券列表写入本地缓存（先写临时文件再原子替换）。"""
    cache_dir = _cache_dir()
    cache_dir.mkdir(parents=True, exist_ok=True)
    data = {
        "updated": datetime.now(_SHANGHAI_TZ).isoformat(),
        "count": len(stocks),
        "data": stocks,
    }
    target = cache_dir / _CACHE_FILE
    fd, tmp_name = tempfile.mkstemp(
        dir=str(cache_dir), prefix=".security_list_", suffix=".tmp"
    )
    try:
        with os.fdopen(fd, "w", encoding="utf-8", newline="") as fh:
            fh.write(json.dumps(data, ensure_ascii=False))
            fh.flush()
            os.fsync(fh.fileno())
        os.replace(tmp_name, target)
    except BaseException:
        try:
            os.unlink(tmp_name)
        except OSError:
            pass
        raise
