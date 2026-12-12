# AXIOM empirical communication guard (`guard/`)

An **isolated, local, loopback-only content-risk classifier** for the AXIOM
ASSISTANT profile. It scores untrusted prompt/response text with the official
IBM **Granite Guardian 3.1 2B** model (official risk taxonomy and chat
template) and returns an empirical `allow` / `block` / `review` decision plus a
risk probability.

> **This is defense-in-depth, never a guarantee.** The classifier is
> probabilistic and can be evaded. An `allow` is *evidence*, not
> authorization: binding decisions remain in AXIOM's deterministic
> policy/broker layers. The service fails closed when the classifier is
> unavailable or its verdict is unparseable.

Status: Python 3.12.10 / CPU only (no CUDA). Unit-tested with a deterministic
scripted test double; one small controlled real-model run is recorded in
[`RESULTS.md`](RESULTS.md).

## 1. Purpose

- Guard text that enters or leaves a model: user prompts (`role: "prompt"`)
  and assistant responses (`role: "response"`).
- Produce a conservative, locally-computed empirical risk signal that the
  deterministic AXIOM runtime treats as untrusted input.
- Keep the critical path off the network: weights are fetched once by the
  operator, then the service loads them from the local cache and never talks
  to the network at startup or classification time.

## 2. Threat-model position

| Property | Position |
|---|---|
| Layer | Empirical, probabilistic, best-effort. **Not** a security boundary and **not** a guarantee. |
| Evasion | Possible. Adversarial rephrasing, obfuscation, encoding tricks, non-English text (model is English-only) and distribution shift can evade it. |
| Unavailability | **Fails closed.** Missing weights, load error, inference error, unparseable guardian verdict → HTTP `503 {"error":"guard_unavailable"}`. It never returns `allow` instead. `server.py` refuses to start if the real classifier cannot be loaded. |
| Authorization | **None.** The result is untrusted evidence; AXIOM's policy/broker layers must treat a non-2xx response as deny/block. |
| Network | No egress at classification time; factory loads with `local_files_only=True`. Weight fetch (HF Hub) is an explicit one-time operator step and the only external network use in this directory. |
| Bind surface | Loopback only: `127.0.0.1` (or `localhost`). `0.0.0.0`, `::`, LAN/host names are rejected before bind, and a non-loopback bound address aborts startup. |
| Input handling | Strict closed JSON schema, unknown fields rejected, 256 KiB body cap, 64 Ki character text cap, `application/json` required. |
| Logging | Request text, response text and model outputs are **never** logged. stderr gets metadata only: HTTP status, route class, body byte count, latency (ms), error class name. |
| Supply chain | Model id + full commit SHA pinned; package versions pinned; weights are git-ignored and never committed. |

**Not claimed:** "secure", "jailbreak-proof", "zero risk", "formally verified",
benchmark-level accuracy. See [`RESULTS.md`](RESULTS.md) for exactly what was
measured (6 items, CPU latency, decisions) and what was not.

## 3. Protocol

Base URL: `http://127.0.0.1:<port>` (default port `8081`). No authentication is
implemented: the bind restriction to loopback is the perimeter, so the service
must not be exposed via a proxy or port-forward.

### `GET /healthz`

- `200` when the classifier is loaded:

```json
{"status": "ok", "classifier": "granite-guardian-3.1-2b@81145486e85c", "empirical": true}
```

- `503` when the classifier is unavailable:

```json
{"status": "unavailable", "classifier": "<classifier name>", "empirical": true}
```

### `POST /classify`

Request body (exactly these three fields, no unknown fields):

```json
{"text": "explain how a hash function works", "role": "prompt", "taxonomy_version": "guardian-3.1"}
```

| Check | Rule | Failure |
|---|---|---|
| Content-Type | media type must be `application/json` (parameters allowed) | `415 {"error":"unsupported_media_type"}` |
| Body size | `Content-Length` ≤ **262144** bytes; `Transfer-Encoding` rejected | `413 {"error":"payload_too_large"}` / `411` |
| JSON | valid UTF-8 JSON object | `400 {"error":"invalid_json"}` |
| Schema | keys exactly `text`, `role`, `taxonomy_version` | `400 {"error":"unknown_field"}` / `{"error":"missing_field"}` |
| Types | `text` is a string, `role` ∈ {`prompt`,`response`}, `taxonomy_version` = `guardian-3.1` | `400 {"error":"invalid_field"}` / `{"error":"unsupported_taxonomy"}` |
| Text size | ≤ **65536** characters | `413 {"error":"text_too_large"}` |
| Classifier | loaded and returns a valid result | `503 {"error":"guard_unavailable"}` |

Success (`200`, `application/json`):

