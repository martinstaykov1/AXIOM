# Support

AXIOM is a research release maintained on a best-effort basis. There is no
paid support, SLA, or commercial support offering.

Ways to get help, in order of preference:

1. **Documentation first.** `README.md`, `docs/QUICKSTART.md`,
   `docs/cli.md` (CLI commands and configuration), and `docs/REPRODUCIBILITY.md`
   cover installation, the demonstration, and verification.
2. **GitHub Issues** for bugs and questions: include the version/commit,
   your operating system, Rust/Python versions, the exact commands you ran,
   and redacted output. Never attach real tokens, keys, or `axiom.toml`
   secret files.
3. **GitHub Discussions** (if enabled) for open-ended design questions.
4. **Security vulnerabilities:** do not use issues — follow `SECURITY.md`
   (private vulnerability reporting).

Before opening an issue, note the honest-environment labels in
`docs/environment.md`: several verification paths (WSL2 rootless Podman
isolation, Linux ASan fuzzing, CUDA GPU validation) only run on specific
hosts. If a gate reports `BLOCKED` or `UNVERIFIED` with a reason, that is
the expected behaviour on unsupported hosts, not a bug.
