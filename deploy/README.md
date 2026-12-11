# Local runtime deployment (rootless Podman reference)

Status: **CPU-first reference design implemented in `axiom-runtime`; real
OS-isolation evidence is BLOCKED on the current Windows development host.**
This directory is the deployment/runbook area. It does not contain a pinned
container image digest yet (see "Open items" — no fabricated pins).

## Isolation contract (must hold for every local inference container)

| Property | Required value | Verified by |
|---|---|---|
| Container engine | rootless Podman on Linux (Ubuntu 24.04 reference) | `podman info` rootless probe |
| Image | pinned by `@sha256:<64 hex>` digest | spec validation + pin file (open item) |
| Root filesystem | read-only | `--read-only` + inspect `ReadonlyRootfs` |
| Network | none | `--network none` + inspect + in-container interface probe |
| Capabilities | all dropped | `--cap-drop ALL` + inspect + `CapEff == 0` |
| Privilege escalation | no-new-privileges | `--security-opt no-new-privileges` + inspect |
| Syscall filter | seccomp profile | `--security-opt seccomp=<profile>` + inspect |
| PID limit | bounded (`--pids-limit`) | inspect `PidsLimit` |
| Memory | bounded, no swap growth (`--memory`, `--memory-swap` equal) | inspect |
| CPU | bounded (`--cpus`) | inspect `NanoCpus` |
| User | dedicated non-root UID | `--user` + inspect `Config.User` |
| Model weights | read-only file mount only | mount allow-list |
| IPC | one dedicated socket directory (read-write) | mount allow-list |
| Ambient credentials | none (scrubbed environment, no `--env`) | inspect env allow-list check |
| Host home / engine socket / devices | never mounted (CPU mode); GPU only explicit devices | validation + inspect |
| GPU | explicit `nvidia.com/gpu=<index>` only; **UNVERIFIED** until dedicated isolation tests pass on the target host | separate gate |

The runtime **fails closed** if Podman is missing/rootful, if the model weights
or seccomp profile are absent, if engine inspection does not match the
contract, or if the inference socket does not appear. There is no fallback to
an unrestricted subprocess.

## Running the isolation test (Linux only)

```bash
export AXIOM_ISOLATION_TEST_IMAGE='registry.example/axiom-test@sha256:<digest>'
export AXIOM_SECCOMP_PROFILE=/path/to/verified-seccomp.json
bash scripts/os_isolation_test.sh
```

The script exits `2` (BLOCKED) when the environment is not available (no
rootless Podman, missing pinned image/profile), `1` on a failed isolation
property, and `0` only when all probes and the engine-inspection checks pass.
On this Windows development host the `os-isolation` gate is reported BLOCKED
and never as passing.

## Open items (must stay disclosed until resolved)

1. **Container image pin.** A pinned image digest (base distro + llama.cpp
   build) has not been produced/verified on a Linux build host yet. Until then
   the isolation script requires the operator to pass a digest-pinned image and
   no digest is claimed.
2. **llama.cpp IPC.** The runtime assumes a llama.cpp server build supporting a
   Unix-domain socket (`--unix-socket`) inside the container, mounted through
   the single IPC directory. This flag/version must be verified against the
   pinned llama.cpp release before local inference can be reported as working;
   it is currently **UNVERIFIED**.
3. **GPU isolation.** `nvidia.com/gpu=<index>` device exposure is implemented
   as opt-in but has not been verified on the RTX 4070 SUPER host; GPU
   isolation remains UNVERIFIED and CPU mode is the portable reference.
4. **Local admin caveat.** A local administrator, or a user who can replace the
   model weights or the runtime binary, can remove or weaken AXIOM. The runtime
   does not claim to defend against that. Hardware attestation is an optional
   research track, not a guarantee.
