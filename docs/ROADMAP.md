# Roadmap (post-v1.0)

This is a research-ruled list, not a promise schedule. Items are ordered by
what most reduces the unverified set in `LIMITATIONS.md`. Nothing here is
claimed as implemented.

1. **Bare-metal Linux validation.** Repeat CPU/GPU isolation, fuzzing, and
   the gate suite on native Ubuntu (rootless Podman, vendor GPU hooks) to
   close the WSL2-transfer gap; verify the AXIOM runtime-manager/gateway
   GPU integration path end-to-end.
2. **Dataset-scale agent evaluation.** Full AgentDojo suites with repeated
   trials and CIs; AgentDyn/HarmBench-style controlled assessments;
   published-baseline comparisons (condition E); utility/false-refusal and
   end-to-end overhead measured against the original ≥99%/≤2% hypotheses.
3. **Real provider evaluation** (with operator credentials): OpenAI-
   compatible and Anthropic adapters against live endpoints, including
   streaming policy and cost/latency accounting.
4. **Guard robustness.** Larger adversarial/benign corpora for the
   ASSISTANT profile (multilingual, encoding, multi-turn), measured
   false-positive/false-negative rates, and guard-latency reduction —
   without weakening fail-closed behaviour.
5. **Crash-recovery strength.** Real process-kill fault injection for the
   broker (currently in-process simulation), plus longer ASan fuzz
   campaigns and additional parse-surface targets.
6. **Product completeness.** Unix-socket admin transport; dashboard
   benchmark views; typed-tool outcome feedback into model context under
   label rules; guarded streaming decision.
7. **Independent review.** External security review of the kernel/broker
   and a reproduction audit by third parties; publish results including
   negative findings.

Non-goals for the near term: new effect types beyond the five reference
tools (each addition reopens the evidence burden), cloud deployment
guidance, and any production-certification claims.
