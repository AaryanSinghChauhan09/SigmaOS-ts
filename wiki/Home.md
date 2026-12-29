# SigmaOS-ts

Timestamp input filter: strftime prefix per stdin line, -i/-s incremental modes, -m monotonic clock, subsecond specs (OpenBSD/moreutils ts port)

## Overview

`SigmaOS-ts` — Timestamp input filter: strftime prefix per stdin line, -i/-s incremental modes, -m monotonic clock, subsecond specs (OpenBSD/moreutils ts port). It follows the fleet-wide
engineering principles: single responsibility, fail-fast errors, secure
defaults, AAA-tested code, and SigmaOS identity only.

## Component Contract

See `COMPONENT.toml` for the machine-readable contract (`provides`,
`depends_on`, maturity). See `AGENTS.md` for agent/contributor rules.

## See Also

- [SigmaOS](https://github.com/AaryanSinghChauhan09/SigmaOS) — fleet connector and registry
