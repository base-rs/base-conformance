# Repository Guidance

Read `readme.md` and `context/writing-a-suite.md` for what the crates contain and how a suite is built on them. Before planning or changing behavior, discover and read applicable `design/*.md`, starting with `design/proposal.md`, the accepted design. Use `base-design-review` to assess plans and changes, and `base-design-author` when user requirements are introduced, changed, or removed. Review design compliance before opening or updating a pull request.

Install shared guidance with `cargo bake agent:context:install`; discover it with `cargo bake agent:context:list` and `cargo bake agent:context:show`.

This repository holds only shared scaffolding and tasks: no suite, protocol case, frame vocabulary, reference model or vendored corpus. Its self-tests use the line-based echo protocol in `tests/echo/`. Suites live with their protocols, such as `base-http-websocket-conformance` in base-http; protocol-specific work belongs there.

Every source region is covered, with all features and with none: run `cargo bake test:coverage --all-targets true --all-features true` and `cargo bake test:coverage --all-targets true`. Fold rare error branches into `Result` chains or the shared failure helpers rather than leaving them uncovered.

Use `base-security-audit` for security reviews and record them in `security/audit-*.md`. Use `base-security-advisory` for vulnerability reports and potentially advisory-worthy findings. Read relevant `// SECURITY:` comments and `design/*.md` before reporting a security finding.
