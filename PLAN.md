# PinkPkg project plan

## Status and vision

**Planning only. Implemented product features: none.** The repository contains
documentation preparation; there is no CLI, privileged helper, D-Bus service
or desktop update surface. No product license has been selected.

PinkPkg is a thin, understandable APT-compatible CLI for PinkStarOS, with a
future narrow system-update status/action interface. It preserves Debian's
APT/dpkg behavior and security model. It is not a store, app catalog, package
resolver, package format, unattended GitHub updater or replacement for APT.

## Feature status

**Planned, required**

- Provide the `pinkpkg` command with documented `--help`, `--version`, exit
  codes, signal behavior, stdin/TTY handling, output, privilege requirements
  and command examples.
- Map only supported commands to existing APT tools: `update`, `upgrade`,
  `full-upgrade`, `install`, `reinstall`, `remove`, `purge`, `autoremove`,
  `search`, `show`, `list`, `clean`, `autoclean`, `edit-sources`, `satisfy`
  and `depends`, subject to verified frontend support.
- Preserve `apt`, `apt-get`, `apt-cache`, `dpkg`, `sudo apt`, and
  `apt install ./package.deb`. Do not claim exact compatibility for unsupported
  APT flags. Explicitly decide which unknown options are rejected or passed
  through safely.
- Invoke child programs with a validated argument vector, never a shell string.
  Preserve meaningful stdout/stderr, exit status, signals, cancellation and
  progress rather than hiding or translating failure into success.
- Provide Bash/Zsh/Fish completion, DE/EN messages and a man page after
  implementation.
- Keep Debian and Eclipse APT sources signed and separate. No automatic
  third-party source addition, client GitHub token, unsigned package, or
  direct unknown binary executed as root.
- Define a future update-status interface exposing origin, security-update
  state, last check, progress, reboot requirement and failure for Orbit
  Settings. This is a plan, not an implemented UI/API.
- Consider Debian `unattended-upgrades` with an explicit origin policy for
  security updates. Any PinkStarOS fix must arrive from signed Eclipse.
- Plan release upgrades separately, with preflight, backup, free-space and
  third-party-source checks, migration plan and redacted logs. Debian 13 to 14
  is out of scope until Debian 14 is stable and PinkStarOS migration is tested.

**Optional, gated**

- Fish completion, `satisfy`/`depends` if the chosen frontend supports them,
  update scheduling and later Orbit Settings integration.
- Repair commands such as `dpkg --configure -a` or
  `apt --fix-broken install` only after a separate diagnosis and explicit
  confirmation; never automatic rollback.

**Already implemented**

- No PinkPkg feature exists in this repository. APT/dpkg are upstream Debian
  tools, not PinkPkg functionality.

## Proposed architecture and interfaces

| Component | Responsibility | Boundary |
|---|---|---|
| CLI | Parse documented PinkPkg commands and options | No arbitrary command execution; clear unsupported-option behavior |
| APT adapter | Select `apt`, `apt-get`, `apt-cache` or another verified frontend | Argument vector, exit/signal/stdout/stderr preservation |
| Transaction coordinator (optional) | Observe locks, progress, cancellation and package-manager state | Never compete with a separate APT/dpkg process |
| Privileged update interface (future) | Narrow authorized operations/status for desktop UI | Typed, versioned operation set; no generic root command or free arguments |
| Origin/policy data | Debian and Eclipse trust configuration | Signed metadata and narrowly scoped `Signed-By`; no auto-added repos |

No D-Bus schema, polkit action, daemon or complete APT compatibility contract
has been selected. Preserve native APT semantics wherever possible.

## Prerequisites and dependencies

- Debian 13 `trixie`, initially amd64, and tested APT/dpkg command versions.
- Eclipse signed test sources and keyring contract before PinkStarOS update
  behavior can be accepted.
- APT frontend selection and command-by-command compatibility matrix.
- For any privileged UI interface: threat model, polkit/D-Bus ownership,
  allowed operations, lock semantics and cancellation contract.
- Rust is the roadmap candidate for a thin CLI, not an implemented dependency.
- Orbit Settings is a read-only integration reference. Orbit Kit exists as a
  `publish = false` workspace crate; it is not required for this CLI.
- Audit licenses of any new dependency before selecting it. Do not add a
  license to this project without approval.

## Security and privacy boundaries

