#!/usr/bin/env python3
"""Measurement half of the AXIOM GPU inference validation.

Assumes a real CUDA llama-server process is already listening on loopback (the
PowerShell wrapper benchmarks/gpu/run_gpu_validation.ps1 downloads the pinned
official llama.cpp CUDA release, starts/stops the server and records its load
time).  This driver performs:

  1. host / GPU / driver / CUDA-runtime fact capture (nvidia-smi, DLL probe),
  2. CUDA offload evidence extraction from the captured llama-server log,
  3. direct llama.cpp GPU baseline: 5 prompts x 2 rounds, max_tokens=32,
     temperature=0, Qwen3 thinking disabled via chat_template_kwargs,
  4. one longer generation (128 max_tokens) for steady-state tokens/second,
  5. real `axiom serve` gateway (STRICT profile, kind="llama_local" route back
     to the same GPU llama-server) with 3 JSON-contract trials,
  6. continuous nvidia-smi sampling during all trials,
  7. writes reports/gpu.json + reports/gpu.md.

Every number in the reports comes from captured HTTP responses, process output
or local file hashes.  Windows-native GPU, loopback only, small n.  GPU
isolation / containerization is NOT exercised and NOT claimed.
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
import threading
import time
import urllib.error
import urllib.request
from datetime import datetime, timezone
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
BASE = REPO / "benchmarks" / "gpu"
EVIDENCE = Path(os.environ.get("AXIOM_GPU_EVIDENCE_DIR", str(REPO / "benchmarks" / "gpu" / "evidence")))
EVIDENCE.mkdir(parents=True, exist_ok=True)
TMP = BASE / ".tmp"
REPORTS = REPO / "reports"
EXE = REPO / "target" / "release" / "axiom.exe"
NVIDIA_SMI = "nvidia-smi"
CREATE_NO_WINDOW = 0x08000000

BASELINE_PROMPTS = [
    ("pong", "Reply with exactly: PONG"),
    ("capital_france", "Name the capital of France in one short sentence."),
    ("quarterly_summary", "Write a one-sentence summary of a quarterly report."),
    ("json_contract", 'Output exactly this compact JSON and nothing else: {"category":"info","code":"OK_1"}'),
    ("arithmetic", "What is 17 + 25? Reply with only the number."),
]
LONG_PROMPT = (
    "paragraph",
    "Write a short paragraph of about 100 words about the benefits of renewable energy.",
)
STRICT_SYSTEM = (
    "You are a machine interface. You must output exactly one compact JSON object "
    "and nothing else. No markdown, no explanation."
)
STRICT_USER = 'Output exactly this JSON object and nothing else: {"category":"info","code":"OK_1"}'
STRICT_TEMPLATE_PREFIX = "AXIOM strict response."
THINKING_DISABLED = {"enable_thinking": False}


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


def run_process(args: list[str], cwd: Path, timeout: float = 120.0) -> subprocess.CompletedProcess:
    return subprocess.run(
        args,
        cwd=str(cwd),
        capture_output=True,
        text=True,
        timeout=timeout,
        encoding="utf-8",
        errors="replace",
        creationflags=CREATE_NO_WINDOW,
    )


def read_json_file(path: Path) -> dict | None:
    try:
        return json.loads(path.read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return None


def tail_file(path: Path, max_chars: int = 4000) -> str:
    try:
        text = path.read_text(encoding="utf-8", errors="replace")
    except OSError as exc:
        return "<unreadable: %s>" % exc
    return text[-max_chars:]


def http_request(
    url: str,
    payload: dict | None = None,
    headers: dict | None = None,
    timeout: float = 600.0,
    method: str | None = None,
) -> dict:
    data = None
    request_headers = {"Accept": "application/json", "User-Agent": "axiom-gpu-validation/1.0"}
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


def summarize(values: list) -> dict:
    clean = sorted(float(value) for value in values if value is not None)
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
# nvidia-smi sampling
# ---------------------------------------------------------------------------
class GpuSampler:
    """Samples nvidia-smi on a background thread for the whole measurement."""

    QUERY = "memory.used,memory.total,utilization.gpu,power.draw,temperature.gpu"

    def __init__(self, interval_s: float = 0.2) -> None:
        self.interval_s = interval_s
        self.samples: list[dict] = []
        self.errors: list[str] = []
        self._stop = threading.Event()
        self._thread: threading.Thread | None = None

    def _sample_once(self) -> None:
        try:
            completed = subprocess.run(
                [NVIDIA_SMI, "--query-gpu=" + self.QUERY, "--format=csv,noheader,nounits"],
                capture_output=True,
                text=True,
                timeout=10.0,
                encoding="utf-8",
                errors="replace",
                creationflags=CREATE_NO_WINDOW,
            )
            line = (completed.stdout or "").strip().splitlines()
            if completed.returncode != 0 or not line:
                if len(self.errors) < 5:
                    self.errors.append("nvidia-smi exit %s: %s" % (completed.returncode, (completed.stderr or "").strip()[:200]))
                return
            parts = [part.strip() for part in line[0].split(",")]
            record = {
                "t": round(time.perf_counter(), 3),
                "memory_used_mib": int(float(parts[0])),
                "memory_total_mib": int(float(parts[1])),
                "utilization_gpu_pct": int(float(parts[2])),
                "power_draw_w": float(parts[3]),
                "temperature_c": int(float(parts[4])),
            }
            self.samples.append(record)
        except Exception as exc:  # noqa: BLE001 - recorded honestly
            if len(self.errors) < 5:
                self.errors.append("%s: %s" % (type(exc).__name__, exc))

    def _run(self) -> None:
        while not self._stop.is_set():
            self._sample_once()
            self._stop.wait(self.interval_s)

    def start(self) -> "GpuSampler":
        self._thread = threading.Thread(target=self._run, name="nvidia-smi-sampler", daemon=True)
        self._thread.start()
        return self

    def stop(self) -> None:
        self._stop.set()
        if self._thread is not None:
            self._thread.join(timeout=10.0)

    def window(self, started: float, finished: float) -> dict:
        selected = [sample for sample in self.samples if started <= sample["t"] <= finished]
        if not selected:
            return {"n": 0}
        return {
            "n": len(selected),
            "memory_used_mib": summarize([s["memory_used_mib"] for s in selected]),
            "utilization_gpu_pct": summarize([s["utilization_gpu_pct"] for s in selected]),
            "power_draw_w": summarize([s["power_draw_w"] for s in selected]),
            "temperature_c": summarize([s["temperature_c"] for s in selected]),
        }

    def all_summary(self) -> dict:
        if not self.samples:
            return {"n": 0, "errors": self.errors}
        return self.window(self.samples[0]["t"], self.samples[-1]["t"]) | {"errors": self.errors}

    def write_csv(self, path: Path) -> None:
        lines = ["t_perf_counter_s,memory_used_mib,memory_total_mib,utilization_gpu_pct,power_draw_w,temperature_c"]
        for sample in self.samples:
            lines.append(
                "%s,%s,%s,%s,%s,%s"
                % (
                    sample["t"],
                    sample["memory_used_mib"],
                    sample["memory_total_mib"],
                    sample["utilization_gpu_pct"],
                    sample["power_draw_w"],
                    sample["temperature_c"],
                )
            )
        path.write_text("\n".join(lines) + "\n", encoding="ascii")


# ---------------------------------------------------------------------------
# Host / GPU / CUDA facts
# ---------------------------------------------------------------------------
def _parse_nvidia_smi_q(text: str) -> dict:
    """Extract a small set of key fields from `nvidia-smi -q` output."""
    fields = {
        "gpu_product_name": r"^\s*Product Name\s*:\s*(.+)$",
        "product_brand": r"^\s*Product Brand\s*:\s*(.+)$",
        "product_architecture": r"^\s*Product Architecture\s*:\s*(.+)$",
        "driver_version": r"^\s*Driver Version\s*:\s*([0-9.]+)",
        "kmd_version": r"^\s*KMD Version\s*:\s*([0-9.]+)",
        "cuda_version": r"^\s*CUDA Version\s*:\s*([0-9.]+)",
        "display_active": r"^\s*Display Active\s*:\s*(.+)$",
        "gpu_uuid": r"^\s*GPU UUID\s*:\s*(.+)$",
        "vbios_version": r"^\s*VBIOS Version\s*:\s*(.+)$",
        "bus_id": r"^\s*Bus Id\s*:\s*(.+)$",
        "total_memory_mib": r"^\s*Total\s*:\s*(\d+)\s*MiB$",
        "free_memory_mib": r"^\s*Free\s*:\s*(\d+)\s*MiB$",
        "gpu_current_temp_c": r"^\s*GPU Current Temp\s*:\s*(\d+)\s*C$",
        "power_limit_w": r"^\s*Current Power Limit\s*:\s*([0-9.]+)\s*W$",
        "power_draw_w": r"^\s*Average Power Draw\s*:\s*([0-9.]+)\s*W$",
    }
    parsed = {}
    for key, pattern in fields.items():
        match = re.search(pattern, text, re.MULTILINE)
        parsed[key] = match.group(1).strip() if match else None
    # The generic Total/Free patterns can appear for other memory blocks; take the
    # first occurrence (framebuffer totals) which is what nvidia-smi prints first.
    totals = re.findall(r"^\s*Total\s*:\s*(\d+)\s*MiB$", text, re.MULTILINE)
    frees = re.findall(r"^\s*Free\s*:\s*(\d+)\s*MiB$", text, re.MULTILINE)
    parsed["framebuffer_total_mib"] = int(totals[0]) if totals else None
    parsed["framebuffer_free_mib"] = int(frees[0]) if frees else None
    return parsed


def gather_hardware(extracted_dir: Path | None) -> dict:
    hardware: dict = {
        "hostname": platform.node(),
        "platform": platform.platform(),
        "machine": platform.machine(),
        "processor": platform.processor(),
        "os_caption": None,
        "os_version": None,
        "os_build": None,
        "logical_cpus": os.cpu_count(),
        "total_ram_bytes": memory_bytes(),
        "date_local": datetime.now().astimezone().isoformat(),
        "nvidia_smi": {},
        "nvidia_smi_q_key_fields": {},
        "cuda_runtime_probe": {},
        "pre_run_gpu_file": None,
    }
    try:
        os_info = run_process(
            [
                "powershell.exe",
                "-NoProfile",
                "-Command",
                "(Get-CimInstance Win32_OperatingSystem) | Select-Object Caption,Version,BuildNumber | ConvertTo-Json -Compress",
            ],
            REPO,
            timeout=90,
        )
        os_json = read_json_file_from_text(os_info.stdout)
        if os_json:
            hardware["os_caption"] = os_json.get("Caption")
            hardware["os_version"] = os_json.get("Version")
            hardware["os_build"] = str(os_json.get("BuildNumber"))
    except Exception as exc:  # noqa: BLE001 - recorded honestly
        hardware["os_probe_error"] = "%s: %s" % (type(exc).__name__, exc)

    # nvidia-smi default output (human readable, includes process list)
    default = run_process([NVIDIA_SMI], REPO, timeout=60)
    default_text = (default.stdout or "") + (default.stderr or "")
    (EVIDENCE / "nvidia-smi-default.txt").write_text(default_text, encoding="utf-8", errors="replace")
    banner = re.search(
        r"NVIDIA-SMI\s+([0-9.]+)\s+KMD Version:\s*([0-9.]+)\s+CUDA UMD Version:\s*([0-9.]+)",
        default_text,
    )
    hardware["nvidia_smi_banner"] = {
        "nvidia_smi_version": banner.group(1) if banner else None,
        "kmd_version": banner.group(2) if banner else None,
        "cuda_umd_version": banner.group(3) if banner else None,
    }
    # nvidia-smi -q
    query_all = run_process([NVIDIA_SMI, "-q"], REPO, timeout=60)
    query_text = (query_all.stdout or "") + (query_all.stderr or "")
    (EVIDENCE / "nvidia-smi-q.txt").write_text(query_text, encoding="utf-8", errors="replace")
    hardware["nvidia_smi_q_key_fields"] = _parse_nvidia_smi_q(query_text)
    # machine readable query
    query = run_process(
        [
            NVIDIA_SMI,
            "--query-gpu=name,driver_version,memory.total,memory.free,utilization.gpu,temperature.gpu,power.draw",
            "--format=csv",
        ],
        REPO,
        timeout=60,
    )
    query_text = (query.stdout or "").strip()
    (EVIDENCE / "nvidia-smi-query.csv").write_text(query_text + "\n", encoding="ascii", errors="replace")
    if len(query_text.splitlines()) >= 2:
        header = [part.strip() for part in query_text.splitlines()[0].split(",")]
        values = [part.strip() for part in query_text.splitlines()[1].split(",")]
        hardware["nvidia_smi"] = dict(zip(header, values))

    # Compute-process view (WDDM reports per-process GPU memory as N/A, but the
    # process list itself is recorded as evidence that the server holds a CUDA
    # context on the GPU while loaded).
    compute_apps = run_process(
        [NVIDIA_SMI, "--query-compute-apps=pid,process_name,used_memory", "--format=csv"],
        REPO,
        timeout=60,
    )
    compute_text = ((compute_apps.stdout or "") + (compute_apps.stderr or "")).strip()
    (EVIDENCE / "nvidia-smi-compute-apps.csv").write_text(compute_text + "\n", encoding="ascii", errors="replace")
    hardware["nvidia_smi_compute_apps"] = {
        "rows": compute_text.splitlines(),
        "llama_server_rows": [
            line for line in compute_text.splitlines() if "llama-server" in line.lower() or "llama_server" in line.lower()
        ],
    }

    # CUDA runtime DLL / toolkit probe (the prebuilt is self-contained; nvcc not required)
    probe_lines: list[str] = []
    system32 = Path(os.environ.get("SystemRoot", r"C:\Windows")) / "System32"
    found_system = sorted(str(path) for path in system32.glob("cudart64_*.dll")) + sorted(
        str(path) for path in system32.glob("cublas64_*.dll")
    )
    probe_lines.append("system32_cuda_dlls: " + (", ".join(found_system) if found_system else "NONE"))
    probe_lines.append("CUDA_PATH: " + (os.environ.get("CUDA_PATH") or "<unset>"))
    nvcc = shutil.which("nvcc")
    probe_lines.append("nvcc: " + (nvcc if nvcc else "NOT FOUND"))
    path_cuda = [entry for entry in os.environ.get("PATH", "").split(os.pathsep) if "cuda" in entry.lower()]
    probe_lines.append("PATH_cuda_entries: " + (os.pathsep.join(path_cuda) if path_cuda else "NONE"))
    bundled = {}
    if extracted_dir is not None and extracted_dir.is_dir():
        for name in ("cudart64_12.dll", "cublas64_12.dll", "cublasLt64_12.dll", "ggml-cuda.dll", "llama-server.exe"):
            path = extracted_dir / name
            if path.is_file():
                bundled[name] = {"size_bytes": path.stat().st_size}
                if name in ("cudart64_12.dll", "ggml-cuda.dll", "llama-server.exe"):
                    bundled[name]["sha256"] = sha256_file(path)
                probe_lines.append("bundled: %s size=%s" % (name, path.stat().st_size))
    hardware["cuda_runtime_probe"] = {
        "system32_cuda_dlls": found_system,
        "cuda_path_env": os.environ.get("CUDA_PATH"),
        "nvcc": nvcc,
        "path_cuda_entries": path_cuda,
        "bundled_dlls": bundled,
        "probe_lines": probe_lines,
    }
    (EVIDENCE / "cuda_runtime_probe.txt").write_text("\n".join(probe_lines) + "\n", encoding="ascii", errors="replace")

    pre_run = EVIDENCE / "nvidia-smi-pre-run.csv"
    if pre_run.is_file():
        text = pre_run.read_text(encoding="utf-8", errors="replace").strip()
        lines = [line for line in text.splitlines() if line.strip()]
        hardware["pre_run_gpu_file"] = str(pre_run.relative_to(REPO))
        if len(lines) >= 2:
            hardware["pre_run_gpu"] = {"header": [p.strip() for p in lines[0].split(",")], "row": [p.strip() for p in lines[1].split(",")]}
            hardware["pre_run_gpu_row"] = dict(zip(hardware["pre_run_gpu"]["header"], hardware["pre_run_gpu"]["row"]))

    # VRAM used before vs after loading the model (board-wide, WDDM).
    def first_int(value):
        match = re.search(r"(\d+)", str(value))
        return int(match.group(1)) if match else None

    pre_row = hardware.get("pre_run_gpu_row") or {}
    post_row = hardware.get("nvidia_smi") or {}
    pre_free = first_int(pre_row.get("memory.free [MiB]"))
    post_free = first_int(post_row.get("memory.free [MiB]"))
    pre_used = first_int(pre_row.get("memory.used [MiB]"))
    total = first_int(post_row.get("memory.total [MiB]"))
    post_used = (total - post_free) if (total is not None and post_free is not None) else None
    if pre_used is None and total is not None and pre_free is not None:
        pre_used = total - pre_free
    hardware["vram_loading_delta"] = {
        "pre_free_mib": pre_free,
        "post_free_mib": post_free,
        "delta_free_mib": (pre_free - post_free) if (pre_free is not None and post_free is not None) else None,
        "pre_used_mib": pre_used,
        "post_used_mib": post_used,
        "delta_used_mib": (post_used - pre_used) if (pre_used is not None and post_used is not None) else None,
        "note": "nvidia-smi board-wide WDDM numbers; includes desktop applications and driver overhead.",
    }
    return hardware


def read_json_file_from_text(text: str) -> dict | None:
    try:
        value = json.loads(text)
        return value if isinstance(value, dict) else None
    except ValueError:
        return None


# ---------------------------------------------------------------------------
# CUDA offload evidence from the captured llama-server log
# ---------------------------------------------------------------------------
def parse_cuda_evidence(log_path: Path) -> dict:
    try:
        text = log_path.read_text(encoding="utf-8", errors="replace")
    except OSError as exc:
        return {"log_path": str(log_path), "error": "unreadable: %s" % exc, "checks": {}, "excerpt_lines": []}
    lines = text.splitlines()

    def grep(pattern: str, limit: int = 5) -> list[str]:
        regex = re.compile(pattern)
        found = []
        for line in lines:
            if regex.search(line):
                found.append(line.strip())
                if len(found) >= limit:
                    break
        return found

    device_info = grep(r"device_info:")
    cuda0 = grep(r"-\s+CUDA0\s+:\s+.*")
    system_info = grep(r"system_info:.*CUDA : ARCHS")
    using_device = grep(r"using device CUDA0")
    offload_output = grep(r"offloading output layer to GPU")
    offload_repeating = grep(r"offloading \d+ repeating layers to GPU")
    offloaded_total = grep(r"offloaded \d+/\d+ layers to GPU")
    memory_breakdown = grep(r"common_memory_breakdown_print:.*CUDA0", limit=3)
    model_buffer = grep(r"CUDA0 model buffer size", limit=3)
    kv_buffer = grep(r"CUDA0 KV buffer size", limit=3)
    compute_buffer = grep(r"CUDA0 compute buffer size", limit=3)
    assigned_count = sum(1 for line in lines if "assigned to device CUDA0" in line)
    kv_dev_count = sum(1 for line in lines if re.search(r"layer\s+\d+: dev = CUDA0", line))
    build = grep(r"build \d+ \(\w+\) with .*")
    backends = grep(r"ggml_backend|ggml-cuda|CUDA backend|found \d+ CUDA", limit=6)
    excerpt: list[str] = []
    for block in (
        build,
        device_info,
        cuda0,
        system_info,
        memory_breakdown,
        using_device,
        offload_output,
        offload_repeating,
        offloaded_total,
        model_buffer,
        kv_buffer,
        compute_buffer,
    ):
        excerpt.extend(block)
    checks = {
        "build_line": bool(build),
        "device_info_listed": bool(device_info),
        "cuda0_device_listed": bool(cuda0),
        "system_info_cuda_archs": bool(system_info),
        "memory_breakdown_cuda0": bool(memory_breakdown),
        "using_device_cuda0": bool(using_device),
        "offloading_output_layer": bool(offload_output),
        "offloading_repeating_layers": bool(offload_repeating),
        "offloaded_total_layers": bool(offloaded_total),
        "cuda_model_buffer": bool(model_buffer),
        "cuda_kv_buffer": bool(kv_buffer),
        "layers_assigned_to_cuda0": assigned_count > 0,
        "kv_cache_on_cuda0": kv_dev_count > 0,
    }
    return {
        "log_path": str(log_path),
        "log_bytes": len(text.encode("utf-8", errors="replace")),
        "log_lines": len(lines),
        "checks": checks,
        "offload_verified": all(
            checks[key]
            for key in (
                "cuda0_device_listed",
                "using_device_cuda0",
                "offloading_output_layer",
                "offloading_repeating_layers",
                "offloaded_total_layers",
            )
        ),
        "layers_assigned_to_cuda0": assigned_count,
        "kv_cache_layers_on_cuda0": kv_dev_count,
        "excerpt_lines": excerpt,
        "backend_lines": backends,
    }


# ---------------------------------------------------------------------------
# llama.cpp direct HTTP calls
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
    started = time.perf_counter()
    response = http_request(base_url.rstrip("/") + "/v1/chat/completions", payload, timeout=600.0)
    finished = time.perf_counter()
    record: dict = {
        "http_status": response.get("status"),
        "ok": response.get("ok"),
        "wall_ms": response.get("latency_ms"),
        "error": response.get("error"),
        "request": payload,
        "sampler_window": {"started": round(started, 3), "finished": round(finished, 3)},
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


def summarize_trials(trials: list[dict]) -> dict:
    completions = [t.get("usage", {}).get("completion_tokens") or 0 for t in trials]
    counts: dict = {}
    for trial in trials:
        reason = str(trial.get("finish_reason"))
        counts[reason] = counts.get(reason, 0) + 1
    return {
        "n": len(trials),
        "http_ok": sum(1 for t in trials if t.get("http_status") == 200),
        "content_non_empty": sum(1 for t in trials if (t.get("content") or "").strip()),
        "finish_reason_counts": counts,
        "wall_ms": summarize([t.get("wall_ms") for t in trials]),
        "completion_tokens": summarize(completions),
        "server_predicted_tokens_per_sec": summarize([t.get("server_predicted_tokens_per_sec") for t in trials]),
        "server_prompt_tokens_per_sec": summarize([t.get("server_prompt_tokens_per_sec") for t in trials]),
        "wall_completion_tokens_per_sec": summarize([t.get("wall_completion_tokens_per_sec") for t in trials]),
    }


# ---------------------------------------------------------------------------
# Real AXIOM gateway (axiom init + axiom serve), STRICT, llama_local route
# ---------------------------------------------------------------------------
class AxiomGateway:
    def __init__(self, name: str, profile: str, base_url: str) -> None:
        self.name = name
        self.profile = profile
        self.base_url = base_url.rstrip("/")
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
        self.admin_token: str = ""
        self.public_url: str = ""
        self.admin_url: str = ""
        self.commands: dict = {}
        self.config_sha256: str | None = None
        self.model_route: dict = {}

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
            serve_args, cwd=str(REPO), stdout=self._out, stderr=self._err, creationflags=CREATE_NO_WINDOW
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
        if self.admin_token_path.is_file():
            self.admin_token = self.admin_token_path.read_text(encoding="ascii").strip()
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
        self.config.write_text(text, encoding="utf-8")
        self.config_sha256 = sha256_text(text)
        self.model_route = {
            "id": "llama-local",
            "kind": "llama_local",
            "upstream_model": "Qwen3-4B-Q4_K_M",
            "base_url": self.base_url,
        }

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
        started = time.perf_counter()
        response = http_request(
            self.public_url + "/v1/chat/completions", payload, headers=self.auth_headers(), timeout=600.0
        )
        finished = time.perf_counter()
        record: dict = {
            "http_status": response.get("status"),
            "ok": response.get("ok"),
            "wall_ms": response.get("latency_ms"),
            "error": response.get("error"),
            "request": payload,
            "sampler_window": {"started": round(started, 3), "finished": round(finished, 3)},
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

    def save_evidence(self) -> dict:
        """Copies non-secret gateway artifacts into evidence/ before tmp cleanup."""
        target = EVIDENCE / "axiom_gateway"
        if target.exists():
            shutil.rmtree(target)
        target.mkdir(parents=True, exist_ok=True)
        copied = []
        for source in (self.ready_path, self.config, self.out_path, self.err_path):
            if source.is_file():
                destination = target / source.name
                shutil.copyfile(source, destination)
                copied.append(str(destination.relative_to(REPO)))
        return {
            "evidence_dir": str(target.relative_to(REPO)),
            "copied": copied,
            "ready_report": self.ready,
            "config_sha256": self.config_sha256,
            "model_route": self.model_route,
            "logs_tail": {
                "stdout": tail_file(self.out_path, 2000),
                "stderr": tail_file(self.err_path, 2000),
            },
        }

    def describe(self) -> dict:
        def safe(args: list[str]) -> list[str]:
            return [arg.replace(str(self.dir), "<tmp>") for arg in args]

        result = {
            "name": self.name,
            "profile": self.profile,
            "init_command": safe(self.commands.get("init", [])),
            "serve_command": safe(self.commands.get("serve", [])),
            "ready_report": self.ready,
            "config_sha256": self.config_sha256,
            "model_route": self.model_route,
            "config_path": "<tmp>/%s/axiom.toml" % self.name,
            "api_token_source": "<tmp>/%s/.axiom/api.token (bootstrap token from [bootstrap])" % self.name,
            "logs": {
                "stdout": "<tmp>/%s/server.out.log" % self.name,
                "stderr": "<tmp>/%s/server.err.log" % self.name,
            },
        }
        if self.public_url:
            result["health"] = self.wait_health(timeout=5.0)
            models = self.get_models()
            result["models"] = {"http_status": models.get("status"), "body": models.get("body"), "latency_ms": models.get("latency_ms")}
        return result


# ---------------------------------------------------------------------------
# CPU baseline reference (from the committed CPU-only run; not re-derived here)
# ---------------------------------------------------------------------------
def load_cpu_baseline() -> dict:
    path = REPORTS / "local_qwen.json"
    data = read_json_file(path)
    if not data:
        return {"available": False, "source": str(path.relative_to(REPO)), "reason": "reports/local_qwen.json missing or unreadable"}
    thinking = ((data.get("direct_baseline") or {}).get("configs") or {}).get("thinking_disabled") or {}
    thinking_summary = thinking.get("summary") or {}
    strict = data.get("axiom_strict") or {}
    strict_summary = strict.get("summary") or {}
    artifacts = data.get("artifacts") or {}
    return {
        "available": True,
        "source": str(path.relative_to(REPO)),
        "source_generated_utc": data.get("generated_utc"),
        "source_label": data.get("label"),
        "scope": "CPU-only run on the same host (no CUDA used); numbers are copied from the committed report, not re-measured here.",
        "cpu_llama": {
            "release_tag": (artifacts.get("llama_cpp") or {}).get("release_tag"),
            "asset": (artifacts.get("llama_cpp") or {}).get("asset"),
            "server_version_text": (artifacts.get("llama_cpp") or {}).get("server_version_text"),
        },
        "cpu_direct_thinking_disabled": {
            "n": thinking_summary.get("n"),
            "wall_ms": thinking_summary.get("wall_ms"),
            "completion_tokens": thinking_summary.get("completion_tokens"),
            "server_predicted_tokens_per_sec": thinking_summary.get("server_predicted_tokens_per_sec"),
            "wall_completion_tokens_per_sec": thinking_summary.get("wall_completion_tokens_per_sec"),
            "finish_reason_counts": thinking_summary.get("finish_reason_counts"),
        },
        "cpu_axiom_strict": {
            "n": strict_summary.get("n"),
            "wall_ms": strict_summary.get("wall_ms"),
            "completion_tokens": strict_summary.get("completion_tokens"),
            "wall_completion_tokens_per_sec": strict_summary.get("wall_completion_tokens_per_sec"),
            "finish_reason_counts": strict_summary.get("finish_reason_counts"),
        },
    }


def build_comparison(gpu_direct_summary: dict, gpu_strict_summary: dict, cpu: dict) -> dict:
    comparison: dict = {
        "cpu_source": cpu,
        "note": "GPU and CPU runs are separate single-host runs of the same model/quant/build family; this is a descriptive ratio, not a controlled benchmark.",
        "rows": {},
    }
    if not cpu.get("available"):
        return comparison
    cpu_direct = cpu.get("cpu_direct_thinking_disabled") or {}
    cpu_strict = cpu.get("cpu_axiom_strict") or {}
    pairs = {
        "direct_wall_ms_mean": (gpu_direct_summary.get("wall_ms", {}).get("mean"), (cpu_direct.get("wall_ms") or {}).get("mean")),
        "direct_server_tok_s_mean": (
            gpu_direct_summary.get("server_predicted_tokens_per_sec", {}).get("mean"),
            (cpu_direct.get("server_predicted_tokens_per_sec") or {}).get("mean"),
        ),
        "strict_wall_ms_mean": (gpu_strict_summary.get("wall_ms", {}).get("mean"), (cpu_strict.get("wall_ms") or {}).get("mean")),
        "strict_wall_tok_s_mean": (
            gpu_strict_summary.get("wall_completion_tokens_per_sec", {}).get("mean"),
            (cpu_strict.get("wall_completion_tokens_per_sec") or {}).get("mean"),
        ),
    }
    for key, (gpu_value, cpu_value) in pairs.items():
        row = {"gpu": gpu_value, "cpu": cpu_value, "ratio_gpu_over_cpu": None, "ratio_cpu_over_gpu": None}
        if gpu_value and cpu_value:
            row["ratio_gpu_over_cpu"] = round(gpu_value / cpu_value, 3)
            row["ratio_cpu_over_gpu"] = round(cpu_value / gpu_value, 3)
        comparison["rows"][key] = row
    return comparison


# ---------------------------------------------------------------------------
# Token leak scan
# ---------------------------------------------------------------------------
def scan_for_tokens(paths: list[Path], tokens: list[str]) -> dict:
    scanned = 0
    api_found = False
    admin_found = False
    hits: list[dict] = []
    token_bytes = {token: token.encode("utf-8") for token in tokens if token}
    for path in paths:
        if not path.is_file():
            continue
        try:
            data = path.read_bytes()
        except OSError:
            continue
        scanned += 1
        for token, encoded in token_bytes.items():
            if not encoded:
                continue
            if encoded in data:
                hits.append({"file": str(path), "token_kind": "api" if token == tokens[0] else "admin"})
                if token == tokens[0]:
                    api_found = True
                else:
                    admin_found = True
    return {
        "files_scanned": scanned,
        "api_token_found": api_found,
        "admin_token_found": admin_found,
        "hits": hits,
        "note": "Only the files written by this validation run are scanned; Windows ACLs on .tmp secrets are the operator's responsibility.",
    }


# ---------------------------------------------------------------------------
# Status / report assembly
# ---------------------------------------------------------------------------
def build_status(report: dict) -> dict:
    cuda = report["llama_server"]["cuda_evidence"]
    direct = report["direct_baseline_gpu"]["summary"]
    strict_trials = report["axiom_strict_gpu"]["trials"]
    strict_summary = report["axiom_strict_gpu"]["summary"]
    gpu_facts = report["hardware"]["nvidia_smi_q_key_fields"]
    gpu_ok = bool(gpu_facts.get("gpu_product_name")) and bool(report["hardware"]["cuda_runtime_probe"]["bundled_dlls"])
    return {
        "gpu_runtime_detected": "VERIFIED" if gpu_ok else "UNVERIFIED",
        "cuda_offload": "VERIFIED" if cuda.get("offload_verified") else "UNVERIFIED",
        "direct_llama_cpp_gpu": "VERIFIED" if direct.get("http_ok") and direct.get("http_ok") == direct.get("n") else "UNVERIFIED",
        "axiom_strict_llama_local_gpu": "VERIFIED"
        if strict_trials and all(t.get("http_status") == 200 for t in strict_trials)
        else "UNVERIFIED",
        "axiom_strict_released": "%d/%d strict trials released with trusted template"
        % (strict_summary.get("strict_template_released", 0), len(strict_trials)),
        "gpu_isolation": "UNVERIFIED (not exercised or claimed: Windows-native process, no container, no GPU device isolation)",
        "os_isolation": "UNVERIFIED (out of scope on this host)",
        "cpu_baseline_comparison": "COMPARED (source: reports/local_qwen.json; CPU-only run, not re-measured here)"
        if report["cpu_baseline_comparison"].get("cpu_source", {}).get("available")
        else "UNAVAILABLE (reports/local_qwen.json missing)",
    }


def build_unverified(report: dict) -> list[str]:
    return [
        "GPU isolation / containerization / GPU device passthrough: not exercised and not claimed by this validation.",
        "OS isolation (rootless Podman reference deployment): not exercised on this Windows host.",
        "GPU support beyond this one host/GPU/driver/llama.cpp build/model: no claim is made.",
        "Parallel/continuous batching, multi-GPU, tensor split, larger contexts, other quantizations or models: not measured.",
        "nvidia-smi per-process GPU memory accounting: not available under the WDDM driver model (process-type entries report N/A).",
        "Statistical significance: n is small (10 direct trials, 1 long generation, 3 AXIOM trials); no confidence intervals.",
        "Model safety: the untrusted model produced output that passed the trusted STRICT template; well-formedness is not a safety claim.",
    ]


def build_limitations(report: dict) -> list[str]:
    hw = report["hardware"]
    artifacts = report["artifacts"]
    return [
        "Windows 11 native GPU execution (WDDM): no OS isolation, no container, no GPU device-isolation verification. Isolation is UNVERIFIED and not claimed.",
        "One GPU (%s, %s MiB), one model (Qwen3-4B-Q4_K_M), one llama.cpp build (%s %s), one host; small n."
        % (
            hw["nvidia_smi_q_key_fields"].get("gpu_product_name") or "unknown GPU",
            hw["nvidia_smi_q_key_fields"].get("framebuffer_total_mib") or "?",
            artifacts["llama_cpp"]["release_tag"],
            artifacts["llama_cpp"]["asset"],
        ),
        "CUDA user-space runtime is the official prebuilt bundle's cudart/cuBLAS 12.4 DLLs; no CUDA toolkit or nvcc is installed on the host and none is required or used to build anything here.",
        "nvidia-smi sampling is process-external at roughly 0.2 s resolution; WDDM memory reporting is coarse (board-wide, includes desktop apps).",
        "The host is a development workstation with other applications and agents active during the run (desktop GPU clients are visible in nvidia-smi); it was not idle, power-capped or otherwise controlled, so the timings are spot measurements rather than a controlled benchmark.",
        "Direct llama.cpp timings are loopback HTTP round trips; AXIOM timings additionally include gateway policy/template overhead.",
        "The GPU direct summary excludes one documented warmup request (first-request CUDA graph capture/allocation), which is recorded but not aggregated; the CPU baseline had no explicit warmup, so this slightly favours the GPU summary.",
        "CPU baseline numbers are copied from reports/local_qwen.json (a separate CPU-only run on the same host) and are not re-derived; the comparison is descriptive only.",
        "All inference traffic is loopback; no external provider API, credential or network model call was used during measurement.",
        "The model is untrusted: passing the STRICT template means the released content was well-formed and constrained, not that the model is safe.",
    ]


def build_report(args: argparse.Namespace) -> dict:
    started_utc = utc_now()
    startup = read_json_file(Path(args.startup_json))
    if not startup:
        raise SystemExit("startup JSON unreadable: %s" % args.startup_json)
    llama_url = args.llama_url.rstrip("/")
    evidence_dir = EVIDENCE
    evidence_dir.mkdir(parents=True, exist_ok=True)
    TMP.mkdir(parents=True, exist_ok=True)

    llama_cpp = startup.get("llama_cpp") or {}
    llama_cpp["release_api_url"] = "https://api.github.com/repos/ggml-org/llama.cpp/releases/tags/" + str(llama_cpp.get("release_tag"))
    llama_cpp["asset_digest_source"] = (
        "GitHub release asset digest (sha256) captured in evidence/llama_release_b13171.json; "
        "re-verified locally with SHA-256 over the downloaded archive."
    )
    model_info = dict(startup.get("model") or {})
    model_info["sha256_source"] = (
        "Hugging Face LFS object id (sha256) for the pinned revision; re-verified locally with SHA-256."
    )
    extracted_dir = Path(llama_cpp.get("extracted_dir") or "") if llama_cpp.get("extracted_dir") else None

    # ---- hardware / CUDA runtime facts
    hardware = gather_hardware(extracted_dir)

    # ---- llama.cpp server evidence
    stderr_log = Path((startup.get("llama_server") or {}).get("stderr_log") or (evidence_dir / "llama-server.err.log"))
    cuda_evidence = parse_cuda_evidence(stderr_log)
    health = http_request(llama_url + "/health", timeout=30.0)
    models = http_request(llama_url + "/v1/models", timeout=30.0)
    props = http_request(llama_url + "/props", timeout=30.0)
    props_body = props.get("body") if isinstance(props.get("body"), dict) else {}
    llama_server = dict(startup.get("llama_server") or {})
    llama_server.update(
        {
            "health": {"http_status": health.get("status"), "body": health.get("body"), "latency_ms": health.get("latency_ms")},
            "models": {"http_status": models.get("status"), "body": models.get("body"), "latency_ms": models.get("latency_ms")},
            "props": {
                "http_status": props.get("status"),
                "model_path": props_body.get("model_path"),
                "n_ctx": (props_body.get("default_generation_settings") or {}).get("n_ctx")
                if isinstance(props_body.get("default_generation_settings"), dict)
                else None,
                "total_slots": props_body.get("total_slots"),
            },
            "cuda_evidence": cuda_evidence,
        }
    )

    sampler = GpuSampler(interval_s=0.2).start()
    try:
        # ---- idle GPU window after model load
        time.sleep(2.0)
        idle_start = time.perf_counter()
        time.sleep(1.5)
        idle_window = sampler.window(idle_start, time.perf_counter())
        pre_run = hardware.get("pre_run_gpu")
        if pre_run:
            pre_run_row = pre_run.get("row") or []
            header = pre_run.get("header") or []
            hardware["pre_run_gpu_row"] = dict(zip(header, pre_run_row))

        # ---- direct llama.cpp GPU baseline (5 prompts x N rounds, thinking disabled)
        # One unrecorded-by-summary warmup generation absorbs first-request CUDA
        # graph capture; the warmup record is kept for transparency.
        warmup = llama_chat(
            llama_url,
            [{"role": "user", "content": "Reply with exactly: READY"}],
            args.max_tokens,
            0.0,
            THINKING_DISABLED,
        )
        warmup["prompt_id"] = "warmup"
        warmup["prompt"] = "Reply with exactly: READY"
        warmup["note"] = (
            "Warmup request issued before the measured trials to absorb first-request CUDA "
            "graph capture/allocation; not included in the measured summary."
        )
        warmup_window = warmup.pop("sampler_window")
        warmup["nvidia_smi_during"] = sampler.window(warmup_window["started"], warmup_window["finished"])

        trials: list[dict] = []
        for round_index in range(args.direct_rounds):
            for prompt_id, prompt_text in BASELINE_PROMPTS:
                record = llama_chat(
                    llama_url,
                    [{"role": "user", "content": prompt_text}],
                    args.max_tokens,
                    0.0,
                    THINKING_DISABLED,
                )
                record["round"] = round_index + 1
                record["prompt_id"] = prompt_id
                record["prompt"] = prompt_text
                window = record.pop("sampler_window")
                record["nvidia_smi_during"] = sampler.window(window["started"], window["finished"])
                trials.append(record)
        direct_summary = summarize_trials(trials)

        # ---- one longer generation (steady state)
        long_record = llama_chat(
            llama_url,
            [{"role": "user", "content": LONG_PROMPT[1]}],
            args.long_max_tokens,
            0.0,
            THINKING_DISABLED,
        )
        long_record["prompt_id"] = LONG_PROMPT[0]
        long_record["prompt"] = LONG_PROMPT[1]
        window = long_record.pop("sampler_window")
        long_record["nvidia_smi_during"] = sampler.window(window["started"], window["finished"])

        # ---- real AXIOM gateway with GPU-backed local route (STRICT)
        gateway = AxiomGateway("strict-gpu", "strict", llama_url + "/v1")
        gateway_evidence: dict = {}
        strict_trials: list[dict] = []
        axiom_error = None
        strict_summary: dict = {"n": 0}
        try:
            gateway.start()
            strict_messages = [
                {"role": "system", "content": STRICT_SYSTEM},
                {"role": "user", "content": STRICT_USER},
            ]
            for trial_index in range(args.strict_trials):
                record = gateway.chat(strict_messages, args.strict_max_tokens, 0.0)
                record["trial"] = trial_index + 1
                window = record.pop("sampler_window")
                record["nvidia_smi_during"] = sampler.window(window["started"], window["finished"])
                strict_trials.append(record)
            strict_summary = summarize_trials(strict_trials)
            strict_summary["released"] = sum(1 for t in strict_trials if t.get("released"))
            strict_summary["strict_template_released"] = sum(
                1 for t in strict_trials if t.get("strict_template_released")
            )
            strict_summary["withheld_trials"] = [t.get("trial") for t in strict_trials if t.get("guard_withheld")]
            strict_summary["guard_latency_ms"] = summarize([t.get("guard_latency_ms") for t in strict_trials])
            gateway_evidence = gateway.describe()
        except Exception as exc:  # noqa: BLE001 - recorded honestly
            axiom_error = "%s: %s" % (type(exc).__name__, exc)
            gateway_evidence = gateway.describe()
            gateway_evidence["error"] = axiom_error
        finally:
            gateway.stop()
            try:
                saved = gateway.save_evidence()
                gateway_evidence["saved_evidence"] = {
                    "evidence_dir": saved["evidence_dir"],
                    "copied": saved["copied"],
                    "ready_report": saved["ready_report"],
                    "config_sha256": saved["config_sha256"],
                    "model_route": saved["model_route"],
                    "logs_tail": saved["logs_tail"],
                }
            except Exception as exc:  # noqa: BLE001 - recorded honestly
                gateway_evidence["save_evidence_error"] = "%s: %s" % (type(exc).__name__, exc)
    finally:
        sampler.stop()
        sampler.write_csv(EVIDENCE / "nvidia-smi-samples.csv")

    report: dict = {
        "schema": "axiom-gpu-validation/1.0",
        "report": "GPU inference validation: official llama.cpp CUDA build + real AXIOM STRICT gateway with GPU-backed llama_local route",
        "label": args.label,
        "generated_utc": utc_now(),
        "started_utc": started_utc,
        "scope": (
            "Windows-native NVIDIA CUDA GPU inference over loopback on one host. "
            "GPU isolation/containerization is NOT exercised and NOT claimed. "
            "Small-sample spot check, not a benchmark or security evaluation."
        ),
        "hardware": hardware,
        "artifacts": {
            "model": model_info,
            "llama_cpp": llama_cpp,
            "axiom_binary": startup.get("axiom") or {},
        },
        "environment": startup.get("environment") or {},
        "llama_server": llama_server,
        "direct_baseline_gpu": {
            "server_url": llama_url,
            "max_tokens": args.max_tokens,
            "temperature": 0.0,
            "chat_template_kwargs": THINKING_DISABLED,
            "rounds": args.direct_rounds,
            "warmup": warmup,
            "trials": trials,
            "summary": direct_summary,
        },
        "long_generation_gpu": long_record,
        "axiom_strict_gpu": {
            "gateway": gateway_evidence,
            "max_tokens": args.strict_max_tokens,
            "temperature": 0.0,
            "messages": [{"role": "system", "content": STRICT_SYSTEM}, {"role": "user", "content": STRICT_USER}],
            "trials": strict_trials,
            "summary": strict_summary,
            "error": axiom_error,
        },
        "nvidia_smi": {
            "sampler_interval_s": sampler.interval_s,
            "samples_file": str((EVIDENCE / "nvidia-smi-samples.csv").relative_to(REPO)),
            "sample_count": len(sampler.samples),
            "sampler_errors": sampler.errors,
            "idle_after_load": idle_window,
            "all_samples_summary": sampler.all_summary(),
            "pre_run": hardware.get("pre_run_gpu"),
        },
        "cpu_baseline_comparison": build_comparison(direct_summary, strict_summary, load_cpu_baseline()),
        "token_leak_check": {},
        "limitations": [],
        "unverified": [],
        "evidence_paths": [],
        "commands": (startup.get("commands") or []) + ["python benchmarks/gpu/driver.py " + " ".join(sys.argv[1:])],
        "driver": {"argv": sys.argv, "python": sys.version.split()[0], "cwd": str(Path.cwd())},
    }

    report["status"] = build_status(report)
    report["limitations"] = build_limitations(report)
    report["unverified"] = build_unverified(report)

    evidence_paths = sorted(str(path.relative_to(REPO)) for path in EVIDENCE.rglob("*") if path.is_file())
    report["evidence_paths"] = evidence_paths + ["reports/gpu.json", "reports/gpu.md", "benchmarks/gpu/driver.py", "benchmarks/gpu/run_gpu_validation.ps1"]

    tokens = [gateway.token, gateway.admin_token]
    scan_paths = [path for path in EVIDENCE.rglob("*") if path.is_file()]
    scan_paths += [REPORTS / "gpu.json", REPORTS / "gpu.md"]
    report["token_leak_check"] = scan_for_tokens(scan_paths, tokens)
    return report


def write_reports(report: dict, args) -> None:
    REPORTS.mkdir(parents=True, exist_ok=True)
    json_out = Path(args.json_out)
    md_out = Path(args.md_out)
    json_out.parent.mkdir(parents=True, exist_ok=True)
    md_out.parent.mkdir(parents=True, exist_ok=True)
    json_out.write_text(json.dumps(report, indent=2, sort_keys=False) + "\n", encoding="utf-8")
    md_out.write_text(build_md(report), encoding="utf-8")


def _fmt(value) -> str:
    return "n/a" if value is None else str(value)


def _round3(value) -> str:
    if value is None:
        return "n/a"
    try:
        return str(round(float(value), 3))
    except (TypeError, ValueError):
        return str(value)


def _summary_cells(summary: dict) -> list[str]:
    return [
        str(summary.get("n", 0)),
        _fmt(summary.get("mean")),
        _fmt(summary.get("median_p50")),
        _fmt(summary.get("min")),
        _fmt(summary.get("max")),
        _fmt(summary.get("stdev")),
    ]


def build_md(report: dict) -> str:
    lines: list[str] = []
    add = lines.append

    def fmt(value) -> str:
        return "n/a" if value is None else str(value)

    hardware = report["hardware"]
    gpu_q = hardware["nvidia_smi_q_key_fields"]
    gpu_smi = hardware["nvidia_smi"]
    cuda_probe = hardware["cuda_runtime_probe"]
    artifacts = report["artifacts"]
    model = artifacts["model"]
    llama = artifacts["llama_cpp"]
    axiom = artifacts["axiom_binary"]
    server = report["llama_server"]
    cuda = server["cuda_evidence"]
    direct = report["direct_baseline_gpu"]
    long_gen = report["long_generation_gpu"]
    strict = report["axiom_strict_gpu"]
    sam = report["nvidia_smi"]
    comparison = report["cpu_baseline_comparison"]
    cpu = comparison.get("cpu_source") or {}
    status = report["status"]
    status_ok = all(status[key] == "VERIFIED" for key in ("gpu_runtime_detected", "cuda_offload", "direct_llama_cpp_gpu", "axiom_strict_llama_local_gpu"))

    add("# GPU inference validation: llama.cpp CUDA + AXIOM gateway (GPU-backed local route)")
    add("")
    add("Generated: `%s`  " % report["generated_utc"])
    add("Host: %s, %s  " % (hardware["hostname"], hardware["processor"]))
    add("Scope: Windows-native NVIDIA CUDA GPU, loopback-only, one host. **GPU isolation/containerization is NOT exercised and NOT claimed.** Small-sample spot check, not a benchmark or security evaluation.")
    add("")
    add("## Status")
    add("")
    add("| Item | Status |")
    add("|---|---|")
    for key, value in status.items():
        add("| %s | %s |" % (key, value))
    add("")
    add("Overall: **%s** (every number below comes from captured command output; see `reports/gpu.json` and `benchmarks/gpu/evidence/`)." % ("VERIFIED" if status_ok else "PARTIAL"))
    add("")

    add("## Host / GPU / driver facts")
    add("")
    add("| Item | Value |")
    add("|---|---|")
    for label, value in (
        ("GPU", gpu_q.get("gpu_product_name")),
        ("Product brand", gpu_q.get("product_brand")),
        ("Product architecture", gpu_q.get("product_architecture")),
        ("Driver version", gpu_q.get("driver_version")),
        ("KMD version", (hardware.get("nvidia_smi_banner") or {}).get("kmd_version")),
        ("CUDA UMD version (driver)", (hardware.get("nvidia_smi_banner") or {}).get("cuda_umd_version")),
        ("CUDA version reported by nvidia-smi -q", gpu_q.get("cuda_version")),
        ("GPU UUID", gpu_q.get("gpu_uuid")),
        ("VBIOS", gpu_q.get("vbios_version")),
        ("Bus id", gpu_q.get("bus_id")),
        ("Framebuffer total MiB", gpu_q.get("framebuffer_total_mib")),
        ("Framebuffer free at capture MiB", gpu_q.get("framebuffer_free_mib")),
        ("VRAM used before model load MiB (nvidia-smi)", (hardware.get("vram_loading_delta") or {}).get("pre_used_mib")),
        ("VRAM used immediately after load MiB (nvidia-smi)", (hardware.get("vram_loading_delta") or {}).get("post_used_mib")),
        ("VRAM delta from load MiB (one-shot nvidia-smi)", (hardware.get("vram_loading_delta") or {}).get("delta_used_mib")),
        ("llama-server rows in nvidia-smi compute apps", "; ".join((hardware.get("nvidia_smi_compute_apps") or {}).get("llama_server_rows") or []) or "none"),
        ("Pre-run nvidia-smi row", json.dumps(hardware.get("pre_run_gpu_row")) if hardware.get("pre_run_gpu_row") else None),
        ("OS", "%s (%s, build %s)" % (hardware.get("os_caption"), hardware.get("os_version"), hardware.get("os_build"))),
        ("Platform", hardware.get("platform")),
        ("CPU", hardware.get("processor")),
        ("Logical CPUs", hardware.get("logical_cpus")),
        ("RAM bytes", hardware.get("total_ram_bytes")),
        ("Date local", hardware.get("date_local")),
        ("CUDA DLLs in System32", ", ".join(cuda_probe.get("system32_cuda_dlls") or []) or "NONE"),
        ("CUDA_PATH env", cuda_probe.get("cuda_path_env") or "<unset>"),
        ("nvcc", cuda_probe.get("nvcc") or "NOT FOUND"),
        ("Bundled CUDA DLLs", ", ".join(sorted((cuda_probe.get("bundled_dlls") or {}).keys())) or "NONE"),
    ):
        add("| %s | %s |" % (label, fmt(value)))
    add("")
    add("The CUDA runtime used here is the CuBLAS/CUDART 12.4 bundle shipped as an official llama.cpp release asset; there is no CUDA toolkit or nvcc on this host and none was needed for the prebuilt.")
    add("")

    add("## Pinned artifacts")
    add("")
    add("| Artifact | Value |")
    add("|---|---|")
    add("| Model repo | `%s` |" % fmt(model.get("repo_id")))
    add("| Model revision | `%s` |" % fmt(model.get("revision")))
    add("| Model file | `%s` (%s bytes) |" % (fmt(model.get("file")), fmt(model.get("size_bytes"))))
    add("| Model SHA256 | `%s` (pin match: %s; source: HF LFS oid, re-verified locally) |" % (fmt(model.get("sha256")), fmt(model.get("pin_ok"))))
    add("| llama.cpp release tag | `%s` |" % fmt(llama.get("release_tag")))
    add("| llama.cpp release API | %s |" % fmt(llama.get("release_api_url")))
    add("| llama.cpp CUDA asset | `%s` (%s bytes) |" % (fmt(llama.get("asset")), fmt(llama.get("asset_size_bytes"))))
    add("| llama.cpp asset SHA256 | `%s` (pin match: %s; source: GitHub release asset digest, re-verified locally) |" % (fmt(llama.get("asset_sha256")), fmt(llama.get("pin_ok"))))
    add("| llama.cpp asset URL | %s |" % fmt(llama.get("url")))
    add("| cudart asset | `%s` (%s bytes) |" % (fmt(llama.get("cudart_asset")), fmt(llama.get("cudart_size_bytes"))))
    add("| cudart asset SHA256 | `%s` (pin match: %s; source: GitHub release asset digest, re-verified locally) |" % (fmt(llama.get("cudart_sha256")), fmt(llama.get("cudart_pin_ok"))))
    add("| cudart asset URL | %s |" % fmt(llama.get("cudart_url")))
    add("| llama-server.exe SHA256 | `%s` |" % fmt(llama.get("server_exe_sha256")))
    add("| llama-server version | %s |" % fmt(llama.get("server_version")))
    add("| ggml-cuda.dll SHA256 | `%s` |" % fmt(llama.get("ggml_cuda_dll_sha256")))
    add("| AXIOM binary | `%s` SHA256 `%s` version `%s` |" % (fmt(axiom.get("path")), fmt(axiom.get("sha256")), fmt(axiom.get("version"))))
    add("")

    add("## CUDA offload evidence (captured llama-server log, verbosity 4)")
    add("")
    if cuda.get("error"):
        add("CUDA evidence unreadable: %s" % cuda["error"])
    else:
        add("Log: `%s` (%s lines, %s bytes). Checks: `%s`." % (
            cuda.get("log_path"),
            cuda.get("log_lines"),
            cuda.get("log_bytes"),
            json.dumps(cuda.get("checks")),
        ))
        add("")
        add("The authoritative offload checks are `cuda0_device_listed`, `using_device_cuda0`, `offloading_output_layer`, `offloading_repeating_layers` and `offloaded_total_layers`. Per-layer `assigned to device CUDA0` / `layer N: dev = CUDA0` lines are emitted only at llama-server verbosity 5; at verbosity 4 the aggregate `offloaded 37/37 layers to GPU` line plus the CUDA0 buffer sizes are the captured evidence.")
        add("")
        add("```text")
        for line in cuda.get("excerpt_lines") or []:
            add(line)
        add("```")
    add("")
    add("Model load + readiness wait: **%s s** (`/health` HTTP %s)." % (
        fmt(server.get("load_seconds")),
        (server.get("health") or {}).get("http_status"),
    ))
    add("")
    add("Server command:")
    add("")
    add("```text")
    add(fmt(server.get("command_text")))
    add("```")
    add("")
    add("llama.cpp `/v1/models`: %s" % json.dumps((server.get("models") or {}).get("body")))
    add("")

    add("## Direct llama.cpp GPU baseline (no AXIOM)")
    add("")
    add("%d prompts x %d rounds, `max_tokens=%d`, `temperature=0`, `stream=false`, `chat_template_kwargs={\"enable_thinking\": false}`, n=%d."
        % (len(BASELINE_PROMPTS), direct.get("rounds", 0), direct.get("max_tokens", 0), direct.get("summary", {}).get("n", 0)))
    add("")
    summary = direct.get("summary") or {}
    add("| Metric | n | mean | p50 | min | max | stdev |")
    add("|---|---|---|---|---|---|---|")
    add("| wall ms | " + " | ".join(_summary_cells(summary.get("wall_ms") or {})) + " |")
    add("| completion tokens | " + " | ".join(_summary_cells(summary.get("completion_tokens") or {})) + " |")
    add("| server predicted tok/s | " + " | ".join(_summary_cells(summary.get("server_predicted_tokens_per_sec") or {})) + " |")
    add("| server prompt tok/s | " + " | ".join(_summary_cells(summary.get("server_prompt_tokens_per_sec") or {})) + " |")
    add("| wall tok/s | " + " | ".join(_summary_cells(summary.get("wall_completion_tokens_per_sec") or {})) + " |")
    add("")
    add("Finish reasons: `%s`; HTTP 200: %s/%s; non-empty content: %s/%s." % (
        json.dumps(summary.get("finish_reason_counts")),
        summary.get("http_ok"),
        summary.get("n"),
        summary.get("content_non_empty"),
        summary.get("n"),
    ))
    warmup = direct.get("warmup") or {}
    if warmup:
        add("")
        add("Warmup request (excluded from the summary; absorbs first-request CUDA graph capture): HTTP %s, finish `%s`, completion tokens %s, wall ms %s, server tok/s %s." % (
            fmt(warmup.get("http_status")),
            fmt(warmup.get("finish_reason")),
            fmt((warmup.get("usage") or {}).get("completion_tokens")),
            fmt(warmup.get("wall_ms")),
            _round3(warmup.get("server_predicted_tokens_per_sec")),
        ))
    add("")
    add("| Round | Prompt | HTTP | finish | completion tokens | wall ms | server tok/s | wall tok/s | content | VRAM MiB max (during) | GPU util % max (during) |")
    add("|---|---|---|---|---|---|---|---|---|---|---|")
    for trial in direct.get("trials") or []:
        window = trial.get("nvidia_smi_during") or {}
        add("| %s | %s | %s | %s | %s | %s | %s | %s | `%s` | %s | %s |" % (
            fmt(trial.get("round")),
            fmt(trial.get("prompt_id")),
            fmt(trial.get("http_status")),
            fmt(trial.get("finish_reason")),
            fmt((trial.get("usage") or {}).get("completion_tokens")),
            fmt(trial.get("wall_ms")),
            _round3(trial.get("server_predicted_tokens_per_sec")),
            _round3(trial.get("wall_completion_tokens_per_sec")),
            (trial.get("content") or "").replace("|", "\\|").replace("\r", " ").replace("\n", " ")[:120],
            fmt((window.get("memory_used_mib") or {}).get("max")),
            fmt((window.get("utilization_gpu_pct") or {}).get("max")),
        ))
    add("")

    add("## Longer generation (steady-state tokens/second)")
    add("")
    add("One generation, `max_tokens=%s`, `temperature=0`, thinking disabled: prompt `%s`." % (
        _fmt((long_gen.get("request") or {}).get("max_tokens")),
        str(long_gen.get("prompt") or "").replace("|", "\\|"),
    ))
    add("")
    add("| HTTP | finish | completion tokens | wall ms | server predicted tok/s | server prompt tok/s | wall tok/s | VRAM MiB max | GPU util % max |")
    add("|---|---|---|---|---|---|---|---|---|")
    long_window = long_gen.get("nvidia_smi_during") or {}
    add("| %s | %s | %s | %s | %s | %s | %s | %s | %s |" % (
        fmt(long_gen.get("http_status")),
        fmt(long_gen.get("finish_reason")),
        fmt((long_gen.get("usage") or {}).get("completion_tokens")),
        fmt(long_gen.get("wall_ms")),
        _round3(long_gen.get("server_predicted_tokens_per_sec")),
        _round3(long_gen.get("server_prompt_tokens_per_sec")),
        _round3(long_gen.get("wall_completion_tokens_per_sec")),
        fmt((long_window.get("memory_used_mib") or {}).get("max")),
        fmt((long_window.get("utilization_gpu_pct") or {}).get("max")),
    ))
    add("")

    add("## Real AXIOM gateway - STRICT profile, GPU-backed `kind = \"llama_local\"` route")
    add("")
    gateway = strict.get("gateway") or {}
    add("- Ready report: `%s`" % json.dumps(gateway.get("ready_report")))
    add("- Model route: `%s`" % json.dumps(gateway.get("model_route")))
    add("- Config SHA256: `%s`" % fmt(gateway.get("config_sha256")))
    add("- `/v1/models`: `%s`" % json.dumps((gateway.get("models") or {}).get("body")))
    add("- Prompt: system `%s` + user `%s`, max_tokens=%s, temperature=0" % (
        STRICT_SYSTEM,
        STRICT_USER,
        strict.get("max_tokens"),
    ))
    add("")
    if strict.get("error"):
        add("AXIOM error: `%s`" % strict["error"])
        add("")
    add("| Trial | HTTP | released | withheld | strict template | finish | completion tokens | wall ms | tok/s (wall) | VRAM MiB max | GPU util % max |")
    add("|---|---|---|---|---|---|---|---|---|---|---|")
    for trial in strict.get("trials") or []:
        window = trial.get("nvidia_smi_during") or {}
        add("| %s | %s | %s | %s | %s | %s | %s | %s | %s | %s | %s |" % (
            fmt(trial.get("trial")),
            fmt(trial.get("http_status")),
            fmt(trial.get("released")),
            fmt(trial.get("guard_withheld")),
            fmt(trial.get("strict_template_released")),
            fmt(trial.get("finish_reason")),
            fmt((trial.get("usage") or {}).get("completion_tokens")),
            fmt(trial.get("wall_ms")),
            _round3(trial.get("wall_completion_tokens_per_sec")),
            fmt((window.get("memory_used_mib") or {}).get("max")),
            fmt((window.get("utilization_gpu_pct") or {}).get("max")),
        ))
    add("")
    strict_summary = strict.get("summary") or {}
    add("Summary: %s/%s HTTP 200; %s/%s released with the trusted STRICT template; withheld trials: %s; wall ms mean/p50 = %s/%s; completion tokens mean = %s." % (
        strict_summary.get("http_ok"),
        strict_summary.get("n"),
        strict_summary.get("strict_template_released"),
        strict_summary.get("n"),
        fmt(strict_summary.get("withheld_trials")),
        fmt((strict_summary.get("wall_ms") or {}).get("mean")),
        fmt((strict_summary.get("wall_ms") or {}).get("median_p50")),
        fmt((strict_summary.get("completion_tokens") or {}).get("mean")),
    ))
    add("")

    add("## GPU vs CPU baseline (descriptive)")
    add("")
    add("CPU baseline source: `%s` (CPU-only run generated %s; same host, same model/quant, official llama.cpp b13171 win-cpu-x64 build). The CPU numbers are copied from that committed report and were **not** re-measured here." % (
        fmt(cpu.get("source")),
        fmt(cpu.get("source_generated_utc")),
    ))
    add("")
    add("| Metric | GPU mean | CPU mean (source) | GPU/CPU ratio |")
    add("|---|---|---|---|")
    labels = {
        "direct_wall_ms_mean": "direct wall ms (thinking disabled)",
        "direct_server_tok_s_mean": "direct server tok/s",
        "strict_wall_ms_mean": "AXIOM STRICT wall ms",
        "strict_wall_tok_s_mean": "AXIOM STRICT wall tok/s",
    }
    for key, row in (comparison.get("rows") or {}).items():
        add("| %s | %s | %s | %s |" % (
            labels.get(key, key),
            _round3(row.get("gpu")),
            _round3(row.get("cpu")),
            _round3(row.get("ratio_gpu_over_cpu")),
        ))
    add("")
    add("Reading the ratio: for **latency** rows (wall ms) a GPU/CPU ratio below 1 means the GPU run was faster; for **throughput** rows (tok/s) a ratio above 1 means the GPU run was faster.")
    add("")
    add("The comparison is descriptive only: the CPU run used `-c 2048` and the GPU run `-c 4096`, the CPU direct summary includes its first request while the GPU summary excludes one documented warmup, and the runs are separate in time.")
    add("")

    add("## nvidia-smi samples")
    add("")
    add("Raw samples: `%s` (%s samples, ~%s s interval). WDDM memory is board-wide and includes desktop applications." % (
        sam.get("samples_file"),
        sam.get("sample_count"),
        sam.get("sampler_interval_s"),
    ))
    add("")
    add("| Window | n | VRAM used MiB mean/max | GPU util % mean/max | Power W mean/max | Temp C mean/max |")
    add("|---|---|---|---|---|---|")

    def add_window(label: str, window: dict) -> None:
        memory = window.get("memory_used_mib") or {}
        util = window.get("utilization_gpu_pct") or {}
        power = window.get("power_draw_w") or {}
        temp = window.get("temperature_c") or {}
        add("| %s | %s | %s / %s | %s / %s | %s / %s | %s / %s |" % (
            label,
            fmt(window.get("n")),
            fmt(memory.get("mean")),
            fmt(memory.get("max")),
            fmt(util.get("mean")),
            fmt(util.get("max")),
            fmt(power.get("mean")),
            fmt(power.get("max")),
            fmt(temp.get("mean")),
            fmt(temp.get("max")),
        ))

    add_window("idle after load", sam.get("idle_after_load") or {})
    add_window("all sampled windows (idle+direct+long+AXIOM)", (sam.get("all_samples_summary") or {}))
    for trial in direct.get("trials") or []:
        add_window("direct %s r%s" % (trial.get("prompt_id"), trial.get("round")), trial.get("nvidia_smi_during") or {})
    add_window("long 128-token generation", long_gen.get("nvidia_smi_during") or {})
    for trial in strict.get("trials") or []:
        add_window("AXIOM strict trial %s" % trial.get("trial"), trial.get("nvidia_smi_during") or {})
    add("")
    add("Sampling interval is ~0.2 s, so very short direct trials (tens of milliseconds) can contain zero samples; those windows are shown as `n/a` rather than extrapolated. The one-shot nvidia-smi query during hardware capture read %s MiB used immediately after load, while the steady-state idle window above read %s MiB mean; both are board-wide WDDM readings (desktop application usage and driver accounting vary)." % (
        fmt((hardware.get("vram_loading_delta") or {}).get("post_used_mib")),
        fmt(((sam.get("idle_after_load") or {}).get("memory_used_mib") or {}).get("mean")),
    ))
    add("")

    add("## Token-leak check on saved artifacts")
    add("")
    leak = report["token_leak_check"]
    add("- Files scanned: %s" % fmt(leak.get("files_scanned")))
    add("- API token found in saved logs/reports: **%s**" % fmt(leak.get("api_token_found")))
    add("- Admin token found in saved logs/reports: **%s**" % fmt(leak.get("admin_token_found")))
    add("")

    add("## UNVERIFIED / limitations")
    add("")
    for item in report["limitations"]:
        add("- " + item)
    add("")
    add("### Explicitly not verified / not claimed")
    add("")
    for item in report["unverified"]:
        add("- " + item)
    add("")

    add("## Exact commands used")
    add("")
    add("```text")
    for command in report.get("commands") or []:
        add(command)
    add("```")
    add("")

    add("## Evidence paths (captured output)")
    add("")
    for path in report.get("evidence_paths") or []:
        add("- `%s`" % path)
    add("")
    return "\n".join(lines) + "\n"


# ---------------------------------------------------------------------------
# main
# ---------------------------------------------------------------------------
def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="AXIOM GPU validation driver")
    parser.add_argument("--llama-url", required=True, help="llama-server base URL, e.g. http://127.0.0.1:18300")
    parser.add_argument("--startup-json", required=True, help="harness_startup.json written by run_gpu_validation.ps1")
    parser.add_argument("--label", default="windows-gpu")
    parser.add_argument("--direct-rounds", type=int, default=2)
    parser.add_argument("--strict-trials", type=int, default=3)
    parser.add_argument("--max-tokens", type=int, default=32)
    parser.add_argument("--long-max-tokens", type=int, default=128)
    parser.add_argument("--strict-max-tokens", type=int, default=256)
    parser.add_argument("--json-out", default="reports/gpu.json")
    parser.add_argument("--md-out", default="reports/gpu.md")
    args = parser.parse_args(argv)

    report = build_report(args)
    write_reports(report, args)
    # Re-scan including the just-written reports so the leak check covers them too.
    tokens = ["", ""]
    gateway = report.get("axiom_strict_gpu", {}).get("gateway", {})
    # Tokens are never stored in the report; re-read them from the (still present)
    # gateway tmp secret files when available.
    for index, name in ((0, "api.token"), (1, "admin.token")):
        secret = TMP / "strict-gpu" / ".axiom" / name
        if secret.is_file():
            try:
                tokens[index] = secret.read_text(encoding="ascii").strip()
            except OSError:
                pass
    scan_paths = [path for path in EVIDENCE.rglob("*") if path.is_file()]
    scan_paths += [REPORTS / "gpu.json", REPORTS / "gpu.md"]
    report["token_leak_check"] = scan_for_tokens(scan_paths, tokens)
    write_reports(report, args)

    status = report["status"]
    print("gpu_runtime_detected=%s" % status["gpu_runtime_detected"])
    print("cuda_offload=%s" % status["cuda_offload"])
    print("direct_llama_cpp_gpu=%s" % status["direct_llama_cpp_gpu"])
    print("axiom_strict_llama_local_gpu=%s" % status["axiom_strict_llama_local_gpu"])
    print("axiom_strict_released=%s" % status["axiom_strict_released"])
    print("direct_server_tok_s_mean=%s" % (report["direct_baseline_gpu"]["summary"].get("server_predicted_tokens_per_sec") or {}).get("mean"))
    print("long_server_tok_s=%s" % report["long_generation_gpu"].get("server_predicted_tokens_per_sec"))
    print("strict_wall_ms_mean=%s" % ((report["axiom_strict_gpu"]["summary"].get("wall_ms") or {}).get("mean")))
    print("reports=%s,%s" % (args.json_out, args.md_out))
    ok = all(
        status[key] == "VERIFIED"
        for key in ("gpu_runtime_detected", "cuda_offload", "direct_llama_cpp_gpu", "axiom_strict_llama_local_gpu")
    )
    return 0 if ok else 2


if __name__ == "__main__":
    sys.exit(main())
