"""Download the pinned official Qwen3-4B-GGUF Q4_K_M file (local_qwen validation).

Records: HF model API metadata (revision sha, LFS sha256/size), download
result, local file size and SHA256. ASCII-only output.
"""
from __future__ import annotations

import hashlib
import json
import os
import sys
import time
import urllib.request

REPO_ID = "Qwen/Qwen3-4B-GGUF"
REVISION = "bc640142c66e1fdd12af0bd68f40445458f3869b"
FILENAME = "Qwen3-4B-Q4_K_M.gguf"
CACHE_DIR = os.path.join("benchmarks", "local_qwen", ".cache")


def api_tree_with_lfs() -> list[dict]:
    url = (
        "https://huggingface.co/api/models/%s/tree/main?recursive=true&expand=true" % REPO_ID
    )
    req = urllib.request.Request(url, headers={"User-Agent": "axiom-local-qwen-validation/1.0"})
    with urllib.request.urlopen(req, timeout=60) as response:
        return json.load(response)


def sha256_file(path: str) -> str:
    digest = hashlib.sha256()
    with open(path, "rb") as handle:
        for chunk in iter(lambda: handle.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def main() -> int:
    started = time.time()
    records: dict = {"repo_id": REPO_ID, "revision": REVISION, "filename": FILENAME}
    try:
        tree = api_tree_with_lfs()
        entry = next((item for item in tree if item.get("path") == FILENAME), None)
        records["hf_tree_entry"] = {
            "path": entry.get("path") if entry else None,
            "size": entry.get("size") if entry else None,
            "lfs_oid_sha256": ((entry or {}).get("lfs") or {}).get("oid"),
            "lfs_pointer_size": ((entry or {}).get("lfs") or {}).get("size"),
        }
        print("HF_TREE_ENTRY " + json.dumps(records["hf_tree_entry"], sort_keys=True), flush=True)
    except Exception as exc:  # noqa: BLE001 - record, do not fail the download
        records["hf_tree_error"] = "%s: %s" % (type(exc).__name__, exc)
        print("HF_TREE_ERROR " + records["hf_tree_error"], flush=True)

    os.makedirs(CACHE_DIR, exist_ok=True)
    try:
        from huggingface_hub import snapshot_download

        path = snapshot_download(
            repo_id=REPO_ID,
            revision=REVISION,
            allow_patterns=[FILENAME],
            cache_dir=CACHE_DIR,
        )
        local = os.path.join(path, FILENAME)
        records["snapshot_path"] = path
        records["local_path"] = local
        records["file_size"] = os.path.getsize(local)
        records["sha256"] = sha256_file(local)
        records["status"] = "DOWNLOADED"
    except Exception as exc:  # noqa: BLE001 - report exactly what happened
        records["status"] = "FAILED"
        records["error"] = "%s: %s" % (type(exc).__name__, exc)
    records["elapsed_seconds"] = round(time.time() - started, 3)
    out = os.path.join("benchmarks", "local_qwen", "evidence", "download_model.json")
    with open(out, "w", encoding="utf-8") as handle:
        json.dump(records, handle, indent=2, sort_keys=True)
    print("MODEL_DOWNLOAD_RESULT " + json.dumps(records, sort_keys=True), flush=True)
    return 0 if records.get("status") == "DOWNLOADED" else 1


if __name__ == "__main__":
    sys.exit(main())
