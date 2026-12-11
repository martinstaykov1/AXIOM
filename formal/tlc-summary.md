# AXIOM TLA+ model-checking results

Generated: 2026-12-11T21:57:23.0589543Z  
Commit: `b1468da9d694d9348ef623d579fff100f9f61153`  
Java: openjdk version "21.0.13.1" 2026-11-17 LTS (bundled .tools JDK)  
tla2tools.jar SHA-256: `936a262061c914694dfd669a543be24573c45d5aa0ff20a8b96b23d01e050e88`  
Overall: **PASS**  

| Run | Expectation | Result | States generated | Distinct | Depth | Time (s) |
|---|---|---|---|---|---|---|
| small-correct | pass | **PASS** | 883549 | 114620 | 21 | 10.89 |
| dual-correct | pass | **PASS** | 18003199 | 1509716 | 22 | 44.61 |
| mutant-no-shutdown | fail | **PASS** | 420 | 214 | 6 | 8.77 |
| mutant-no-revocation | fail | **PASS** | 896 | 338 | 6 | 8.77 |
| mutant-ignore-uses | fail | **PASS** | 4438 | 1162 | 8 | 8.81 |
| mutant-ignore-label | fail | **PASS** | 2190 | 634 | 7 | 8.79 |
| mutant-self-grant | fail | **PASS** | 57 | 48 | 4 | 8.74 |
| mutant-unauthorized-policy-change | fail | **PASS** | 32 | 30 | 4 | 8.74 |
| mutant-skip-receipt | fail | **PASS** | 611 | 258 | 6 | 8.76 |
| mutant-replay-uncertain | fail | **PASS** | 4086 | 1082 | 8 | 8.79 |

## Non-vacuity coverage (correct configurations)

### small-correct

| Action | Transitions |
|---|---|
| CreateSession | 12 |
| Approve | 19136 |
| Execute | 320 |
| RevokeSession | 32904 |
| EmergencyStop | 56954 |
| AdvanceTime | 48176 |
| PolicyUpdate | 33266 |
| Recover | 60048 |
| FinalizeIntent | 60048 |

### dual-correct

| Action | Transitions |
|---|---|
| CreateSession | 35376 |
| Approve | 258080 |
| Execute | 2676 |
| RevokeSession | 938228 |
| EmergencyStop | 745516 |
| AdvanceTime | 623748 |
| PolicyUpdate | 328396 |
| Recover | 448956 |
| FinalizeIntent | 448956 |

## Scope and limitations

- TLC is a finite-state model checker: these results are bounded evidence about the abstract design, not a proof of the Rust implementation.
- Correct configurations exhaustively explore the bounded state space reachable under the model constants (Config/Mode chosen in each cfg).
- Mutant configurations intentionally remove one enforcement check; each must produce the corresponding invariant counterexample, otherwise the invariant would be vacuous.
- Non-vacuity: the required actions must have non-zero transition coverage in the correct configurations.
