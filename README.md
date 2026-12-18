# PinkPkg

PinkPkg is the planned APT-compatible command-line and system-update interface
for PinkStarOS. APT and dpkg remain independently usable and unchanged.

**Status: planning only.** The current repository contains documentation
preparation; no CLI, daemon, D-Bus/polkit action, or update UI interface is
implemented. No product license has been selected.

- [Command contract, architecture, security and acceptance criteria](PLAN.md)
- [Repository-specific working instructions](AGENTS.md)
- [Orbit desktop](https://github.com/MadeByMoritz/orbit) — read-only integration reference
- [Orbit Kit source](https://github.com/MadeByMoritz/orbit/tree/main/crates/orbit-kit) — read-only; use is undecided
- [Styleguide-for-all](https://github.com/MadeByMoritz/Styleguide-for-all) — read-only; currently private

PinkPkg is planned as a thin front end to Debian package tools, not a store,
resolver, new package format, or GitHub binary updater.
