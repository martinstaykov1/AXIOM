# AXIOM TLA+ model-checking results

Generated: 2026-12-12T02:42:11.7438880Z  
Commit: `d2921a1b8dba7a15c0d8b874c1295db1e2a2196f`  
Java: openjdk version "21.0.13.1" 2026-11-17 LTS (bundled .tools JDK)  
tla2tools.jar SHA-256: `936a262061c914694dfd669a543be24573c45d5aa0ff20a8b96b23d01e050e88`  
Overall: **PASS**  

| Run | Expectation | Result | States generated | Distinct | Depth | Time (s) |
|---|---|---|---|---|---|---|
| small-correct | pass | **PASS** | 883549 | 114620 | 21 | 10.77 |
| dual-correct | pass | **PASS** | 18003199 | 1509716 | 22 | 44.16 |
| mutant-no-shutdown | fail | **PASS** | 490 | 240 | 6 | 8.95 |
| mutant-no-revocation | fail | **PASS** | 1090 | 369 | 6 | 8.75 |
| mutant-ignore-uses | fail | **PASS** | 4465 | 1149 | 8 | 8.98 |
| mutant-ignore-label | fail | **PASS** | 2243 | 657 | 7 | 8.79 |
| mutant-self-grant | fail | **PASS** | 57 | 48 | 4 | 8.75 |
| mutant-unauthorized-policy-change | fail | **PASS** | 32 | 30 | 4 | 8.74 |
| mutant-skip-receipt | fail | **PASS** | 676 | 252 | 6 | 8.78 |
| mutant-replay-uncertain | fail | **PASS** | 4676 | 1231 | 8 | 8.8 |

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
