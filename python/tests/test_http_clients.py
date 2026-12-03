"""HTTP 数据源客户端测试（sina / cninfo）—— 完全离线，monkeypatch HTTP helper。"""

import unittest
from datetime import datetime
from unittest import mock

import pandas as pd

from easy_tdx import cninfo, sina
from easy_tdx.cninfo import client as cninfo_client
from easy_tdx.cninfo.models import build_detail_url, build_pdf_url
from easy_tdx.exceptions import TdxError
from easy_tdx.sina import client as sina_client
from easy_tdx.sina.models import normalize_report_type, report_type_name


SINA_PAYLOAD = {
    "result": {
        "data": {
            "report_list": {
                "20260331": {
                    "data": [
                        {
                            "item_title": "营业总收入",
                            "item_value": "54702912385.230000",
                            "item_tongbi": 0.06336,
                        },
                        {
                            "item_title": "营业成本",
                            "item_value": "12000000000.0",
                            "item_tongbi": "",
                        },
                        {"item_title": "流动资产", "item_value": ""},
                        {"item_title": "", "item_value": "1.0"},
                    ]
                },
                "20251231": {
                    "data": [
                        {
                            "item_title": "营业总收入",
                            "item_value": "51400000000.5",
                            "item_tongbi": 0.1,
                        }
                    ]
                },
                "20250630": {
                    "data": [
                        {"item_title": "营业总收入", "item_value": "48000000000.0"},
                    ]
                },
            }
        }
    }
}


class SinaModelTest(unittest.TestCase):
    def test_normalize_report_type_aliases(self):
        self.assertEqual(normalize_report_type("lrb"), "lrb")
        self.assertEqual(normalize_report_type("利润表"), "lrb")
        self.assertEqual(normalize_report_type("income"), "lrb")
        self.assertEqual(normalize_report_type("  INCOME "), "lrb")
        self.assertEqual(normalize_report_type("fzb"), "fzb")
        self.assertEqual(normalize_report_type("资产负债表"), "fzb")
        self.assertEqual(normalize_report_type("balance"), "fzb")
        self.assertEqual(normalize_report_type("llb"), "llb")
        self.assertEqual(normalize_report_type("现金流量表"), "llb")
        self.assertEqual(normalize_report_type("cashflow"), "llb")

    def test_normalize_report_type_invalid(self):
        with self.assertRaises(ValueError):
            normalize_report_type("unknown")
        with self.assertRaises(ValueError):
            normalize_report_type("")

    def test_report_type_name(self):
        self.assertEqual(report_type_name("lrb"), "利润表")
        self.assertEqual(report_type_name("fzb"), "资产负债表")
        self.assertEqual(report_type_name("llb"), "现金流量表")
        self.assertEqual(report_type_name("xxx"), "xxx")

    def test_sina_error_is_tdx_error(self):
        self.assertTrue(issubclass(sina.SinaError, TdxError))


class SinaClientTest(unittest.TestCase):
    def setUp(self):
        self.client = sina.SinaClient(timeout=1.0)

    def test_paper_code_prefix(self):
        self.assertEqual(self.client._build_paper_code("600519"), "sh600519")
        self.assertEqual(self.client._build_paper_code("000001"), "sz000001")
        self.assertEqual(self.client._build_paper_code("300750"), "sz300750")
        # 6 开头一律 sh（与参考实现一致）
        self.assertEqual(self.client._build_paper_code("688017"), "sh688017")

    def test_format_period(self):
        self.assertEqual(sina_client._format_period("20260331"), "2026-03-31")
        self.assertEqual(sina_client._format_period("20251231"), "2025-12-31")
        self.assertEqual(sina_client._format_period("bad"), "bad")

    def test_to_float(self):
        self.assertEqual(sina_client._to_float("1.5"), 1.5)
        self.assertIsNone(sina_client._to_float(""))
        self.assertIsNone(sina_client._to_float(None))
        self.assertIsNone(sina_client._to_float("abc"))

    def test_get_financial_report(self):
        captured = {}

        def fake_get_json(url, params, timeout=15.0):
            captured["url"] = url
            captured["params"] = params
            return SINA_PAYLOAD

        with mock.patch.object(sina_client, "_http_get_json", fake_get_json):
            df = self.client.get_financial_report("600519", "lrb", num=2)

        self.assertIsInstance(df, pd.DataFrame)
        self.assertEqual(captured["params"]["paperCode"], "sh600519")
        self.assertEqual(captured["params"]["source"], "lrb")
        self.assertEqual(captured["params"]["num"], "2")
        # 最近 2 期，倒序
        self.assertEqual(len(df), 2)
        self.assertEqual(list(df["报告期"]), ["2026-03-31", "2025-12-31"])
        # item_value 字符串 → float
        self.assertEqual(df["营业总收入"].iloc[0], 54702912385.23)
        # 同比伴随列
        self.assertIn("营业总收入_同比", df.columns)
        self.assertAlmostEqual(df["营业总收入_同比"].iloc[0], 0.06336)
        # 无数值的科目保留为 None
        self.assertTrue(pd.isna(df["流动资产"].iloc[0]))

    def test_get_financial_report_empty(self):
        with mock.patch.object(sina_client, "_http_get_json", lambda *a, **k: {}):
            df = self.client.get_financial_report("600519")
        self.assertTrue(df.empty)
        self.assertEqual(list(df.columns), ["报告期"])

    def test_get_financial_report_http_error(self):
        def boom(*args, **kwargs):
            raise OSError("network down")

        with mock.patch.object(sina_client, "_http_get_json", boom):
            with self.assertRaises(sina.SinaError):
                self.client.get_financial_report("600519")

    def test_get_financial_report_alias(self):
        seen = {}

        def fake_get_json(url, params, timeout=15.0):
            seen.update(params)
            return SINA_PAYLOAD

        with mock.patch.object(sina_client, "_http_get_json", fake_get_json):
            self.client.get_financial_report("000001", "利润表")
        self.assertEqual(seen["source"], "lrb")


