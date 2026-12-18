# Wisp development

Read the [SDK guide](.agents/skills/wisp/SKILL.md) before editing Rust application code.
The root workspace owns the Servo SDK; tools has its own Cargo manifest and lockfile
so it can prepare local dependencies before Cargo loads the root workspace.
Use [CONTRIBUTING.md](CONTRIBUTING.md) for build and test commands.
Preserve the vendored copyright headers and upstream hashes. Never modify Cargo's
registry. Keep test traffic on loopback, and keep generated sources and results out of Git.
