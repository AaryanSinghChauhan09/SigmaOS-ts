# STATUS — SigmaOS-SigmaOS-ts

## Maturity: Beta

OpenBSD/moreutils `ts` port: timestamp-prefix stdin filter.

## Implemented

- Full OpenBSD option surface: `-i`, `-s`, `-m`, clustered flags,
  `--`, single positional strftime format, usage errors.
- `CLOCK_REALTIME`/`CLOCK_MONOTONIC` via `clock_gettime`; `-m`'s
  realtime-offset trick (`utc_offset = realtime - monotonic` at start).
- `fmtfmt` port: `%.S`/`%.s`/`%.T` → spec + `.` + 6-byte microsecond
  patch field; `%%` skipping identical to the C scanner.
- `strftime` delegated to libc with doubling buffer (obsize ×2 retry).
- `TZ=UTC` forced for `-i`/`-s` — required for correct `%s`/`%z`
  rendering of durations (glibc applies TZ offset to `%s` even for
  UTC tm; verified live: `-s '%.s'` printed `-19800` before the fix).
- Streaming line loop: timestamp sampled per line before its first
  byte; blank lines and unterminated final lines handled.

## Verification

- 10 unit + 10 CLI tests green; clippy `-D warnings` + rustfmt clean.
- Live-verified: default/`%Y`/`%H:%M:%.S`/`%.s`/`%.T` formats, `-i`,
  `-s`, `-m`, `--`, usage-error paths.

## Known limits

- `-r` relative-date mode not implemented (requires a date-expression
  parser; OpenBSD ts has no `-r` either — it is moreutils-only).
- Interval modes mutate process `TZ` to `UTC`, matching the reference.
- Timestamp granularity is per-line-read; C samples on first byte —
  equivalent for pipes/files.
