# Contributing to Strata

Thanks for your interest! Bug reports, ideas and pull requests are welcome.

## Build and test

```bash
pwsh tools/check.ps1                     # on Windows: clippy with warnings as errors, then the tests
cargo run --release -- [PATH]
cargo test                               # elsewhere (Linux): the tests
```

There is no CI on GitHub: please make sure the checks pass before opening a pull request. The tests
include an audit of the repository itself (`tests/audit.rs`): no secret, no user folder, no GitHub
Actions workflow, a lock file that matches the manifest.

## Guidelines

- One focused change per pull request, on a `feat/` or `fix/` branch.
- Every user-visible label is written in English and needs its French text in `src/i18n_fr.rs`
  (tests check this: every label, also the ones handed to the interface through a variable, has French;
  an entry nothing shows any more is removed; the interface says "vous").
- Do not add third-party code, artwork or translation catalogues; everything in the repository must
  be original or under a compatible license.
- Never scan a whole drive from automated tests: use temporary directories.
- Do not attach screenshots or logs that contain personal data (user names, private paths).

## Reporting bugs

Use the issue templates. Include your Windows version, how the scan was started (GUI or `--cli`) and,
if possible, the steps to reproduce.
