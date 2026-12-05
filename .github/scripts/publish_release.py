#!/usr/bin/env python3
"""创建 GitHub Release 并上传产物。

用法（GitHub Actions 里）：
    REPO=openroc/rust_easy_tdx TAG=v0.1.0 TOKEN=... python3 .github/scripts/publish_release.py

环境变量：
    REPO   owner/repo
    TAG    release 的 tag
    TOKEN  GitHub token（需要 contents: write）
    ASSETS 产物目录，默认 dist/
    NOTES  release 说明文件，默认 RELEASE_NOTES.md

行为：
    - release 不存在就创建，已存在就复用；
    - 同名资产先删后传，保证重跑能覆盖。
"""

import glob
import json
import os
import sys
import time
import urllib.error
import urllib.parse
import urllib.request

REPO = os.environ["REPO"]
TAG = os.environ["TAG"]
TOKEN = os.environ["TOKEN"]
ASSET_DIR = os.environ.get("ASSETS", "dist")
NOTES = os.environ.get("NOTES", "RELEASE_NOTES.md")

API = f"https://api.github.com/repos/{REPO}"
UPLOAD = f"https://uploads.github.com/repos/{REPO}"
HEADERS = {
    "Authorization": f"Bearer {TOKEN}",
    "Accept": "application/vnd.github+json",
    "X-GitHub-Api-Version": "2022-11-28",
}


def request(method, url, data=None, extra_headers=None, raw=False):
    headers = dict(HEADERS)
    if extra_headers:
        headers.update(extra_headers)
    req = urllib.request.Request(url, data=data, headers=headers, method=method)
    try:
        with urllib.request.urlopen(req) as resp:
            body = resp.read()
            if raw:
                return resp.status, body
            return resp.status, json.loads(body.decode() or "{}")
    except urllib.error.HTTPError as exc:
        return exc.code, exc.read().decode(errors="replace")
    except urllib.error.URLError as exc:
        return 0, str(exc)


def release_assets(tag):
    """取当前 release 上的资产列表（name -> {id, size}）。"""
    status, rel = request("GET", f"{API}/releases/tags/{urllib.parse.quote(tag)}")
    if status != 200:
        return {}
    return {a["name"]: {"id": a["id"], "size": a.get("size", 0)} for a in rel.get("assets", [])}


def delete_asset_and_wait(release_id, tag, name, asset_id):
    """删掉同名旧资产。

    GitHub 删除资产后，文件名不是立刻释放（紧接着上传会返回
    422 already_exists），这里轮询等它真正消失。
    """
    status, body = request("DELETE", f"{API}/releases/{release_id}/assets/{asset_id}")
    print("删除同名资产", name, "->", status)
    for _ in range(30):
        time.sleep(2)
        if name not in release_assets(tag):
            return True
    return False


def upload_asset(release_id, name, path):
    """上传单个资产；422 already_exists 时重试。"""
    url = f"{UPLOAD}/releases/{release_id}/assets?name={urllib.parse.quote(name)}"
    with open(path, "rb") as fh:
        data = fh.read()
    for attempt in range(6):
        status, body = request(
            "POST",
            url,
            data=data,
            extra_headers={"Content-Type": "application/octet-stream"},
        )
        if status == 201:
            return status, body
        if status == 422 and "already_exists" in str(body):
            print("  名字还没释放，重试", name, f"({attempt + 1})")
            time.sleep(5)
            continue
        return status, body
    return status, body


def main():
    files = sorted(
        os.path.basename(p)
        for p in glob.glob(os.path.join(ASSET_DIR, "*"))
        if os.path.isfile(p)
    )
    if not files:
        print(f"::error::{ASSET_DIR}/ 里没有产物")
        return 1
    print("assets:", files)

    status, release = request("GET", f"{API}/releases/tags/{urllib.parse.quote(TAG)}")
    if status != 200:
        notes = ""
        if os.path.exists(NOTES):
            with open(NOTES, encoding="utf-8") as fh:
                notes = fh.read()
        payload = json.dumps(
            {
                "tag_name": TAG,
                "name": TAG,
                "body": notes,
                "draft": False,
                "prerelease": False,
            }
        ).encode()
        status, release = request(
            "POST",
            f"{API}/releases",
            data=payload,
            extra_headers={"Content-Type": "application/json"},
        )
        print("create release ->", status)
        if status != 201:
            print("::error::创建 release 失败：" + str(release)[:1500])
            return 1
    else:
        print("release 已存在，复用 id =", release.get("id"))

    release_id = release["id"]
    existing = release_assets(TAG)
    print("release 上已有资产：", sorted(existing))

    failed = []
    for name in files:
        path = os.path.join(ASSET_DIR, name)
        local_size = os.path.getsize(path)
        if name in existing:
            if existing[name]["size"] == local_size:
                # 内容一样就不用折腾了（省掉删除后名字释放的等待）
                print("资产已存在且大小相同，跳过", name)
                continue
            if not delete_asset_and_wait(release_id, TAG, name, existing[name]["id"]):
                print(f"::error::旧资产 {name} 没能删掉")
                failed.append(name)
                continue
        status, body = upload_asset(release_id, name, path)
        print("上传", name, "->", status)
        if status != 201:
            print(f"::error::上传 {name} 失败：" + str(body)[:800])
            failed.append(name)

    st, rel = request("GET", f"{API}/releases/tags/{urllib.parse.quote(TAG)}")
    if st == 200:
        print("最终资产：", sorted(a["name"] for a in rel.get("assets", [])))
        print("release 页面：", rel.get("html_url"))
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
