# cargo-fuzz targets (AXIOM)

Fuzz targets for the parser boundaries of the trusted core:

| Target | Boundary exercised |
|---|---|
| `action_proposal` | Strict JSON deserialization of `ActionProposal` / `Action`, cross-field validation, canonical encoding and digesting. |
| `policy_toml` | TOML policy parsing + validation (`ValidatedPolicy::load_str`), including malformed/oversized documents. |

## How to run

These targets build with `cargo-fuzz` on a host that provides a libFuzzer runtime:

* **Linux** (Ubuntu 24.04 reference, any supported stable/nightly rustup):

  ```bash
  cargo install cargo-fuzz --locked
  cargo +nightly fuzz run action_proposal -- -max_total_time=300
  cargo +nightly fuzz run policy_toml    -- -max_total_time=300
  ```

* **Windows**: requires the **MSVC** Rust toolchain plus Visual Studio Build
  Tools (`link.exe`). `libfuzzer-sys` on Windows uses MSVC-specific pragmas and
  address-sanitizer support that is not available for the `*-pc-windows-gnu`
  target.

## Status on the current development host (disclosed)

The development host is `x86_64-pc-windows-gnu` with **no MSVC linker**. Exact
observed failures:

1. `cargo fuzz run` (default ASan): `error: address sanitizer is not supported
   for this target`.
2. `cargo fuzz run --sanitizer none`: `libfuzzer-sys` C++ shim fails to compile
   because `FuzzerExtFunctionsWindows.cpp` uses MSVC `__pragma`:
   `expected constructor, destructor, or type conversion before '(' token`.

Therefore `reports/gates.json` records the `fuzz-smoke` gate as **BLOCKED**
(host toolchain limitation), never as passing. The targets are committed so
they can run on Linux/MSVC CI or WSL2.

As an interim *executable* parser-robustness check on this host, the
`parser-robustness` gate runs the deterministic/property-based mutation suites
in `axiom-core/tests/properties.rs` and `axiom-policy/tests/properties.rs` with
`PROPTEST_CASES=5000` (arbitrary JSON, arbitrary policy TOML, truncations and
mutations of valid documents). Those are randomized tests, not coverage-guided
fuzzing; they are reported separately and do not substitute for fuzzing.
