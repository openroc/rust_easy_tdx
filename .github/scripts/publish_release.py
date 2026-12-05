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
    """取当前 release 上的资产列表（name -> {id, size}）。

    URL 上带一个随机参数做缓存击穿：GitHub API 的 GET 响应带
    Cache-Control: max-age=60，不击穿的话删除资产后短时间内轮询到的
    还是旧列表，会误判成"删不掉"。
    """
    url = f"{API}/releases/tags/{urllib.parse.quote(tag)}?_={time.time_ns()}"
    status, rel = request("GET", url)
    if status != 200:
        return {}
    return {a["name"]: {"id": a["id"], "size": a.get("size", 0)} for a in rel.get("assets", [])}


def delete_asset(release_id, asset_id):
    status, body = request("DELETE", f"{API}/releases/{release_id}/assets/{asset_id}")
    print("删除同名资产", asset_id, "->", status)
    return status


def wait_assets_gone(tag, names, timeout=300):
    """等这些资产名真正从 release 上消失。

    GitHub 删除资产后，文件名不是立刻释放（紧接着上传会返回
    422 already_exists），这里轮询等待。返回还没消失的名字列表。
    """
    pending = set(names)
    deadline = time.time() + timeout
    while pending and time.time() < deadline:
        pending &= set(release_assets(tag))
        if not pending:
            break
        time.sleep(5)
    return pending


def upload_asset(release_id, name, path):
    """上传单个资产；422 already_exists 时退避重试。"""
    url = f"{UPLOAD}/releases/{release_id}/assets?name={urllib.parse.quote(name)}"
    with open(path, "rb") as fh:
        data = fh.read()
    status, body = 0, ""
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

    # 先决定每个文件是跳过、需要替换还是直接上传
    todo = []
    skip = []
    for name in files:
        path = os.path.join(ASSET_DIR, name)
        if name in existing and existing[name]["size"] == os.path.getsize(path):
            skip.append(name)
        else:
            todo.append(name)
    if skip:
        print("已存在且大小相同，跳过：", skip)

    # 批量删除同名旧资产，再统一等名字释放（比逐个等快得多）
    stale = [n for n in todo if n in existing]
    keep_old = set()
    if stale:
        for name in stale:
            delete_asset(release_id, existing[name]["id"])
        left = wait_assets_gone(TAG, stale)
        if left:
            # 名字没能释放：release 上已经有同名的（上一版构建的）等价产物，
            # 保留它即可，不让整个作业失败。
            print(
                "::warning::同名资产没能删除，保留 release 上的原有版本："
                + ", ".join(sorted(left))
            )
            keep_old = set(left)

    failed = []
    for name in todo:
        if name in keep_old:
            continue
        path = os.path.join(ASSET_DIR, name)
        status, body = upload_asset(release_id, name, path)
        print("上传", name, "->", status)
        if status != 201:
            print(f"::error::上传 {name} 失败：" + str(body)[:800])
            failed.append(name)

    final = release_assets(TAG)
    missing = [n for n in files if n not in final]
    print("最终资产：", sorted(final))
    if missing:
        print("::error::release 上缺少资产：" + ", ".join(missing))
        failed.extend(missing)
    st, rel = request("GET", f"{API}/releases/tags/{urllib.parse.quote(TAG)}")
    if st == 200:
        print("release 页面：", rel.get("html_url"))
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
