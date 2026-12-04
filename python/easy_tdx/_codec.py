"""服务器文件解析器。

与 `easy_tdx` 原实现的 `codec/` 目录对应，解析规则保持一致：

- :func:`parse_tdxhy_cfg` —— 通达信行业配置文件 ``tdxhy.cfg``
- :func:`parse_block_dat` —— 板块文件 ``block_*.dat``
- :func:`parse_financial_file_list` —— 专业财报索引 ``tdxfin/gpcw.txt``
- :func:`parse_financial_dat` —— 专业财报二进制 ``gpcw*.dat``
"""

from __future__ import annotations

import struct
from typing import Any

__all__ = [
    "parse_block_dat",
    "parse_financial_dat",
    "parse_financial_file_list",
    "parse_tdxhy_cfg",
]


def parse_tdxhy_cfg(content: bytes) -> dict[str, tuple[str, str]]:
    """解析 ``tdxhy.cfg`` 字节内容。

    Returns:
        ``{"600000": ("银行", "银行"), ...}``（通达信行业, 申万行业）
    """
    results: dict[str, tuple[str, str]] = {}
    try:
        text = content.decode("gbk", errors="replace")
        for line in text.splitlines():
            parts = line.strip().split("|")
            if len(parts) >= 3:
                # 格式: 市场|代码|行业1|||行业2
                code = parts[1]
                if len(code) == 6:
                    tdx_ind = parts[2]
                    sw_ind = parts[5] if len(parts) >= 6 else ""
                    results[code] = (tdx_ind, sw_ind)
    except Exception:
        pass
    return results


def parse_block_dat(data: bytes, filename: str = "") -> list[dict[str, Any]]:
    """解析通达信 ``.dat`` 板块文件内容。

    格式::

        Header: 384 字节（跳过）
        Count:  2 字节 (uint16 LE)
        Body:   每条记录 2813 字节 (9s + H + H + 2800s)

    Returns:
        ``[{"name": ..., "category": ..., "count": ..., "codes": [...]}, ...]``
    """
    if len(data) < 386:
        return []

    pos = 384
    (count,) = struct.unpack("<H", data[pos : pos + 2])
    pos += 2

    results: list[dict[str, Any]] = []

    # 推断板块分类 (0=行业, 1=地域, 2=概念, 3=风格)
    category = 0
    if "zs" in filename:
        category = 0
    elif "gn" in filename:
        category = 2
    elif "fg" in filename:
        category = 3

    for _ in range(count):
        if len(data) < pos + 2813:
            break

        # 板块元数据 (9 字节名称 + 2 字节股票数 + 2 字节类型)
        name_b = data[pos : pos + 9]
        stock_count, _type = struct.unpack("<HH", data[pos + 9 : pos + 13])
        name = name_b.decode("gbk", errors="replace").strip("\x00")

        # 股票代码区 (2800 字节，每只股票 7 字节)
        codes: list[str] = []
        codes_start = pos + 13
        # 安全检查：stock_count 不应超过 400 (2800 / 7)
        actual_count = min(stock_count, 400)
        for i in range(actual_count):
            c_start = codes_start + i * 7
            c_raw = data[c_start : c_start + 7]
            code = c_raw.decode("ascii", errors="replace").strip("\x00")
            if code:
                codes.append(code)

        results.append(
            {
                "name": name,
                "category": category,
                "count": stock_count,
                "codes": codes,
            }
        )

        # 跳过整个 2813 字节的记录块
        pos += 2813

    return results


def parse_financial_file_list(data: bytes) -> list[tuple[str, str, int]]:
    """解析 ``tdxfin/gpcw.txt`` 的内容。

    每行格式: ``filename,md5hash,filesize``

    Returns:
        ``[(filename, hash, filesize), ...]``
    """
    if not data:
        return []
    text = data.decode("utf-8", errors="replace").strip()
    results: list[tuple[str, str, int]] = []
    for line in text.split("\n"):
        line = line.strip()
        if not line:
            continue
        parts = line.split(",")
        if len(parts) >= 3:
            results.append((parts[0], parts[1], int(parts[2])))
    return results


def parse_financial_dat(
    data: bytes,
    report_date: int = 0,
) -> list[tuple[str, int, int, list[float]]]:
    """解析 ``gpcw*.zip`` 内的 ``.dat`` 二进制文件。

    二进制格式（参考 pytdx.crawler.history_financial_crawler）::

        Header: 20 bytes  <1h I 1H 3L
          - unknown:     int16   (h)
          - report_date: uint32  (I)
          - max_count:   uint16  (H)   -- 股票索引条目数
          - unknown1:    uint32  (L)
          - report_size: uint32  (L)   -- 每条股票数据字节长度
          - unknown2:    uint32  (L)
        Index: max_count 条，每条 11 bytes  <6s 1c 1L
          - code:        6 bytes
          - market:      1 byte        (0=SZ, 1=SH)
          - file_offset: uint32        (绝对偏移，从文件开头算)
        Data:  在 file_offset 处读取 report_size/4 个 float32

    Returns:
        ``[(code, market, report_date, [float, ...]), ...]``，其中 ``market``
        是市场号整数（0=深市，1=沪市）。
    """
    header_fmt = "<1hI1H3L"
    header_size = struct.calcsize(header_fmt)
    if len(data) < header_size:
        return []

    header = struct.unpack(header_fmt, data[:header_size])
    max_count = header[2]
    dat_report_date = header[1]
    report_size = header[4]

    if report_date == 0:
        report_date = dat_report_date

    num_fields = report_size // 4
    if num_fields <= 0:
        return []

    index_fmt = "<6s1c1L"
    index_size = struct.calcsize(index_fmt)
    index_base = header_size

    results: list[tuple[str, int, int, list[float]]] = []
    report_fmt = f"<{num_fields}f"
    report_pack_size = struct.calcsize(report_fmt)

    for i in range(max_count):
        idx_pos = index_base + i * index_size
        if idx_pos + index_size > len(data):
            break

        code_bytes, market_byte, file_offset = struct.unpack(
            index_fmt, data[idx_pos : idx_pos + index_size]
        )
        code = code_bytes.decode("ascii", errors="replace").rstrip("\x00")
        # "1c" 解出来是 1 字节，这里转成整数市场号（0=深市，1=沪市）
        market = market_byte[0] if market_byte else 0

        if not code or file_offset == 0:
            continue

        # file_offset 是绝对偏移（从文件开头算）
        data_pos = file_offset
        if data_pos + report_pack_size > len(data):
            continue

        floats = list(struct.unpack(report_fmt, data[data_pos : data_pos + report_pack_size]))
        results.append((code, market, report_date, floats))

    return results