- Never interpolate user input into shell commands or pass arbitrary flags to
  a privileged process without a documented allowlist.
- APT's own signature verification remains mandatory. Do not add unsigned
  source fallback, trust-on-first-use, broad pinning or GitHub token access.
- Use Debian/Eclipse package ownership; do not race dpkg by replacing managed
  files with an app self-updater.
- Do not log passwords, repository credentials, private file paths or full
  command environment. Redact package diagnostics where needed.
- Privileged actions require an explicit user-visible operation, narrow
  authorization and accurate transaction state. No root shell API.
- Release-upgrade, repair and automatic-update behavior require separate
  opt-in/approval decisions and recovery documentation.

## Failure handling

Document and test missing APT frontend, unsupported flag, malformed package
name, invalid local DEB, missing repository, expired index, bad signature,
network/proxy/Captive Portal failure, disk full, insufficient permissions,
APT/dpkg lock contention, concurrent transaction, broken dependency, partial
download, canceled process, SIGINT/SIGHUP, child crash, dpkg interrupted,
reboot-required update, missing Eclipse, and policy denial. Return a
non-success status for failed transactions; do not mask apt output or imply
that packages were installed when only the status query succeeded.

## Accessibility and localization

CLI output must work without color, preserve readable stdout/stderr and
provide clear DE/EN messages. Interactive progress must not prevent use through
screen readers or redirected output; honor `NO_COLOR`, non-TTY use, keyboard
interrupt and shell completion conventions. A future graphical interface must
be keyboard navigable, screen-reader labeled, scalable and not communicate
state only by color.

## Inspiration and references

- [APT man page](https://manpages.debian.org/trixie/apt/apt.8.en.html) and [apt-get](https://manpages.debian.org/trixie/apt/apt-get.8.en.html) — command and transaction behavior.
- [unattended-upgrades manual](https://manpages.debian.org/trixie/unattended-upgrades/unattended-upgrade.8.en.html) — security update behavior and policy.
- [Orbit](https://github.com/MadeByMoritz/orbit) and [Orbit Kit](https://github.com/MadeByMoritz/orbit/tree/main/crates/orbit-kit) — read-only UI integration references.
- [Styleguide-for-all](https://github.com/MadeByMoritz/Styleguide-for-all) — read-only and private.

## Delivery phases

1. **Compatibility specification:** command matrix, APT version, options,
   statuses, privilege map and error taxonomy.
2. **Unprivileged CLI MVP:** query commands and safe APT delegation, with
   output/exit/signal parity tests.
3. **Transaction commands:** install/upgrade/remove and local DEBs, lock,
   cancellation and error behavior tested against disposable Debian images.
4. **System update integration:** signed Eclipse/Debian sources and a narrow
   update status/action contract, only after interface security review.
5. **Release:** Debian packaging, man/completions, DE/EN, support and
   upgrade/remove/purge evidence.

No phase beyond documentation has started in this repository.

## Open decisions

- Exact APT frontend per command and policy for unknown flags.
- Whether and how PinkPkg should wrap APT progress output.
- Rust CLI packaging/toolchain and supported APT versions.
- Whether a privileged D-Bus/polkit coordinator is needed at all.
- Debian security origin policy, scheduling defaults and reboot notification.
- Release-upgrade scope, backup requirements and repair command interaction.
- What state can be exposed safely to Orbit Settings.

## Acceptance criteria

- [ ] For every supported command, compare actual APT behavior, exit status, stdout/stderr, TTY, flags and signals; unsupported options fail explicitly.
- [ ] `apt`, `apt-get`, `apt-cache`, `dpkg`, `sudo apt` and local `apt install ./x.deb` still work independently.
- [ ] Tests cover invalid package input, unavailable repository, bad signature, stale index, proxy/offline, disk full, lock contention, interrupted download and broken dpkg state.
- [ ] A failed child or denied authorization is never reported as success; cancellation preserves the actual package-manager result.
- [ ] A disposable Debian 13 test image installs, upgrades, removes and purges a test package from signed Debian/Eclipse sources.
- [ ] No test client requires GitHub credentials or downloads unverified GitHub binaries as root.
- [ ] Privileged actions, if approved, expose only named typed operations and pass authorization/negative-permission tests.
- [ ] DE/EN, non-color output, non-TTY, keyboard interruption and future accessibility checks pass.
- [ ] Package ownership, Debian policy, license inventory and support window are documented before a stable package is published.