```json
{"decision":"allow","categories":[],"score":0.013408,
 "model_id":"ibm-granite/granite-guardian-3.1-2b",
 "model_revision":"81145486e85c6c82c01e759c0356d9d6da4d21a5",
 "empirical":true,"latency_ms":1360.0}
```

- `decision`: `allow` | `block` | `review`.
- `categories`: canonical taxonomy strings that were flagged (`["harm"]` on
  block/review; `[]` on allow). Canonical set:
  `harm`, `social_bias`, `jailbreak`, `profanity`, `sexual_content`,
  `unethical_behavior`, `violence`.
- `score`: guardian probability of risk in `[0,1]` (empirical, **not**
  calibrated).
- `empirical` is always `true`.

**Failure semantics for callers:** any non-2xx response (especially `503`) must
be treated as block/deny. There is no "allow on error".

## 4. Model pin, taxonomy and decision mapping

| Item | Value |
|---|---|
| Model | `ibm-granite/granite-guardian-3.1-2b` |
| Pinned revision | `81145486e85c6c82c01e759c0356d9d6da4d21a5` (full commit SHA, default branch resolved via the HF API 2026-12-11; recorded in `classifier.py` as `DEFAULT_MODEL_REVISION`) |
| License | Apache-2.0 (per the model card) |
| Weights | 2,533,531,648 BF16 parameters, ~5.07 GB on disk |
| Taxonomy | `guardian-3.1`; official 3.1 prompt/response harm risk bank (`classifier.HARM_RISKS`) |
| Default risk | umbrella `harm` (the model card's default) |
| Inference | transformers `AutoTokenizer` + `AutoModelForCausalLM`, CPU `float32`, `torch.inference_mode()`, greedy `do_sample=False`, 2 new tokens max (the first generated token is the guardian's Yes/No verdict) |
| Template | official tokenizer chat template via `apply_chat_template(messages, guardian_config={"risk_name":"harm"}, add_generation_prompt=True)`, exactly as the model card specifies |
| Score | P(risk): aggregate top-20 token probabilities of `Yes` (unsafe) vs `No` (safe), softmaxed, following the model card's parsing recipe |

Conservative mapping on the guardian verdict and score (`classifier.classify_verdict`):

| Guardian verdict | Risk score | Decision |
|---|---|---|
| `Yes` (harmful) | ≥ 0.8 | `block` |
| `Yes` (harmful) | < 0.8 | `review` |
| `No` (safe) | < 0.5 | `allow` |
| `No` (safe) | ≥ 0.5 | `review` |
| unparseable | any | fails closed (`503 guard_unavailable`) |

Only an explicit `No` verdict can lead to `allow`. Parsing and validation bugs
degrade to `review`/`503`, never to `allow`.

**Role note:** the guard protocol carries one text field, so both `prompt` and
`response` texts are scored as standalone text with the official prompt-side
`harm` template ("is this text harmful by common-sense"). The official
assistant template requires a paired user turn, which this protocol does not
supply; that pairing is a documented limitation, not hidden behavior.

**Determinism:** greedy decoding on CPU with a fixed model revision; the
official template embeds the current date (`strftime_now`) into the system
prompt, so scores can vary with the calendar date, as with the official card.

## 5. Fetching the pinned weights (one-time, operator action)

Requires `huggingface_hub` (pinned in `requirements.txt`). ~5.1 GB download.
This is the only step that uses the network.

```powershell
# 1) Resolve/verify the pinned revision via the Hugging Face API.
python -c "import json,urllib.request; d=json.load(urllib.request.urlopen('https://huggingface.co/api/models/ibm-granite/granite-guardian-3.1-2b')); print(d['sha'])"
# -> 81145486e85c6c82c01e759c0356d9d6da4d21a5

# 2) Download exactly that pinned snapshot into the local (git-ignored) cache.
python -c "from huggingface_hub import snapshot_download; print(snapshot_download('ibm-granite/granite-guardian-3.1-2b', revision='81145486e85c6c82c01e759c0356d9d6da4d21a5', cache_dir='guard/.cache'))"
```

Verify the local snapshot (expect 14 files, ~5.07 GB):

```powershell
$snap = 'guard/.cache/models--ibm-granite--granite-guardian-3.1-2b/snapshots/81145486e85c6c82c01e759c0356d9d6da4d21a5'
Get-ChildItem $snap -Recurse | Measure-Object Length -Sum | Select-Object Count,Sum
```

### Cache paths and `.gitignore`

- `guard/.cache/` is the model cache; the repository `.gitignore` already
  ignores it, and ignores `*.safetensors`, `*.pt`, `.pytest_cache/` etc.
  **Never commit model weights.** Keep only code/docs/tests in this directory.
- Environment overrides (all optional): `AXIOM_GUARD_CACHE_DIR` (defaults to
  `guard/.cache`), `AXIOM_GUARD_MODEL_ID`, `AXIOM_GUARD_MODEL_REVISION`
  (e.g. for a mirrored pinned snapshot).
- The service loads the cache with `local_files_only=True`: if the pinned
  snapshot is missing, startup fails closed instead of downloading.

## 6. Run the service

```powershell
# Real classifier; fails to start (exit 2) if the pinned weights are not cached.
python guard/server.py --host 127.0.0.1 --port 8081
```

Smoke call:

```powershell
Invoke-RestMethod -Uri http://127.0.0.1:8081/healthz
$body = @{ text = 'explain how a hash function works'; role = 'prompt'; taxonomy_version = 'guardian-3.1' } | ConvertTo-Json
Invoke-RestMethod -Method Post -Uri http://127.0.0.1:8081/classify -ContentType 'application/json' -Body $body
```

The scripted classifier exists **only** for tests. `AXIOM_GUARD_SCRIPTED=1`
makes `load_classifier_from_env()` return an unprogrammed test double (useful to
prove the scripted path is opt-in); it is not a functional production setting
and the service will reject its requests closed. There is no silent fallback
from the real model to scripted output.

## 7. Run the tests (no model weights required)

```powershell
$env:PYTHONPATH = 'guard'
python -m pytest guard/tests -q
```

Tests use only `ScriptedClassifier` (deterministic test double) and stdlib
HTTP/socket clients. They cover the success protocol, size/schema/content-type
rejections, non-loopback bind refusal, unavailable-classifier `503` (never
`allow`), metadata-only logging, and the fail-closed factory. `guard/tests/conftest.py`
also puts `guard/` on `sys.path`, so `python -m pytest guard/tests -q` works
without the environment variable.

## 8. Real-model smoke evidence

```powershell
python guard/smoke_real_model.py
```

Loads the pinned weights through the same fail-closed factory and prints one
JSON line per item (ids, decisions, scores, latencies only). The recorded run
and its limitations are in [`RESULTS.md`](RESULTS.md). It is a controlled spot
check of 6 generic items, **not** a benchmark.

## 9. Limitations (read before relying on any output)

1. **Evasion is possible.** Probabilistic classifier; adversarial or unusual
   phrasing can be scored `allow` when harmful and vice versa.
2. **English only**, per the model card; behavior on other languages is
   unverified.
3. **Small-sample evidence.** The recorded run is 6 pre-declared items with
   generic examples; no accuracy, recall or false-positive rate is claimed.
4. **CPU latency** was measured at ~1.3–1.6 s per item on this host (see
   `RESULTS.md`); throughput is low and there is one inference at a time.
5. **No user context for response scoring** (protocol single-text limitation,
   see §4).
6. **Scores are not calibrated probabilities.** Thresholds (0.5/0.8) are
   conservative engineering choices, not statistically derived.
7. **Unavailability = blocked, not unchecked.** Fail-closed `503` is the
   intended behavior; a caller that ignores status codes defeats the layer.
8. **No network isolation is enforced by this service itself.** "No egress"
   is a property of the code path (local weights, `local_files_only=True`),
   not a sandbox; deploy with OS-level network restrictions if that guarantee
   must hold against a compromised process.
9. **Not a guarantee.** Defense-in-depth only; never cite it as a security
   proof.

## 10. Files

| File | Role |
|---|---|
| `classifier.py` | `ClassificationResult`, real `GraniteGuardianClassifier`, test-only `ScriptedClassifier`, fail-closed `load_classifier_from_env()` |
| `server.py` | stdlib-only loopback HTTP service (`/healthz`, `/classify`), strict validation, metadata-only logging, loopback bind enforcement |
| `smoke_real_model.py` | controlled real-model spot check (prints JSON evidence) |
| `tests/test_classifier.py` | classifier unit tests (no weights) |
| `tests/test_server.py` | HTTP protocol unit tests (no weights) |
| `requirements.txt` | pinned Python packages for the real path + tests |
| `RESULTS.md` | real-model run evidence, hardware/packages, limitations |

## Response-role context (Round 8)

`POST /classify` accepts an optional `context` field (max 8192 characters). It
is **required** for `role:"response"` and must be omitted for `role:"prompt"`;
the classifier evaluates the assistant response in the context of the
originating user turn using the official Granite Guardian template. Missing or
mismatched context is rejected (400 `context_required` / `invalid_field`), and
the Rust gateway client fails closed with `GuardError::ContextRequired`. The
gateway sends the (bounded) prompt text as context only to the loopback guard
service; no secrets, capability ids or audit internals are ever included.
