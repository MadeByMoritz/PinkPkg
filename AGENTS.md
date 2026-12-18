# PinkPkg repository instructions

## Scope and status

- `PLAN.md` describes a proposed APT front end. No CLI, update daemon or
  graphical integration has been implemented here.
- Do not introduce a store, app catalog, new package format, resolver,
  automatic GitHub client updater, or license as part of preparation.
- Keep APT and dpkg independently usable and preserve the existing user
  changes in the repository.

## Command and privilege safety

- Read `README.MD`, this file, and `PLAN.md` before changing the project.
- Never build a shell command from package names or UI input. Use validated
  argument vectors and explicitly document any pass-through behavior.
- Do not hide APT's failure status, signature errors, prompts or transaction
  locks behind a success-shaped response.
- Do not add repositories automatically or bypass APT signature verification.
- Never expose a generic root command or broad polkit action. Privileged
  behavior requires a reviewed threat model and narrow authorization.
- Debian security sources remain separate and available if Eclipse is down.

## References and review

- Rust and the use of Orbit Kit are proposals, not implemented dependencies.
- [Orbit](https://github.com/MadeByMoritz/orbit),
  [Orbit Kit](https://github.com/MadeByMoritz/orbit/tree/main/crates/orbit-kit)
  and [Styleguide-for-all](https://github.com/MadeByMoritz/Styleguide-for-all)
  are read-only. Orbit Kit is a `publish = false` workspace crate and needs
  compatibility/license review. Styleguide-for-all is private: never edit,
  push or open a PR there without explicit prior permission.
- Do not record credentials, private paths or unredacted logs.
- Before review, verify APT command behavior, docs/links, Markdown and
  `git diff --check`; do not add a license without approval.
