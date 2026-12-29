# SigmaOS-SigmaOS-ts

`ts` — timestamp input filter. Prepends a `strftime`-formatted timestamp
to every line of stdin. Clean-room Rust port of OpenBSD `usr.bin/ts`
(itself a rewrite of moreutils `ts`).

## Usage

```sh
sigmaos-ts                 # "Dec 28 11:23:51 each line"
sigmaos-ts '%Y-%m-%d %H:%M:%S'
sigmaos-ts -i              # elapsed since previous line
sigmaos-ts -s              # elapsed since program start
sigmaos-ts -m              # monotonic-clock wall time (jump-immune)
sigmaos-ts '%H:%M:%.S'     # subsecond: SS.ffffff
```

## Contract (OpenBSD ts.c)

- `ts [-i | -s] [-m] [format]`; default format `%b %d %H:%M:%S`,
  `%H:%M:%S` under `-i`/`-s`.
- Timestamp + one space emitted before the first byte of each line —
  blank lines included; a final unterminated line still gets one.
- `%.S` / `%.s` / `%.T` become the strftime spec plus `.` and a patched
  6-digit microsecond field, per line.
- `-i`/`-s` use `CLOCK_MONOTONIC` and force `TZ=UTC` (process-wide,
  like the reference `setenv`) so `%s`/`%z` render durations correctly.
- `-m` renders monotonic time plus the start-time realtime offset.
- Any strftime conversion is accepted (delegated to libc `strftime`).

## Not implemented

- `-r` (moreutils relative-timestamp mode: parses existing dates in the
  input via `Date::Parse`/`Time::Duration`). See STATUS.md.
