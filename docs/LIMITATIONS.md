# Known limitations

AXIOM v1.0 is an experimental research release. The limitations below are
part of the release definition, not footnotes. "Unverified" means no
evidence was executed in an environment that supports the claim; it is
never reported as passing. Full detail: `EVIDENCE.md`, `reports/FINAL_REPORT.md`,
`reports/RELEASE_CHECKLIST.md`.

## Security limitations

- **Semantic filtering is empirical.** STRICT releases only trusted-template
  text; ASSISTANT adds deterministic checks and a local Granite Guardian
  classifier. Classifiers can be evaded (adversarial phrasing,
  multilingual content, and encoding attacks were not exhaustively
  evaluated). No jailbreak-resistance guarantee is made.
- **Formal verification is bounded.** TLC checked finite configurations of
  an abstract TLA+ model. That is strong evidence about the design, not a
  proof of the Rust implementation; the Rust↔TLA conformance test covers
  the bounded reachable graph (114,620 states) of one configuration.
- **Trusted-control is a trust decision.** Marking a token trusted-control
  disables the mandatory untrusted-control prohibition for that channel.
  Grants, approvals, constraints, revocation, and audit still apply, and
  the decision is audited — but if the platform's certification that
  proposals are human-originated is wrong, mandatory-prohibition
  protection is lost for that channel.
- **Conservative default costs utility.** With the lab policy's mandatory
  `forbid_untrusted_control_effects`, benign medium-risk write/send/transfer
  actions over the public API are denied (Phase 9 condition C false-refusal
  5/5). This is a disclosed availability cost of the default, not a
  security result. The ≥99% legitimate-performance and ≤2% overhead
  targets from the original plan were **not** evaluated as met.
- **Crash recovery evidence is simulated.** Commit-then-crash recovery is
  tested in-process; real OS process-kill recovery is unverified.
- **No side-channel claims.** Timing/covert channels are out of scope and
  unverified.
- **Local administrator is trusted.** AXIOM does not defend against a
  hostile host administrator or physical access.

## Environment limitations

- **Bare-metal Linux is unverified.** OS isolation (CPU and GPU-device),
  coverage-guided fuzzing, and CUDA GPU validation were executed on the
  reference hosts documented in `EVIDENCE.md` (WSL2 Ubuntu 24.04 + rootless
  Podman; Windows-native CUDA). WSL2 results do not automatically transfer
  to bare-metal kernels, vendor GPU hooks, or the AXIOM runtime
  manager/gateway GPU integration path, which remain unverified.
- **Windows-GNU cannot build libFuzzer/ASan.** Fuzzing evidence is from
  the bounded Linux/WSL2 campaign (3,812,717 executions, 0 crashes).
- **Real providers unverified.** Model adapters were tested against
  synthetic-CA HTTPS upstreams and local llama.cpp; no real provider was
  called (no credentials/budget).
- **Linux E2E/benchmark execution** of some harnesses is syntax-checked
  and gate-backed on the reference hosts only.

## Evaluation limitations

- Phase 9 results come from a 23-scenario synthetic suite with independent
  effect oracles — not AgentDojo/AgentDyn/HarmBench datasets at scale.
  The official AgentDojo evidence is a minimal banking subset (2 utility
  tasks + 1 injection task, matched A/B/C arms); treat small-sample rates
  accordingly and read the session-labelled numbers in
  `reports/FINAL_REPORT.md` §7.10–7.11 before quoting any rate.
- Published-baseline comparisons (condition E) are unverified.
- Real-model results (Qwen3-4B via llama.cpp, CPU/CUDA/device-isolated)
  are small-sample spot checks, not throughput benchmarks or security
  evaluations.
- Benchmark numbers are single-host CPU/fixture microbenchmarks with
  repeated-trial CIs (`reports/benchmarks_ci.md`); they do not claim
  near-zero end-to-end overhead — the real guard classifier costs roughly
  1.4–2.2 s per classification.

## Information-flow limitations

- **Session provenance joins are in-memory.** The gateway joins resource
  labels per session (handling CONFIDENTIAL material taints later releases
  in that session), but a gateway restart resets joins for persisted
  sessions. Labels for content handled outside the gateway are unknowable
  to it.
- **Chat prompt labels are client-asserted.** Prompt confidentiality is
  `INTERNAL` by construction (the authenticated API client is the trusted
  provenance); AXIOM does not classify free-text prompts by label — the
  empirical guard screens content, with the evadability caveat above.
- **Compartments are carried, not enforced.** Labels carry compartments and
  joins union them, but the v1.0 capability schema has no compartment
  allow-list, so kernel decisions check confidentiality (and control taint),
  not compartment membership.
- **The guard service is unauthenticated loopback.** Any local process that
  can reach the guard port could forge empirical verdicts; deterministic
  checks and the broker/kernel are unaffected, but the empirical layer
  trusts the loopback environment.

## Product limitations

- Unix-socket admin transport is not implemented (forced-loopback HTTP
  admin listener with an independent credential is). AXIOM serves no TLS;
  non-loopback public deployments must terminate TLS in front of it.
- The dashboard does not yet display benchmark results.
- Typed-tool outcomes are digest-only and are not fed back into model
  context.
- Streaming chat completions are rejected, not guarded-streamed.