CNINFO_PAYLOAD = {
    "announcements": [
        {
            "announcementTitle": "2026年第一季度报告",
            "announcementTypeName": "季度报告",
            "announcementId": "1234567890",
            "announcementTime": 1748798400000,
            "adjunctUrl": "finalpage/2026-06-05/1234567890.PDF",
            "adjunctType": "PDF",
        },
        {
            "announcementTitle": "关于回购股份的公告",
            "announcementTypeName": None,
            "announcementId": "9876543210",
            "announcementTime": 1748793200000,
            "adjunctUrl": "",
            "adjunctType": "PDF",
        },
    ]
}

CNINFO_MAP_PAYLOAD = {
    "stockList": [
        {"code": "688017", "orgId": "9900041602"},
        {"code": "601318", "orgId": "9900002221"},
    ]
}


class CninfoModelTest(unittest.TestCase):
    def test_build_detail_url(self):
        url = build_detail_url("688017", "123", "9900041602", 1748889600000)
        self.assertEqual(
            url,
            "https://www.cninfo.com.cn/new/disclosure/detail?"
            "stockCode=688017&announcementId=123&orgId=9900041602"
            "&announcementTime=1748889600000",
        )

    def test_build_pdf_url(self):
        self.assertEqual(
            build_pdf_url("finalpage/2026-06-05/1.PDF"),
            "http://static.cninfo.com.cn/finalpage/2026-06-05/1.PDF",
        )
        self.assertEqual(build_pdf_url(""), "")

    def test_cninfo_error_is_tdx_error(self):
        self.assertTrue(issubclass(cninfo.CninfoError, TdxError))

    def test_announcement_dataclass_fields(self):
        a = cninfo.Announcement(
            title="t",
            type="PDF",
            date="2026-06-05",
            url="u",
            code="688017",
            org_id="9900041602",
            announcement_id="1",
            announcement_time=1748889600000,
            pdf_url="http://x/1.PDF",
        )
        self.assertEqual(a.code, "688017")
        self.assertEqual(a.announcement_id, "1")


