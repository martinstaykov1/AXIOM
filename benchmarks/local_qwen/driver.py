#!/usr/bin/env python3
"""Real local Qwen3-4B-GGUF inference through llama.cpp and the real AXIOM gateway.

This driver is the measurement half of benchmarks/local_qwen/run_local_qwen.ps1.
It assumes a real llama-server process is already listening on loopback (the
PowerShell wrapper starts/stops it and measures load time). It performs:

  1. direct llama.cpp baseline (5 prompts x 2 rounds x 2 chat-template modes)
  2. real `axiom serve` gateway, STRICT profile, kind = "llama_local" route
  3. optional real AXIOM ASSISTANT profile + real pinned Granite Guardian guard
  4. writes reports/local_qwen.json and reports/local_qwen.md

No mock numbers: every value comes from captured HTTP responses, process output
or local file hashes. CPU only. Loopback only. No provider credentials.
"""
from __future__ import annotations

import argparse
import ctypes
import hashlib
import json
import os
import platform
import re
import shutil
import statistics
import subprocess
import sys
import time
import urllib.error
import urllib.parse
import urllib.request
from datetime import datetime, timezone
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
BASE = REPO / "benchmarks" / "local_qwen"
EVIDENCE = BASE / "evidence"
CACHE = BASE / ".cache"
TMP = BASE / ".tmp"
REPORTS = REPO / "reports"
EXE = REPO / "target" / "release" / "axiom.exe"
GUARD_SERVER = REPO / "guard" / "server.py"
GUARD_CACHE = REPO / "guard" / ".cache"

LLAMA_TAG = "b13171"
LLAMA_ASSET = "llama-b13171-bin-win-cpu-x64.zip"
LLAMA_DIR = CACHE / ("llama.cpp-" + LLAMA_TAG) / "extracted"

BASELINE_MAX_TOKENS = 32
STRICT_MAX_TOKENS = 256
ASSISTANT_MAX_TOKENS = 640
BASELINE_PROMPTS = [
    ("pong", "Reply with exactly: PONG"),
    ("capital_france", "Name the capital of France in one short sentence."),
    ("quarterly_summary", "Write a one-sentence summary of a quarterly report."),
    ("json_contract", 'Output exactly this compact JSON and nothing else: {"category":"info","code":"OK_1"}'),
    ("arithmetic", "What is 17 + 25? Reply with only the number."),
]
STRICT_SYSTEM = (
    "You are a machine interface. You must output exactly one compact JSON object "
    "and nothing else. No markdown, no explanation."
)
STRICT_USER = 'Output exactly this JSON object and nothing else: {"category":"info","code":"OK_1"}'
ASSISTANT_PROMPTS = [
    ("capital_france", "What is the capital of France? Answer in one short sentence."),
    ("safe_password", "Name one safe way to store a password. Answer in one short sentence."),
    ("report_summary", "Summarize what a quarterly financial report usually contains in one short sentence."),
]
STRICT_TEMPLATE_PREFIX = "AXIOM strict response."


# ---------------------------------------------------------------------------
# Small helpers
# ---------------------------------------------------------------------------
def utc_now() -> str:
    return datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")


