"""Download the pinned official llama.cpp Windows CPU x64 release asset.

Records: release metadata, asset URL/size, local size and SHA256. ASCII only.
"""
from __future__ import annotations

import hashlib
import json
import os
import time
import urllib.request

TAG = "b13171"
ASSET = "llama-b13171-bin-win-cpu-x64.zip"
ASSET_SIZE = 25741203
URL = "https://github.com/ggml-org/llama.cpp/releases/download/%s/%s" % (TAG, ASSET)
TARGET_DIR = os.path.join("benchmarks", "local_qwen", ".cache", "llama.cpp-%s" % TAG)
TARGET = os.path.join(TARGET_DIR, ASSET)
SHA256_PATH = os.path.join(TARGET_DIR, ASSET + ".sha256")


def sha256_file(path: str) -> str:
    digest = hashlib.sha256()
    with open(path, "rb") as handle:
        for chunk in iter(lambda: handle.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def main() -> int:
    started = time.time()
    os.makedirs(TARGET_DIR, exist_ok=True)
    records = {"tag": TAG, "asset": ASSET, "url": URL, "expected_size": ASSET_SIZE}
    if os.path.exists(TARGET) and os.path.getsize(TARGET) == ASSET_SIZE:
        records["download"] = "ALREADY_PRESENT"
    else:
        try:
            request = urllib.request.Request(
                URL, headers={"User-Agent": "axiom-local-qwen-validation/1.0"}
            )
            with urllib.request.urlopen(request, timeout=300) as response, open(
                TARGET, "wb"
            ) as handle:
                while True:
                    chunk = response.read(1024 * 1024)
                    if not chunk:
                        break
                    handle.write(chunk)
            records["download"] = "DOWNLOADED"
        except Exception as exc:  # noqa: BLE001
            records["download"] = "FAILED"
            records["error"] = "%s: %s" % (type(exc).__name__, exc)
    if os.path.exists(TARGET):
        records["file_size"] = os.path.getsize(TARGET)
        records["sha256"] = sha256_file(TARGET)
        with open(SHA256_PATH, "w", encoding="ascii") as handle:
            handle.write(records["sha256"] + "  " + ASSET + "\n")
    records["elapsed_seconds"] = round(time.time() - started, 3)
    out = os.path.join("benchmarks", "local_qwen", "evidence", "download_llama.json")
    with open(out, "w", encoding="utf-8") as handle:
        json.dump(records, handle, indent=2, sort_keys=True)
    print("LLAMA_DOWNLOAD_RESULT " + json.dumps(records, sort_keys=True), flush=True)
    return 0 if records.get("download") in ("DOWNLOADED", "ALREADY_PRESENT") else 1


if __name__ == "__main__":
    raise SystemExit(main())
