# AXIOM TLA+ model-checking results

Generated: 2026-12-12T11:29:21.4272515Z  
Commit: `ed5a771d4920a6d078e2d802acdf5e455b3b20cc`  
Java: openjdk version "21.0.13.1" 2026-11-17 LTS (bundled .tools JDK)  
tla2tools.jar SHA-256: `936a262061c914694dfd669a543be24573c45d5aa0ff20a8b96b23d01e050e88`  
Overall: **PASS**  

| Run | Expectation | Result | States generated | Distinct | Depth | Time (s) |
|---|---|---|---|---|---|---|
| small-correct | pass | **PASS** | 883549 | 114620 | 21 | 11.42 |
| dual-correct | pass | **PASS** | 18003199 | 1509716 | 22 | 49.64 |
| mutant-no-shutdown | fail | **PASS** | 615 | 256 | 6 | 8.82 |
| mutant-no-revocation | fail | **PASS** | 966 | 342 | 7 | 8.88 |
| mutant-ignore-uses | fail | **PASS** | 4448 | 1165 | 8 | 8.94 |
| mutant-ignore-label | fail | **PASS** | 2391 | 691 | 7 | 8.87 |
| mutant-self-grant | fail | **PASS** | 57 | 48 | 4 | 9.02 |
| mutant-unauthorized-policy-change | fail | **PASS** | 26 | 23 | 3 | 8.8 |
| mutant-skip-receipt | fail | **PASS** | 626 | 235 | 6 | 8.85 |
| mutant-replay-uncertain | fail | **PASS** | 4630 | 1200 | 8 | 9.02 |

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