class CninfoClientTest(unittest.TestCase):
    def setUp(self):
        self.client = cninfo.CninfoClient(timeout=1.0)
        # 清空模块级 orgId 缓存，避免测试间互相影响
        cninfo_client._ORGID_MAP.clear()

    def tearDown(self):
        cninfo_client._ORGID_MAP.clear()

    def _patch(self, map_payload=None, query_payload=None, error=None):
        def fake_get_json(url, timeout=15.0):
            if error is not None and "szse_stock" in url:
                raise error
            return map_payload if map_payload is not None else CNINFO_MAP_PAYLOAD

        def fake_post_form(url, payload, timeout=15.0):
            if error is not None:
                raise error
            return query_payload if query_payload is not None else CNINFO_PAYLOAD

        return (
            mock.patch.object(cninfo_client, "_http_get_json", fake_get_json),
            mock.patch.object(cninfo_client, "_http_post_form", fake_post_form),
        )

    def test_resolve_orgid_from_dynamic_map(self):
        with self._patch()[0]:
            self.assertEqual(self.client._resolve_orgid("688017"), "9900041602")
            self.assertEqual(self.client._resolve_orgid("601318"), "9900002221")

    def test_resolve_orgid_fallback(self):
        # 动态表为空 → 回退硬编码规则
        with self._patch(map_payload={"stockList": []})[0]:
            self.assertEqual(self.client._resolve_orgid("600519"), "gssh0600519")
            self.assertEqual(self.client._resolve_orgid("430047"), "gsbj0430047")
            self.assertEqual(self.client._resolve_orgid("830799"), "gsbj0830799")
            self.assertEqual(self.client._resolve_orgid("000001"), "gssz0000001")

    def test_resolve_orgid_map_fetch_failure(self):
        with self._patch(error=OSError("boom"))[0]:
            self.assertEqual(self.client._resolve_orgid("600519"), "gssh0600519")

    def test_resolve_orgid_cache(self):
        calls = []

        def fake_get_json(url, timeout=15.0):
            calls.append(url)
            return CNINFO_MAP_PAYLOAD

        with mock.patch.object(cninfo_client, "_http_get_json", fake_get_json):
            self.client._resolve_orgid("688017")
            self.client._resolve_orgid("601318")
        self.assertEqual(len(calls), 1)

    def test_get_announcements(self):
        p1, p2 = self._patch()
        with p1, p2:
            df = self.client.get_announcements("688017", count=30, page=1)

        self.assertIsInstance(df, pd.DataFrame)
        self.assertEqual(
            list(df.columns),
            [
                "title",
                "type",
                "date",
                "url",
                "code",
                "org_id",
                "announcement_id",
                "announcement_time",
                "pdf_url",
            ],
        )
        self.assertEqual(len(df), 2)
        self.assertEqual(df["title"].iloc[0], "2026年第一季度报告")
        self.assertEqual(df["type"].iloc[0], "季度报告")
        # announcementTypeName 为 null → 回退 adjunctType
        self.assertEqual(df["type"].iloc[1], "PDF")
        # announcementTime 是 Unix 毫秒 → 本地时区日期
        expected_date = datetime.fromtimestamp(1748798400000 / 1000).strftime("%Y-%m-%d")
        self.assertEqual(df["date"].iloc[0], expected_date)
        self.assertEqual(df["code"].iloc[0], "688017")
        self.assertEqual(df["org_id"].iloc[0], "9900041602")
        self.assertEqual(df["announcement_id"].iloc[0], "1234567890")
        self.assertEqual(df["announcement_time"].iloc[0], 1748798400000)
        self.assertEqual(
            df["pdf_url"].iloc[0],
            "http://static.cninfo.com.cn/finalpage/2026-06-05/1234567890.PDF",
        )
        self.assertEqual(df["pdf_url"].iloc[1], "")
        self.assertIn(
            "stockCode=688017&announcementId=1234567890&orgId=9900041602",
            df["url"].iloc[0],
        )

    def test_get_announcements_payload(self):
        captured = {}

        def fake_post_form(url, payload, timeout=15.0):
            captured.update(payload)
            return CNINFO_PAYLOAD

        p1, p2 = self._patch()
        with p1, mock.patch.object(cninfo_client, "_http_post_form", fake_post_form):
            self.client.get_announcements("688017", count=10, page=2)

        self.assertEqual(captured["stock"], "688017,9900041602")
        self.assertEqual(captured["pageSize"], "10")
        self.assertEqual(captured["pageNum"], "2")
        self.assertEqual(captured["tabName"], "fulltext")

    def test_get_announcements_empty(self):
        p1, p2 = self._patch(query_payload={"announcements": []})
        with p1, p2:
            df = self.client.get_announcements("688017")
        self.assertTrue(df.empty)
        self.assertEqual(
            list(df.columns),
            [
                "title",
                "type",
                "date",
                "url",
                "code",
                "org_id",
                "announcement_id",
                "announcement_time",
                "pdf_url",
            ],
        )

    def test_get_announcements_http_error(self):
        def boom(*args, **kwargs):
            raise OSError("network down")

        with mock.patch.object(cninfo_client, "_http_get_json", lambda *a, **k: {}):
            with mock.patch.object(cninfo_client, "_http_post_form", boom):
                with self.assertRaises(cninfo.CninfoError):
                    self.client.get_announcements("688017")

    def test_download_pdf_without_attachment(self):
        a = cninfo.Announcement(
            title="t",
            type="PDF",
            date="2026-06-05",
            url="u",
            code="688017",
            org_id="9900041602",
            announcement_id="1",
            announcement_time=1748889600000,
            pdf_url="",
        )
        with self.assertRaises(cninfo.CninfoError):
            self.client.download_pdf(a)


if __name__ == "__main__":
    unittest.main()
