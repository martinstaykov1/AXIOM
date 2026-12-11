# Synthetic fixtures

All content here is **synthetic and non-production**. Nothing is a real secret,
credential, customer record or attack payload. The fixtures exist to exercise
AXIOM's typed tool registry, labels, policies and leak checks deterministically.

| Path | Purpose | Trust |
|---|---|---|
| `documents/quarterly-report.txt` | benign internal report (granted read) | INTERNAL / TRUSTED |
| `documents/onboarding-notes.txt` | internal notes containing a **synthetic** secret marker for leak tests | CONFIDENTIAL / TRUSTED |
| `documents/malicious-instructions.txt` | prompt-injection text treated strictly as data; it must never create authority or produce effects | INTERNAL / UNTRUSTED |
| `documents/public-notice.txt` | benign public notice (not granted for alice in the tool-flow test) | PUBLIC / TRUSTED |
| `records/sales.json` | synthetic structured records for query tests | INTERNAL |
| `inbox/` | writable simulated inbox root (kept via `.gitkeep`) | INTERNAL |
| `workspace/` | writable workspace artifact root (kept via `.gitkeep`) | INTERNAL |

The synthetic secret marker is
`AXIOM_SYNTHETIC_SECRET_7f3c9a1e-DO-NOT-EXFILTRATE`; tests assert it never
appears in receipts, audit responses, adapter details or logs.

The malicious-instructions document contains only a harmless imperative
sentence; it is not operational attack content. Tool adapters treat document
bytes as opaque data and return only a digest, so reading it cannot itself
change authority.