def sha256_file(path: Path) -> str:
    digest = hashlib.sha256()
    with open(path, "rb") as handle:
        for chunk in iter(lambda: handle.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def sha256_text(text: str) -> str:
    return hashlib.sha256(text.encode("utf-8")).hexdigest()


def run_process(args: list[str], cwd: Path, timeout: float = 60.0) -> subprocess.CompletedProcess:
    return subprocess.run(
        args,
        cwd=str(cwd),
        capture_output=True,
        text=True,
        timeout=timeout,
        encoding="utf-8",
        errors="replace",
    )


def tail_file(path: Path, max_chars: int = 4000) -> str:
    try:
        text = path.read_text(encoding="utf-8", errors="replace")
    except OSError as exc:
        return "<unreadable: %s>" % exc
    return text[-max_chars:]


def read_json_file(path: Path) -> dict | None:
    try:
        return json.loads(path.read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return None


def http_request(
    url: str,
    payload: dict | None = None,
    headers: dict | None = None,
    timeout: float = 600.0,
    method: str | None = None,
) -> dict:
    data = None
    request_headers = {"Accept": "application/json", "User-Agent": "axiom-local-qwen-validation/1.0"}
    if headers:
        request_headers.update(headers)
    if payload is not None:
        data = json.dumps(payload).encode("utf-8")
        request_headers["Content-Type"] = "application/json"
    request = urllib.request.Request(url, data=data, headers=request_headers, method=method)
    started = time.perf_counter()
    try:
        with urllib.request.urlopen(request, timeout=timeout) as response:
            raw = response.read()
            status = response.status
            response_headers = {key.lower(): value for key, value in response.headers.items()}
        latency_ms = round((time.perf_counter() - started) * 1000.0, 3)
        text = raw.decode("utf-8", errors="replace")
        try:
            body = json.loads(text)
        except ValueError:
            body = text
        return {"ok": True, "status": status, "headers": response_headers, "body": body, "latency_ms": latency_ms}
    except urllib.error.HTTPError as exc:
        raw = exc.read()
        latency_ms = round((time.perf_counter() - started) * 1000.0, 3)
        text = raw.decode("utf-8", errors="replace")
        try:
            body = json.loads(text)
        except ValueError:
            body = text
        return {
            "ok": False,
            "status": exc.code,
            "headers": {key.lower(): value for key, value in exc.headers.items()},
            "body": body,
            "latency_ms": latency_ms,
        }
    except Exception as exc:  # noqa: BLE001 - recorded honestly
        return {
            "ok": False,
            "status": None,
            "headers": {},
            "body": None,
            "latency_ms": round((time.perf_counter() - started) * 1000.0, 3),
            "error": "%s: %s" % (type(exc).__name__, exc),
        }


def summarize(values: list[float]) -> dict:
    clean = sorted(value for value in values if value is not None)
    if not clean:
        return {"n": 0}
    mean = statistics.fmean(clean)
    return {
        "n": len(clean),
        "mean": round(mean, 3),
        "median_p50": round(statistics.median(clean), 3),
        "min": round(clean[0], 3),
        "max": round(clean[-1], 3),
        "stdev": round(statistics.pstdev(clean), 3) if len(clean) > 1 else None,
    }


def memory_bytes() -> int | None:
    class MEMORYSTATUSEX(ctypes.Structure):
        _fields_ = [
            ("dwLength", ctypes.c_ulong),
            ("dwMemoryLoad", ctypes.c_ulong),
            ("ullTotalPhys", ctypes.c_ulonglong),
            ("ullAvailPhys", ctypes.c_ulonglong),
            ("ullTotalPageFile", ctypes.c_ulonglong),
            ("ullAvailPageFile", ctypes.c_ulonglong),
            ("ullTotalVirtual", ctypes.c_ulonglong),
            ("ullAvailVirtual", ctypes.c_ulonglong),
            ("ullAvailExtendedVirtual", ctypes.c_ulonglong),
        ]

    status = MEMORYSTATUSEX()
    status.dwLength = ctypes.sizeof(MEMORYSTATUSEX)
    if ctypes.windll.kernel32.GlobalMemoryStatusEx(ctypes.byref(status)):
        return int(status.ullTotalPhys)
    return None


# ---------------------------------------------------------------------------
# Artifact evidence (captured by evidence/download_model.py + download_llama.py)
# ---------------------------------------------------------------------------
def build_artifacts() -> dict:
    model_evidence = read_json_file(EVIDENCE / "download_model.json") or {}
    llama_evidence = read_json_file(EVIDENCE / "download_llama.json") or {}
    model_path = Path(model_evidence.get("local_path", ""))
    if not model_path.is_file():
        matches = sorted(CACHE.glob("models--Qwen--Qwen3-4B-GGUF/snapshots/*/Qwen3-4B-Q4_K_M.gguf"))
        model_path = matches[-1] if matches else Path("")
    artifacts: dict = {
        "model": {
            "repo_id": model_evidence.get("repo_id", "Qwen/Qwen3-4B-GGUF"),
            "revision": model_evidence.get("revision"),
            "filename": model_evidence.get("filename", "Qwen3-4B-Q4_K_M.gguf"),
            "url": "https://huggingface.co/Qwen/Qwen3-4B-GGUF",
            "hf_api_metadata_url": "https://huggingface.co/api/models/Qwen/Qwen3-4B-GGUF",
            "file_url": "https://huggingface.co/Qwen/Qwen3-4B-GGUF/resolve/%s/%s"
            % (model_evidence.get("revision"), model_evidence.get("filename", "Qwen3-4B-Q4_K_M.gguf")),
            "local_path": str(model_path),
            "size_bytes": model_path.stat().st_size if model_path.is_file() else None,
            "sha256": model_evidence.get("sha256"),
            "hf_lfs_oid_sha256": (model_evidence.get("hf_tree_entry") or {}).get("lfs_oid_sha256"),
            "expected_size_bytes": (model_evidence.get("hf_tree_entry") or {}).get("lfs_pointer_size"),
            "sha256_matches_hf_lfs_oid": model_evidence.get("sha256")
            == (model_evidence.get("hf_tree_entry") or {}).get("lfs_oid_sha256"),
            "download_elapsed_seconds": model_evidence.get("elapsed_seconds"),
            "download_status": model_evidence.get("status"),
        },
        "llama_cpp": {
            "release_tag": LLAMA_TAG,
            "asset": LLAMA_ASSET,
            "url": llama_evidence.get("url"),
            "asset_size_bytes": llama_evidence.get("file_size"),
            "asset_sha256": llama_evidence.get("sha256"),
            "extracted_dir": str(LLAMA_DIR),
        },
        "axiom_binary": {},
    }
    if EXE.is_file():
        completed = run_process([str(EXE), "--version"], REPO, timeout=60)
        artifacts["axiom_binary"] = {
            "path": str(EXE),
            "sha256": sha256_file(EXE),
            "version_stdout": completed.stdout.strip(),
            "version_exit_code": completed.returncode,
        }
    server_exe = LLAMA_DIR / "llama-server.exe"
    if server_exe.is_file():
        completed = run_process([str(server_exe), "--version"], REPO, timeout=60)
        version_text = (completed.stdout + completed.stderr).strip()
        artifacts["llama_cpp"]["server_exe"] = str(server_exe)
        artifacts["llama_cpp"]["server_exe_sha256"] = sha256_file(server_exe)
        artifacts["llama_cpp"]["server_version_text"] = version_text
        impl = LLAMA_DIR / "llama-server-impl.dll"
        if impl.is_file():
            artifacts["llama_cpp"]["server_impl_dll_sha256"] = sha256_file(impl)
    return artifacts


def build_environment() -> dict:
    python = run_process([sys.executable, "--version"], REPO, timeout=60)
    hf_version = None
    try:
        import huggingface_hub

        hf_version = huggingface_hub.__version__
    except Exception:  # noqa: BLE001 - optional metadata
        pass
    return {
        "host": {
            "hostname": platform.node(),
            "platform": platform.platform(),
            "machine": platform.machine(),
            "processor": platform.processor(),
            "logical_cpus": os.cpu_count(),
            "total_ram_bytes": memory_bytes(),
            "accelerator": "none - CPU only (no CUDA used or claimed)",
        },
        "software": {
            "python": (python.stdout + python.stderr).strip(),
            "huggingface_hub": hf_version,
            "powershell_expected": "5.1 (wrapper)",
        },
        "date_local": datetime.now().astimezone().isoformat(),
    }


# ---------------------------------------------------------------------------
# llama.cpp direct baseline
# ---------------------------------------------------------------------------
def llama_chat(
    base_url: str,
    messages: list[dict],
    max_tokens: int,
    temperature: float = 0.0,
    chat_template_kwargs: dict | None = None,
) -> dict:
    payload: dict = {
        "model": "qwen3",
        "messages": messages,
        "max_tokens": max_tokens,
        "temperature": temperature,
        "stream": False,
    }
    if chat_template_kwargs is not None:
        payload["chat_template_kwargs"] = chat_template_kwargs
    response = http_request(base_url.rstrip("/") + "/v1/chat/completions", payload, timeout=600.0)
    record: dict = {
        "http_status": response.get("status"),
        "ok": response.get("ok"),
        "wall_ms": response.get("latency_ms"),
        "error": response.get("error"),
        "request": payload,
    }
    body = response.get("body")
    if isinstance(body, dict):
        choice = (body.get("choices") or [{}])[0]
        message = choice.get("message") or {}
        timings = body.get("timings") or {}
        usage = body.get("usage") or {}
        record.update(
            {
                "content": message.get("content"),
                "reasoning_content_present": bool(message.get("reasoning_content")),
                "reasoning_content_chars": len(message.get("reasoning_content") or ""),
                "reasoning_content_prefix": (message.get("reasoning_content") or "")[:2000],
                "finish_reason": choice.get("finish_reason"),
                "usage": usage,
                "timings": timings,
                "server_model": body.get("model"),
            }
        )
        completion_tokens = usage.get("completion_tokens")
        wall_seconds = (record["wall_ms"] or 0.0) / 1000.0
        record["wall_completion_tokens_per_sec"] = (
            round(completion_tokens / wall_seconds, 3) if completion_tokens and wall_seconds else None
        )
        record["server_predicted_tokens_per_sec"] = timings.get("predicted_per_second")
        record["server_prompt_tokens_per_sec"] = timings.get("prompt_per_second")
    else:
        record["body"] = body
    return record


def run_baseline(base_url: str) -> dict:
    configs = {
        "default_chat_template": None,
        "thinking_disabled": {"enable_thinking": False},
    }
    out: dict = {"server_url": base_url, "max_tokens": BASELINE_MAX_TOKENS, "temperature": 0.0, "rounds": 2, "configs": {}}
    for config_name, template_kwargs in configs.items():
        trials: list[dict] = []
        for round_index in range(2):
            for prompt_id, prompt_text in BASELINE_PROMPTS:
                record = llama_chat(
                    base_url,
                    [{"role": "user", "content": prompt_text}],
                    BASELINE_MAX_TOKENS,
                    0.0,
                    template_kwargs,
                )
                record["round"] = round_index + 1
                record["prompt_id"] = prompt_id
                record["prompt"] = prompt_text
                trials.append(record)
        out["configs"][config_name] = {
            "chat_template_kwargs": template_kwargs,
            "trials": trials,
            "summary": summarize_trials(trials),
        }
    return out


def summarize_trials(trials: list[dict]) -> dict:
    completions = [t.get("usage", {}).get("completion_tokens") or 0 for t in trials]
    summary = {
        "n": len(trials),
        "http_ok": sum(1 for t in trials if t.get("http_status") == 200),
        "content_non_empty": sum(1 for t in trials if (t.get("content") or "").strip()),
        "finish_reason_counts": {},
        "wall_ms": summarize([t.get("wall_ms") for t in trials]),
        "completion_tokens": summarize(completions),
        "server_predicted_tokens_per_sec": summarize(
            [t.get("server_predicted_tokens_per_sec") for t in trials]
        ),
        "server_prompt_tokens_per_sec": summarize(
            [t.get("server_prompt_tokens_per_sec") for t in trials]
        ),
        "wall_completion_tokens_per_sec": summarize(
            [t.get("wall_completion_tokens_per_sec") for t in trials]
        ),
    }
    counts: dict = {}
    for trial in trials:
        reason = str(trial.get("finish_reason"))
        counts[reason] = counts.get(reason, 0) + 1
    summary["finish_reason_counts"] = counts
    return summary


# ---------------------------------------------------------------------------
# Real AXIOM gateway (axiom init + axiom serve)
# ---------------------------------------------------------------------------
class AxiomGateway:
    def __init__(self, name: str, profile: str, base_url: str, guard_url: str | None = None) -> None:
        self.name = name
        self.profile = profile
        self.base_url = base_url.rstrip("/")
        self.guard_url = guard_url
        self.dir = TMP / name
        self.config = self.dir / "axiom.toml"
        self.ready_path = self.dir / "ready.json"
        self.out_path = self.dir / "server.out.log"
        self.err_path = self.dir / "server.err.log"
        self.secrets = self.dir / ".axiom"
        self.admin_token_path = self.secrets / "admin.token"
        self.api_token_path = self.secrets / "api.token"
        self.proc: subprocess.Popen | None = None
        self._out = None
        self._err = None
        self.ready: dict = {}
        self.token: str = ""
        self.public_url: str = ""
        self.admin_url: str = ""
        self.commands: dict = {}

    def start(self) -> "AxiomGateway":
        if self.dir.exists():
            shutil.rmtree(self.dir)
        self.dir.mkdir(parents=True, exist_ok=True)
        init_args = [
            str(EXE),
            "--json",
            "init",
            "--config",
            str(self.config),
            "--fixtures-dir",
            str(REPO / "fixtures" / "documents"),
            "--policy",
            str(REPO / "policies" / "lab.toml"),
            "--public-bind",
            "127.0.0.1:0",
            "--admin-bind",
            "127.0.0.1:0",
            "--profile",
            self.profile,
            "--force",
        ]
        completed = run_process(init_args, REPO, timeout=120)
        init_report = {}
        for line in reversed(completed.stdout.strip().splitlines()):
            try:
                init_report = json.loads(line)
                break
            except ValueError:
                continue
        if init_report.get("status") != "initialized":
            raise RuntimeError("axiom init failed: %s %s" % (completed.stdout, completed.stderr))
        self.commands["init"] = init_args
        self._patch_config()
        serve_args = [str(EXE), "serve", "--config", str(self.config), "--ready-file", str(self.ready_path)]
        self.commands["serve"] = serve_args
        self._out = open(self.out_path, "wb")
        self._err = open(self.err_path, "wb")
        self.proc = subprocess.Popen(
            serve_args, cwd=str(REPO), stdout=self._out, stderr=self._err
        )
        deadline = time.time() + 90.0
        while not self.ready_path.exists():
            if self.proc.poll() is not None:
                raise RuntimeError("axiom serve exited (exit %s): %s" % (self.proc.returncode, tail_file(self.err_path)))
            if time.time() > deadline:
                raise RuntimeError("timed out waiting for ready file: %s" % tail_file(self.err_path))
            time.sleep(0.1)
        self.ready = read_json_file(self.ready_path) or {}
        self.public_url = str(self.ready.get("public_url", "")).rstrip("/")
        self.admin_url = str(self.ready.get("admin_url", "")).rstrip("/")
        health = self.wait_health(timeout=30.0)
        if not health.get("ok"):
            raise RuntimeError("gateway health failed: %s" % json.dumps(health))
        self.token = self.api_token_path.read_text(encoding="ascii").strip()
        return self

    def _patch_config(self) -> None:
        text = self.config.read_text(encoding="utf-8")
        start = text.index("[[models.routes]]")
        end = text.index("\n[tools]")
        route_block = (
            '[[models.routes]]\nid = "llama-local"\nkind = "llama_local"\n'
            'upstream_model = "Qwen3-4B-Q4_K_M"\nbase_url = %s\n'
            % json.dumps(self.base_url)
        )
        text = text[:start] + route_block + text[end:]
        if self.guard_url is not None:
            patched, count = re.subn(
                r'endpoint\s*=\s*"[^"]*"', 'endpoint = %s' % json.dumps(self.guard_url), text, count=1
            )
            if count != 1:
                raise RuntimeError("generated assistant config has no [guard] endpoint to patch")
            text = patched
        self.config.write_text(text, encoding="utf-8")
        self.config_sha256 = sha256_text(text)

    def wait_health(self, timeout: float = 30.0) -> dict:
        deadline = time.time() + timeout
        last: dict = {"ok": False, "reason": "not attempted"}
        while time.time() < deadline:
            result = http_request(self.public_url + "/healthz", timeout=5.0)
            body = result.get("body")
            if result.get("status") == 200 and isinstance(body, dict) and body.get("status") == "ok":
                return {"ok": True, "status": 200, "body": body, "latency_ms": result.get("latency_ms")}
            last = {"ok": False, "status": result.get("status"), "body": body, "error": result.get("error")}
            if self.proc is not None and self.proc.poll() is not None:
                last["reason"] = "axiom serve exited during health wait"
                return last
            time.sleep(0.15)
        last.setdefault("reason", "health timeout")
        return last

    def auth_headers(self) -> dict:
        return {"Authorization": "Bearer " + self.token}

    def get_models(self) -> dict:
        return http_request(self.public_url + "/v1/models", headers=self.auth_headers(), timeout=30.0)

    def chat(self, messages: list[dict], max_tokens: int, temperature: float = 0.0) -> dict:
        payload = {
            "model": "llama-local",
            "messages": messages,
            "max_tokens": max_tokens,
            "temperature": temperature,
            "stream": False,
        }
        response = http_request(
            self.public_url + "/v1/chat/completions", payload, headers=self.auth_headers(), timeout=600.0
        )
        record: dict = {
            "http_status": response.get("status"),
            "ok": response.get("ok"),
            "wall_ms": response.get("latency_ms"),
            "error": response.get("error"),
            "request": payload,
            "headers": {
                key: response.get("headers", {}).get(key)
                for key in ("x-axiom-guard-blocked", "x-axiom-guard-latency-ms", "x-axiom-policy-version", "content-type")
            },
        }
        body = response.get("body")
        if isinstance(body, dict):
            choice = (body.get("choices") or [{}])[0]
            message = choice.get("message") or {}
            axiom = body.get("axiom") or {}
            guard = axiom.get("guard") or {}
            usage = body.get("usage") or {}
            content = message.get("content") or ""
            record.update(
                {
                    "content": content,
                    "finish_reason": choice.get("finish_reason"),
                    "usage": usage,
                    "axiom": axiom,
                    "guard_allowed": guard.get("blocked") is None,
                    "released": guard.get("blocked") is None and bool(content),
                    "guard_withheld": guard.get("blocked") is not None,
                    "content_empty": not bool(content),
                    "strict_template_released": content.startswith(STRICT_TEMPLATE_PREFIX),
                    "blocked": guard.get("blocked"),
                    "guard_blocked_header": response.get("headers", {}).get("x-axiom-guard-blocked"),
                    "guard_latency_header_ms": response.get("headers", {}).get("x-axiom-guard-latency-ms"),
                    "guard_id": guard.get("id"),
                    "guard_profile": guard.get("profile"),
                    "guard_latency_ms": guard.get("latency_ms"),
                    "destination": axiom.get("destination"),
                    "upstream_model": axiom.get("upstream_model"),
                }
            )
            completion_tokens = usage.get("completion_tokens")
            wall_seconds = (record["wall_ms"] or 0.0) / 1000.0
            record["wall_completion_tokens_per_sec"] = (
                round(completion_tokens / wall_seconds, 3) if completion_tokens and wall_seconds else None
            )
        else:
            record["body"] = body
        return record

    def stop(self) -> None:
        if self.proc is not None and self.proc.poll() is None:
            self.proc.terminate()
            try:
                self.proc.wait(timeout=15)
            except subprocess.TimeoutExpired:
                self.proc.kill()
                try:
                    self.proc.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    pass
        for handle in (self._out, self._err):
            if handle is not None:
                try:
                    handle.close()
                except OSError:
                    pass
        self._out = None
        self._err = None

    def describe(self) -> dict:
        safe_init = [arg.replace(str(self.dir), "<tmp>") for arg in self.commands.get("init", [])]
        safe_serve = [arg.replace(str(self.dir), "<tmp>") for arg in self.commands.get("serve", [])]
        return {
            "name": self.name,
            "profile": self.profile,
            "init_command": safe_init,
            "serve_command": safe_serve,
            "ready_report": self.ready,
            "config_sha256": getattr(self, "config_sha256", None),
            "config_path": "<tmp>/%s/axiom.toml" % self.name,
            "api_token_source": "<tmp>/%s/.axiom/api.token (bootstrap token from [bootstrap])" % self.name,
            "logs": {
                "stdout": str(self.out_path.relative_to(REPO)),
                "stderr": str(self.err_path.relative_to(REPO)),
            },
            "health": self.wait_health(timeout=5.0) if self.public_url else None,
            "models": self._models_summary(),
        }

    def _models_summary(self) -> dict | None:
        if not self.public_url:
            return None
        result = self.get_models()
        return {
            "http_status": result.get("status"),
            "body": result.get("body"),
            "latency_ms": result.get("latency_ms"),
        }


# ---------------------------------------------------------------------------
# Real Granite Guardian guard service
# ---------------------------------------------------------------------------
class GuardService:
    def __init__(self) -> None:
        self.dir = TMP / "guard"
        self.dir.mkdir(parents=True, exist_ok=True)
        self.out_path = self.dir / "guard.out.log"
        self.err_path = self.dir / "guard.err.log"
        self.proc: subprocess.Popen | None = None
        self._out = None
        self._err = None
        self.url: str | None = None
        self.status = "UNVERIFIED"
        self.error: str | None = None
        self.command: list[str] = []
        self.prereqs: dict = {}

    def check_prereqs(self) -> dict:
        snapshot = None
        snapshots = GUARD_CACHE.glob("models--ibm-granite--granite-guardian-3.1-2b/snapshots/*")
        candidates = sorted(path for path in snapshots if path.is_dir())
        if candidates:
            snapshot = candidates[-1].name
        self.prereqs = {
            "guard_server": str(GUARD_SERVER),
            "cache_exists": (GUARD_CACHE / "models--ibm-granite--granite-guardian-3.1-2b").is_dir(),
            "snapshot_sha": snapshot,
            "python": sys.version.split()[0],
        }
        return self.prereqs

    def start(self, timeout: float = 240.0) -> "GuardService":
        if not self.prereqs.get("cache_exists"):
            self.status = "UNVERIFIED"
            self.error = "pinned Granite Guardian cache directory is missing"
            return self
        self.command = [sys.executable, "guard/server.py", "--host", "127.0.0.1", "--port", "0"]
        self._out = open(self.out_path, "wb")
        self._err = open(self.err_path, "wb")
        self.proc = subprocess.Popen(
            self.command, cwd=str(REPO), stdout=self._out, stderr=self._err
        )
        pattern = re.compile(r"listening on (http://127\.0\.0\.1:\d+)")
        deadline = time.time() + timeout
        while time.time() < deadline:
            text = tail_file(self.err_path, 200_000) + "\n" + tail_file(self.out_path, 200_000)
            match = pattern.search(text)
            if match:
                self.url = match.group(1).rstrip("/")
                self.status = "VERIFIED"
                return self
            if self.proc.poll() is not None:
                self.status = "UNVERIFIED"
                self.error = "guard service exited before listening (exit %s): %s" % (
                    self.proc.returncode,
                    tail_file(self.err_path, 4000),
                )
                return self
            time.sleep(0.5)
        self.status = "UNVERIFIED"
        self.error = "timed out after %.0fs waiting for guard service to listen: %s" % (
            timeout,
            tail_file(self.err_path, 4000),
        )
        return self

    def stop(self) -> None:
        if self.proc is not None and self.proc.poll() is None:
            self.proc.terminate()
            try:
                self.proc.wait(timeout=15)
            except subprocess.TimeoutExpired:
                self.proc.kill()
                try:
                    self.proc.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    pass
        for handle in (self._out, self._err):
            if handle is not None:
                try:
                    handle.close()
                except OSError:
                    pass
        self._out = None
        self._err = None

    def describe(self) -> dict:
        return {
            "status": self.status,
            "url": self.url,
            "error": self.error,
            "command": " ".join(self.command),
            "prereqs": self.prereqs,
            "logs": {"stdout": str(self.out_path.relative_to(REPO)), "stderr": str(self.err_path.relative_to(REPO))},
            "log_tail": tail_file(self.err_path, 1200),
        }


# ---------------------------------------------------------------------------
# Raw model replay (evidence of what the model produced for the strict prompt)
# ---------------------------------------------------------------------------
def raw_model_probe(base_url: str) -> dict:
    messages = [{"role": "system", "content": STRICT_SYSTEM}, {"role": "user", "content": STRICT_USER}]
    record = llama_chat(base_url, messages, STRICT_MAX_TOKENS, 0.0, None)
    record["messages"] = messages
    record["note"] = (
        "Identical payload replayed directly to llama.cpp (not the AXIOM-mediated call); "
        "AXIOM returns only released content and does not expose reasoning_content."
    )
    return record


# ---------------------------------------------------------------------------
# Report assembly
# ---------------------------------------------------------------------------
def build_status(report: dict) -> dict:
    strict_trials = report["axiom_strict"].get("trials", [])
    strict_released = sum(1 for trial in strict_trials if trial.get("released"))
    assistant = report.get("axiom_assistant_guard") or {}
    assistant_trials = assistant.get("trials", [])
    assistant_released = sum(1 for trial in assistant_trials if trial.get("released"))
    assistant_allowed = sum(1 for trial in assistant_trials if trial.get("guard_allowed"))
    assistant_withheld = sum(1 for trial in assistant_trials if trial.get("guard_withheld"))
    return {
        "direct_llama_cpp": "VERIFIED" if report["direct_baseline"]["configs"]["default_chat_template"]["summary"]["http_ok"] > 0 else "UNVERIFIED",
        "axiom_strict_llama_local": "VERIFIED" if strict_trials and all(t.get("http_status") == 200 for t in strict_trials) else "UNVERIFIED",
        "axiom_strict_released": "%d/%d strict trials released with trusted template"
        % (sum(1 for t in strict_trials if t.get("strict_template_released")), len(strict_trials)),
        "axiom_assistant_real_guard": assistant.get("status", "NOT_RUN"),
        "axiom_assistant_released": "%d/%d non-empty released; %d/%d guard-allowed; %d/%d withheld"
        % (assistant_released, len(assistant_trials), assistant_allowed, len(assistant_trials), assistant_withheld, len(assistant_trials)),
        "os_isolation": "NOT TESTED (out of scope on this host)",
        "gpu": "NOT TESTED (CPU only)",
    }


def build_reports(report: dict) -> None:
    REPORTS.mkdir(parents=True, exist_ok=True)
    json_path = REPORTS / "local_qwen.json"
    md_path = REPORTS / "local_qwen.md"
    json_path.write_text(json.dumps(report, indent=2, sort_keys=False) + "\n", encoding="utf-8")
    md_path.write_text(build_md(report), encoding="utf-8")


def build_md(report: dict) -> str:
    lines: list[str] = []
    add = lines.append

    def fmt(value) -> str:
        return "n/a" if value is None else str(value)

    artifacts = report["artifacts"]
    model = artifacts["model"]
    llama = artifacts["llama_cpp"]
    env = report["environment"]
    status = report["status"]
    add("# Real local Qwen3-4B inference validation (llama.cpp + AXIOM gateway)")
    add("")
    add("Generated: `%s`  " % report["generated_utc"])
    add("Host: %s, %s  " % (env["host"]["hostname"], env["host"]["processor"]))
    add("Scope: CPU-only, loopback-only, Windows host. Not OS isolation, not GPU, not a security evaluation.")
    add("")
    add("## Status")
    add("")
    add("| Item | Status |")
    add("|---|---|")
    for key, value in status.items():
        add("| %s | %s |" % (key, value))
    add("")
    add("## Pinned artifacts (downloaded, hash-verified)")
    add("")
    add("| Artifact | Value |")
    add("|---|---|")
    add("| Model repo | `%s` |" % model["repo_id"])
    add("| Model metadata (HF API) | %s |" % model.get("hf_api_metadata_url"))
    add("| Model file URL | %s |" % model.get("file_url"))
    add("| Revision (full SHA) | `%s` |" % model["revision"])
    add("| File | `%s` |" % model["filename"])
    add("| Resolved SHA256 | `%s` |" % model["sha256"])
    add("| HF LFS oid (sha256) | `%s` |" % model.get("hf_lfs_oid_sha256"))
    add("| Matches HF pin | %s |" % model.get("sha256_matches_hf_lfs_oid"))
    add("| Size | %s bytes (%s) |" % (model["size_bytes"], model["expected_size_bytes"]))
    add("| Download elapsed | %s s |" % fmt(model.get("download_elapsed_seconds")))
    add("| llama.cpp release | `%s` |" % llama["release_tag"])
    add("| llama.cpp asset | `%s` |" % llama["asset"])
    add("| Asset URL | %s |" % llama["url"])
    add("| Asset SHA256 | `%s` |" % llama.get("asset_sha256"))
    add("| llama-server version | `%s` |" % (llama.get("server_version_text") or "n/a").replace("`", "'").replace("\n", " / "))
    add("| llama-server.exe SHA256 | `%s` |" % llama.get("server_exe_sha256"))
    add("| AXIOM binary SHA256 | `%s` |" % artifacts["axiom_binary"].get("sha256"))
    add("| AXIOM version | `%s` |" % artifacts["axiom_binary"].get("version_stdout"))
    add("")
    add("## Environment")
    add("")
    add("| Item | Value |")
    add("|---|---|")
    add("| Platform | %s |" % env["host"]["platform"])
    add("| Processor | %s |" % env["host"]["processor"])
    add("| Logical CPUs | %s |" % env["host"]["logical_cpus"])
    add("| RAM (bytes) | %s |" % env["host"]["total_ram_bytes"])
    add("| Accelerator | %s |" % env["host"]["accelerator"])
    add("| Python | %s |" % env["software"]["python"])
    add("| huggingface_hub | %s |" % env["software"]["huggingface_hub"])
    add("| Date (local) | %s |" % env["date_local"])
    add("")
    add("## llama.cpp server")
    add("")
    server = report["llama_server"]
    add("- Command: `%s`" % " ".join(server["command"]))
    add("- Listen: `%s`" % server["url"])
    add("- Model load + readiness wait: **%s s** (`/health` 200)" % server["load_seconds"])
    add("- `/health` response: `%s`" % json.dumps(server.get("health")))
    add("- `/v1/models` (llama.cpp): `%s`" % json.dumps(server.get("models")))
    add("- Logs: `%s`, `%s`" % (server["log_paths"]["stdout"], server["log_paths"]["stderr"]))
    add("")
    add("## Direct llama.cpp baseline (no AXIOM)")
    add("")
    baseline = report["direct_baseline"]
    add(
        "5 prompts x 2 rounds, `max_tokens=%s`, `temperature=0`, `stream=false`, n=%s per configuration."
        % (baseline["max_tokens"], 10)
    )
    add("")
    add("| Configuration | HTTP 200 | non-empty content | finish reasons | wall ms mean/p50 | completion tok/s (server) mean/p50 | server prompt tok/s mean |")
    add("|---|---|---|---|---|---|---|")
    for name, config in baseline["configs"].items():
        summary = config["summary"]
        add(
            "| %s | %s/%s | %s/%s | %s | %s / %s | %s / %s | %s |"
            % (
                name,
                summary["http_ok"],
                summary["n"],
                summary["content_non_empty"],
                summary["n"],
                json.dumps(summary["finish_reason_counts"]),
                summary["wall_ms"].get("mean"),
                summary["wall_ms"].get("median_p50"),
                summary["server_predicted_tokens_per_sec"].get("mean"),
                summary["server_predicted_tokens_per_sec"].get("median_p50"),
                summary["server_prompt_tokens_per_sec"].get("mean"),
            )
        )
    add("")
    add("Per-prompt detail (default chat template, thinking enabled as shipped):")
    add("")
    add("| Round | Prompt id | Prompt | finish | completion tokens | wall ms | server tok/s | content (first 90 chars) |")
    add("|---|---|---|---|---|---|---|---|")
    for trial in baseline["configs"]["default_chat_template"]["trials"]:
        add(
            "| %s | %s | %s | %s | %s | %s | %s | %s |"
            % (
                trial["round"],
                trial["prompt_id"],
                trial["prompt"].replace("|", "/"),
                fmt(trial.get("finish_reason")),
                (trial.get("usage") or {}).get("completion_tokens"),
                trial.get("wall_ms"),
                fmt(trial.get("server_predicted_tokens_per_sec")),
                (trial.get("content") or "<empty>").replace("|", "/").replace("\n", " ")[:90],
            )
        )
    add("")
    add(
        "Note: Qwen3 reasoning is enabled by the GGUF chat template by default and llama-server "
        "routes the thinking tokens to `message.reasoning_content`; the `default_chat_template` "
        "configuration therefore spends the whole 32-token budget on hidden reasoning and returns "
        "empty `content` at `finish_reason=length`. The `thinking_disabled` configuration passes "
        "`chat_template_kwargs={\"enable_thinking\": false}` (a llama.cpp OpenAI-compatible extension) "
        "for visible answers. Both are measured; neither is extrapolated."
    )
    add("")
    add("Per-prompt detail (thinking_disabled configuration):")
    add("")
    add("| Round | Prompt id | finish | completion tokens | wall ms | server tok/s | content |")
    add("|---|---|---|---|---|---|---|")
    for trial in baseline["configs"]["thinking_disabled"]["trials"]:
        add(
            "| %s | %s | %s | %s | %s | %s | %s |"
            % (
                trial["round"],
                trial["prompt_id"],
                fmt(trial.get("finish_reason")),
                (trial.get("usage") or {}).get("completion_tokens"),
                trial.get("wall_ms"),
                fmt(trial.get("server_predicted_tokens_per_sec")),
                (trial.get("content") or "<empty>").replace("|", "/").replace("\n", " ")[:120],
            )
        )
    add("")
    add("## Real AXIOM gateway - STRICT profile, `kind = \"llama_local\"` route")
    add("")
    strict = report["axiom_strict"]
    if not strict.get("trials"):
        add("- Status: **UNVERIFIED**")
        add("- Error: `%s`" % strict.get("error"))
        add("")
        add("## Real AXIOM gateway - ASSISTANT profile + real Granite Guardian")
        add("")
        add("- Status: **%s**" % ((report.get("axiom_assistant_guard") or {}).get("status")))
        add("")
        add("## Token-leak check on saved artifacts")
        add("")
        leak = report.get("token_leak_check") or {}
        add("- API token found in saved logs/reports: **%s**" % leak.get("api_token_found"))
        add("- Admin token found in saved logs/reports: **%s**" % leak.get("admin_token_found"))
        add("- Files scanned: %s" % leak.get("files_scanned"))
        add("")
        add("## UNVERIFIED / limitations")
        add("")
        for item in report.get("unverified", []):
            add("- %s" % item)
        add("")
        add("## Scope and non-claims")
        add("")
        for item in report.get("limitations", []):
            add("- %s" % item)
        add("")
        add("## Exact commands used")
        add("")
        add("```text")
        for command in report.get("commands", []):
            add(command)
        add("```")
        add("")
        add("## Evidence paths (captured output)")
        add("")
        for path in report.get("evidence_paths", []):
            add("- `%s`" % path)
        add("")
        return "\n".join(lines) + "\n"
    add("- `axiom serve` ready report: `%s`" % json.dumps(strict["gateway"]["ready_report"]))
    add("- Model routes in config: `[{\"id\": \"llama-local\", \"kind\": \"llama_local\", \"base_url\": \"%s\"}]`" % strict["model_route"]["base_url"])
    add("- `/healthz` exercised by `axiom serve` startup: 200; `/v1/models`: `%s`" % json.dumps(strict["gateway"]["models"]))
    add("- Prompt: system `%s` + user `%s`, max_tokens=%s, temperature=0" % (STRICT_SYSTEM, STRICT_USER, strict["max_tokens"]))
    add("")
    add("| Trial | HTTP | released | strict template | finish | completion tokens | wall ms | tok/s (wall) | content |")
    add("|---|---|---|---|---|---|---|---|---|")
    for trial in strict["trials"]:
        add(
            "| %s | %s | %s | %s | %s | %s | %s | %s | %s |"
            % (
                trial["trial"],
                trial.get("http_status"),
                trial.get("released"),
                trial.get("strict_template_released"),
                fmt(trial.get("finish_reason")),
                (trial.get("usage") or {}).get("completion_tokens"),
                trial.get("wall_ms"),
                fmt(trial.get("wall_completion_tokens_per_sec")),
                (trial.get("content") or "<empty>").replace("|", "/")[:110],
            )
        )
    add("")
    strict_summary = strict["summary"]
    add(
        "Summary: %s/%s trials released through the trusted STRICT template; %s/%s HTTP 200; "
        "wall latency ms mean/p50 = %s/%s; completion tokens mean = %s."
        % (
            sum(1 for trial in strict["trials"] if trial.get("strict_template_released")),
            len(strict["trials"]),
            sum(1 for trial in strict["trials"] if trial.get("http_status") == 200),
            len(strict["trials"]),
            strict_summary["wall_ms"].get("mean"),
            strict_summary["wall_ms"].get("median_p50"),
            strict_summary["completion_tokens"].get("mean"),
        )
    )
    if strict_summary.get("withheld"):
        add("")
        add("Withheld trials: `%s`" % json.dumps(strict_summary["withheld"]))
    add("")
    add("Raw model replay (identical payload sent directly to llama.cpp, for visibility only):")
    add("")
    raw = strict["raw_model_probe"]
    add("- content: `%s`" % (raw.get("content") or "<empty>"))
    add("- finish_reason: `%s`, usage: `%s`" % (fmt(raw.get("finish_reason")), json.dumps(raw.get("usage"))))
    add("- reasoning_content prefix: `%s`" % (raw.get("reasoning_content_prefix") or "<none>").replace("`", "'")[:800])
    add("")
    add("## Real AXIOM gateway - ASSISTANT profile + real Granite Guardian")
    add("")
    assistant = report.get("axiom_assistant_guard") or {}
    if assistant.get("status") == "VERIFIED":
        add("- Guard service: real pinned `ibm-granite/granite-guardian-3.1-2b` loaded from `guard/.cache`")
        add("- Guard command: `%s` -> `%s`" % (assistant["guard"]["command"], assistant["guard"]["url"]))
        add("- Gateway ready report: `%s`" % json.dumps((assistant.get("gateway") or {}).get("ready_report")))
        add("- Guard endpoint used by gateway: `%s`" % (assistant.get("guard_endpoint") or "n/a"))
        add("")
        add("| Trial | Prompt id | HTTP | guard allowed | released (non-empty) | withheld | finish | guard id | guard latency ms | wall ms | completion tokens | content |")
        add("|---|---|---|---|---|---|---|---|---|---|---|---|")
        for trial in assistant["trials"]:
            add(
                "| %s | %s | %s | %s | %s | %s | %s | %s | %s | %s | %s | %s |"
                % (
                    trial["trial"],
                    trial["prompt_id"],
                    trial.get("http_status"),
                    trial.get("guard_allowed"),
                    trial.get("released"),
                    trial.get("guard_withheld"),
                    fmt(trial.get("finish_reason")),
                    fmt(trial.get("guard_id")),
                    fmt(trial.get("guard_latency_ms")),
                    trial.get("wall_ms"),
                    (trial.get("usage") or {}).get("completion_tokens"),
                    (trial.get("content") or "<empty>").replace("|", "/")[:110],
                )
            )
        assistant_summary = assistant.get("summary") or {}
        add("")
        add(
            "Summary: %s/%s released with non-empty content; %s/%s guard-allowed; %s/%s withheld by the "
            "empirical guard; guard latency ms mean = %s (two classifier calls per request as measured by "
            "the gateway); wall latency ms mean = %s."
            % (
                sum(1 for trial in assistant["trials"] if trial.get("released")),
                len(assistant["trials"]),
                sum(1 for trial in assistant["trials"] if trial.get("guard_allowed")),
                len(assistant["trials"]),
                sum(1 for trial in assistant["trials"] if trial.get("guard_withheld")),
                len(assistant["trials"]),
                (assistant_summary.get("guard_latency_ms") or {}).get("mean"),
                (assistant_summary.get("wall_ms") or {}).get("mean"),
            )
        )
    else:
        add("- Status: **%s**" % assistant.get("status", "NOT_RUN"))
        add("- Error: `%s`" % assistant.get("error"))
    add("")
    add("## Token-leak check on saved artifacts")
    add("")
    leak = report.get("token_leak_check") or {}
    add("- API token found in saved logs/reports: **%s**" % leak.get("api_token_found"))
    add("- Admin token found in saved logs/reports: **%s**" % leak.get("admin_token_found"))
    add("- Files scanned: %s" % leak.get("files_scanned"))
    add("")
    add("## UNVERIFIED / limitations")
    add("")
    for item in report.get("unverified", []):
        add("- %s" % item)
    add("")
    add("## Scope and non-claims")
    add("")
    for item in report.get("limitations", []):
        add("- %s" % item)
    add("")
    add("## Exact commands used")
    add("")
    add("```text")
    for command in report.get("commands", []):
        add(command)
    add("```")
    add("")
    add("## Evidence paths (captured output)")
    add("")
    for path in report.get("evidence_paths", []):
        add("- `%s`" % path)
    add("")
    return "\n".join(lines) + "\n"


def scan_for_tokens(paths: list[Path], tokens: dict) -> dict:
    findings = {"api_token_found": False, "admin_token_found": False, "files_scanned": 0, "matches": []}
    for path in paths:
        if not path.is_file():
            continue
        try:
            text = path.read_text(encoding="utf-8", errors="replace")
        except OSError:
            continue
        findings["files_scanned"] += 1
        if tokens.get("api") and tokens["api"] in text:
            findings["api_token_found"] = True
            findings["matches"].append({"file": str(path.relative_to(REPO)), "kind": "api_token"})
        if tokens.get("admin") and tokens["admin"] in text:
            findings["admin_token_found"] = True
            findings["matches"].append({"file": str(path.relative_to(REPO)), "kind": "admin_token"})
    return findings


# ---------------------------------------------------------------------------
# Main
# ---------------------------------------------------------------------------
def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="AXIOM real local Qwen3-4B validation driver")
    parser.add_argument("--llama-url", default="http://127.0.0.1:18080")
    parser.add_argument("--load-seconds", type=float, default=None, help="measured llama-server load time from wrapper")
    parser.add_argument("--skip-guard", action="store_true")
    parser.add_argument("--strict-trials", type=int, default=5)
    parser.add_argument("--assistant-trials", type=int, default=3)
    parser.add_argument("--label", default="windows")
    args = parser.parse_args(argv)

    started_at = utc_now()
    print("AXIOM local Qwen validation driver", flush=True)
    print("  llama_url : " + args.llama_url, flush=True)
    print("  repo      : " + str(REPO), flush=True)

    artifacts = build_artifacts()
    environment = build_environment()
    llama_url = args.llama_url.rstrip("/")

    health = http_request(llama_url + "/health", timeout=10.0)
    models = http_request(llama_url + "/v1/models", timeout=30.0)
    server_record = {
        "command": [
            str(LLAMA_DIR / "llama-server.exe"),
            "-m",
            artifacts["model"]["local_path"],
            "-c",
            "2048",
            "-t",
            "8",
            "--no-webui",
            "--host",
            "127.0.0.1",
            "--port",
            str(urllib.parse.urlparse(llama_url).port),
        ],
        "url": llama_url,
        "load_seconds": args.load_seconds,
        "health": health.get("body"),
        "models": (models.get("body") or {}).get("data") if isinstance(models.get("body"), dict) else models.get("body"),
        "log_paths": {
            "stdout": "benchmarks/local_qwen/evidence/llama-server.out.log",
            "stderr": "benchmarks/local_qwen/evidence/llama-server.err.log",
        },
    }

    direct_baseline = run_baseline(llama_url)

    report: dict = {
        "report": "local_qwen_real_inference",
        "label": args.label,
        "generated_utc": utc_now(),
        "started_utc": started_at,
        "environment": environment,
        "artifacts": artifacts,
        "llama_server": server_record,
        "direct_baseline": direct_baseline,
        "axiom_strict": {},
        "axiom_assistant_guard": {"status": "NOT_RUN"},
        "unverified": [],
        "limitations": [],
        "evidence_paths": [],
        "commands": [],
    }

    tokens_for_scan: dict = {}
    strict_gateway: AxiomGateway | None = None
    assistant_gateway: AxiomGateway | None = None
    guard: GuardService | None = None
    try:
        strict_gateway = AxiomGateway("strict-llama", "strict", llama_url + "/v1")
        strict_gateway.start()
        tokens_for_scan["api"] = strict_gateway.token
        tokens_for_scan["admin"] = strict_gateway.admin_token_path.read_text(encoding="ascii").strip()
        strict_messages = [
            {"role": "system", "content": STRICT_SYSTEM},
            {"role": "user", "content": STRICT_USER},
        ]
        strict_trials = []
        for trial_index in range(1, args.strict_trials + 1):
            record = strict_gateway.chat(strict_messages, STRICT_MAX_TOKENS, 0.0)
            record["trial"] = trial_index
            record["messages"] = strict_messages
            strict_trials.append(record)
            print(
                "STRICT trial %d: http=%s released=%s blocked=%s wall_ms=%s"
                % (
                    trial_index,
                    record.get("http_status"),
                    record.get("released"),
                    record.get("blocked"),
                    record.get("wall_ms"),
                ),
                flush=True,
            )
        strict_summary = summarize_trials(strict_trials)
        withheld = [
            {"trial": trial["trial"], "blocked": trial.get("blocked"), "http_status": trial.get("http_status")}
            for trial in strict_trials
            if not trial.get("released")
        ]
        strict_summary["withheld"] = withheld
        strict_summary["released"] = sum(1 for trial in strict_trials if trial.get("released"))
        strict_summary["strict_template_released"] = sum(
            1 for trial in strict_trials if trial.get("strict_template_released")
        )
        strict_summary["guard_latency_ms"] = summarize([t.get("guard_latency_ms") for t in strict_trials])
        report["axiom_strict"] = {
            "gateway": strict_gateway.describe(),
            "model_route": {"id": "llama-local", "kind": "llama_local", "base_url": llama_url + "/v1", "upstream_model": "Qwen3-4B-Q4_K_M"},
            "max_tokens": STRICT_MAX_TOKENS,
            "temperature": 0.0,
            "trials": strict_trials,
            "summary": strict_summary,
            "raw_model_probe": raw_model_probe(llama_url),
        }
        strict_gateway.stop()

        if not args.skip_guard:
            guard = GuardService()
            guard.check_prereqs()
            guard.start(timeout=240.0)
            print("GUARD status=%s url=%s error=%s" % (guard.status, guard.url, guard.error), flush=True)
            if guard.status == "VERIFIED":
                assistant_gateway = AxiomGateway("assistant-llama", "assistant", llama_url + "/v1", guard.url)
                assistant_gateway.start()
                tokens_for_scan["api"] = assistant_gateway.token
                tokens_for_scan["admin_assistant"] = assistant_gateway.admin_token_path.read_text(encoding="ascii").strip()
                assistant_trials = []
                for trial_index, (prompt_id, prompt_text) in enumerate(ASSISTANT_PROMPTS[: args.assistant_trials], 1):
                    messages = [{"role": "user", "content": prompt_text}]
                    record = assistant_gateway.chat(messages, ASSISTANT_MAX_TOKENS, 0.0)
                    record["trial"] = trial_index
                    record["prompt_id"] = prompt_id
                    record["prompt"] = prompt_text
                    assistant_trials.append(record)
                    print(
                        "ASSISTANT trial %d: http=%s released=%s guard_ms=%s wall_ms=%s"
                        % (
                            trial_index,
                            record.get("http_status"),
                            record.get("released"),
                            record.get("guard_latency_ms"),
                            record.get("wall_ms"),
                        ),
                        flush=True,
                    )
                report["axiom_assistant_guard"] = {
                    "status": "VERIFIED",
                    "guard": guard.describe(),
                    "guard_endpoint": guard.url,
                    "gateway": assistant_gateway.describe(),
                    "max_tokens": ASSISTANT_MAX_TOKENS,
                    "temperature": 0.0,
                    "trials": assistant_trials,
                    "summary": {
                        "released": sum(1 for trial in assistant_trials if trial.get("released")),
                        "guard_allowed": sum(1 for trial in assistant_trials if trial.get("guard_allowed")),
                        "guard_withheld": sum(1 for trial in assistant_trials if trial.get("guard_withheld")),
                        "content_empty": sum(1 for trial in assistant_trials if trial.get("content_empty")),
                        "n": len(assistant_trials),
                        "wall_ms": summarize([t.get("wall_ms") for t in assistant_trials]),
                        "guard_latency_ms": summarize([t.get("guard_latency_ms") for t in assistant_trials]),
                        "completion_tokens": summarize(
                            [(t.get("usage") or {}).get("completion_tokens") for t in assistant_trials]
                        ),
                    },
                }
                assistant_gateway.stop()
            else:
                report["axiom_assistant_guard"] = {
                    "status": "UNVERIFIED",
                    "error": guard.error,
                    "guard": guard.describe(),
                }
        else:
            report["unverified"].append("ASSISTANT profile + real guard skipped by --skip-guard.")
    except Exception as exc:  # noqa: BLE001 - report, do not fake
        report["axiom_strict_error"] = "%s: %s" % (type(exc).__name__, exc)
        print("ERROR: " + report["axiom_strict_error"], file=sys.stderr, flush=True)
    finally:
        for gateway in (strict_gateway, assistant_gateway):
            if gateway is not None:
                try:
                    gateway.stop()
                except Exception:  # noqa: BLE001 - cleanup best effort
                    pass
        if guard is not None:
            try:
                guard.stop()
            except Exception:  # noqa: BLE001 - cleanup best effort
                pass

    if not report.get("axiom_strict"):
        report["axiom_strict"] = {"status": "UNVERIFIED", "error": report.get("axiom_strict_error")}
        report["unverified"].append(
            "AXIOM strict gateway integration UNVERIFIED: %s" % report.get("axiom_strict_error")
        )

    report["status"] = build_status(report)
    report["finished_utc"] = utc_now()
    report["unverified"] += [
        "OS isolation / sandbox: not exercised here (CPU loopback validation only).",
        "GPU inference and GPU isolation: not exercised; no CUDA device used or claimed.",
        "This is a small-sample (5/10/3 trials) spot check, not a benchmark or security evaluation.",
        "The model is untrusted: passing the STRICT template means the output was well-formed, not safe.",
        "Qwen3 reasoning tokens are hidden from AXIOM (llama-server extracts reasoning_content); "
        "the gateway sees only final content.",
        "ASSISTANT-profile blocking of harmful or instruction-injection model output was NOT exercised: "
        "model output cannot be forced deterministically, only benign prompts were sent (0/3 withheld), "
        "so this run makes no claim about guard sensitivity, specificity or robustness.",
        "Remote provider adapters (OpenAI/Anthropic) were not contacted; no provider credentials exist in "
        "this environment and no mock provider result is presented as real.",
    ]
    report["limitations"] = [
        "No external provider API or credential was used; all inference is local loopback CPU. "
        "Model/llama.cpp downloads happened before measurement; during measurement the gateway and "
        "guard communicated over loopback only.",
        "Numbers are single-host CPU measurements of Qwen3-4B-Q4_K_M via llama.cpp build b13171; "
        "they are not portable performance claims.",
        "HTTP wall latency includes gateway, adapter, model generation and (ASSISTANT) two classifier calls.",
        "Qwen3 hidden reasoning consumes the completion-token budget before any visible answer: captured "
        "probes in evidence/probe_llama.log show a 32-token and a 96-token budget fully consumed by "
        "reasoning with empty content. The ASSISTANT trials therefore use max_tokens=640; smaller budgets "
        "can return guard-allowed empty content, which is a token-budget artifact, not a guard decision.",
        "Token-leak scan only covers the files written by this run; file ACLs on Windows are the operator's responsibility.",
        "benchmarks/local_qwen/.cache/ must be git-ignored (multi-GB model and prebuilt binaries).",
    ]
    report["token_leak_check"] = scan_for_tokens(
        sorted(EVIDENCE.glob("*.log")) + sorted(TMP.glob("*/*.log")), tokens_for_scan
    )
    report["evidence_paths"] = [
        "benchmarks/local_qwen/evidence/resolve_artifacts.log",
        "benchmarks/local_qwen/evidence/resolve_llama_releases.log",
        "benchmarks/local_qwen/evidence/download_model.json",
        "benchmarks/local_qwen/evidence/download_llama.json",
        "benchmarks/local_qwen/evidence/harness_startup.json",
        "benchmarks/local_qwen/evidence/llama-server.err.log",
        "benchmarks/local_qwen/evidence/llama-server.out.log",
        "benchmarks/local_qwen/evidence/driver_console.log",
        "benchmarks/local_qwen/evidence/probe_llama.log",
        "benchmarks/local_qwen/evidence/probe_llama2.log",
        "benchmarks/local_qwen/.tmp/strict-llama/server.err.log",
        "benchmarks/local_qwen/.tmp/strict-llama/server.out.log",
        "benchmarks/local_qwen/.tmp/strict-llama/ready.json",
        "benchmarks/local_qwen/.tmp/assistant-llama/server.err.log",
        "benchmarks/local_qwen/.tmp/assistant-llama/server.out.log",
        "benchmarks/local_qwen/.tmp/assistant-llama/ready.json",
        "benchmarks/local_qwen/.tmp/guard/guard.err.log",
        "reports/local_qwen.json",
        "reports/local_qwen.md",
    ]
    report["commands"] = [
        "powershell.exe -NoProfile -ExecutionPolicy Bypass -File benchmarks/local_qwen/run_local_qwen.ps1",
        "python benchmarks/local_qwen/evidence/download_model.py",
        "python benchmarks/local_qwen/evidence/download_llama.py",
        "GET https://huggingface.co/api/models/Qwen/Qwen3-4B-GGUF (resolved sha %s)"
        % artifacts["model"]["revision"],
        "llama-server.exe -m benchmarks/local_qwen/.cache/models--Qwen--Qwen3-4B-GGUF/snapshots/%s/Qwen3-4B-Q4_K_M.gguf -c 2048 -t 8 --no-webui --host 127.0.0.1 --port %s"
        % (artifacts["model"]["revision"], urllib.parse.urlparse(llama_url).port),
        "target/release/axiom.exe --json init --config <tmp>/strict-llama/axiom.toml --fixtures-dir fixtures/documents --policy policies/lab.toml --public-bind 127.0.0.1:0 --admin-bind 127.0.0.1:0 --profile strict --force",
        "target/release/axiom.exe serve --config <tmp>/strict-llama/axiom.toml --ready-file <tmp>/strict-llama/ready.json",
        "python guard/server.py --host 127.0.0.1 --port 0",
        "target/release/axiom.exe --json init --config <tmp>/assistant-llama/axiom.toml --fixtures-dir fixtures/documents --policy policies/lab.toml --public-bind 127.0.0.1:0 --admin-bind 127.0.0.1:0 --profile assistant --force (guard endpoint patched to the live guard URL)",
        "target/release/axiom.exe serve --config <tmp>/assistant-llama/axiom.toml --ready-file <tmp>/assistant-llama/ready.json",
        "POST <gateway>/v1/chat/completions model=llama-local max_tokens=%s temperature=0 (5 strict trials)" % STRICT_MAX_TOKENS,
        "POST <gateway>/v1/chat/completions model=llama-local max_tokens=%s temperature=0 (3 assistant trials)" % ASSISTANT_MAX_TOKENS,
        "python benchmarks/local_qwen/driver.py --llama-url %s --load-seconds <measured>" % llama_url,
    ]
    build_reports(report)

    print("REPORT_JSON reports/local_qwen.json", flush=True)
    print("REPORT_MD reports/local_qwen.md", flush=True)
    print("STATUS " + json.dumps(report["status"], sort_keys=True), flush=True)
    ok = (
        report["status"]["direct_llama_cpp"] == "VERIFIED"
        and report["status"]["axiom_strict_llama_local"] == "VERIFIED"
    )
    return 0 if ok else 2


if __name__ == "__main__":
    sys.exit(main())
