//! ts — timestamp input filter for SigmaOS.
//!
//! Clean-room Rust port of OpenBSD `usr.bin/ts` (itself a rewrite of the
//! moreutils `ts`): prepends a `strftime`-formatted timestamp to every
//! input line.
//!
//! Contract (OpenBSD ts.c):
//! - `ts [-i | -s] [-m] [format]`; default format `%b %d %H:%M:%S`,
//!   `%H:%M:%S` for `-i`/`-s`.
//! - Timestamp + single space is emitted lazily before the first byte of
//!   each line (blank lines included); input not ending in `\n` still
//!   gets a timestamp on its partial last line.
//! - `%.S` / `%.s` / `%.T` in the format are rewritten to the matching
//!   strftime spec plus a literal `.` and a 6-digit microsecond field,
//!   patched per line (`%S.`→`SS.ffffff`, `%s.`→epoch.usec, `%T.`→`H:MM:SS.usec`).
//! - `-i` timestamps are elapsed since the previous line, `-s` since
//!   program start; both use `CLOCK_MONOTONIC` and render in UTC
//!   (OpenBSD forces `TZ=UTC` for interval math).
//! - `-m` renders `CLOCK_MONOTONIC` plus the start-time realtime offset,
//!   i.e. a wall clock immune to system-time jumps.
//! - `-r` (moreutils relative-date mode) is not implemented.

#![warn(missing_docs)]

use std::io::{self, BufRead, Write};

/// Timestamp mode selected by flags.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Wall clock (`CLOCK_REALTIME` + `localtime`).
    Absolute,
    /// Elapsed since previous line (`-i`).
    Incremental,
    /// Elapsed since program start (`-s`).
    SinceStart,
}

/// A `struct timespec` pair.
#[derive(Debug, Clone, Copy, Default)]
struct Timespec {
    sec: i64,
    nsec: i64,
}

impl Timespec {
    /// `a - b` with nanosecond borrow, matching `timespecsub`.
    fn sub(a: Self, b: Self) -> Self {
        let mut sec = a.sec - b.sec;
        let mut nsec = a.nsec - b.nsec;
        if nsec < 0 {
            nsec += 1_000_000_000;
            sec -= 1;
        }
        Self { sec, nsec }
    }

    /// `a + b` with nanosecond carry, matching `timespecadd`.
    fn add(a: Self, b: Self) -> Self {
        let mut sec = a.sec + b.sec;
        let mut nsec = a.nsec + b.nsec;
        if nsec >= 1_000_000_000 {
            nsec -= 1_000_000_000;
            sec += 1;
        }
        Self { sec, nsec }
    }
}

fn clock_gettime(clock: libc::clockid_t) -> io::Result<Timespec> {
    let mut ts: libc::timespec = unsafe { std::mem::zeroed() };
    // SAFETY: `ts` is a valid out-pointer for the duration of the call.
    let rc = unsafe { libc::clock_gettime(clock, &mut ts) };
    if rc != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(Timespec {
        sec: ts.tv_sec as i64,
        nsec: ts.tv_nsec as i64,
    })
}

/// `ts` engine: holds the parsed format, clock selection, and interval
/// bookkeeping. One instance per process run.
pub struct Ts {
    mode: Mode,
    monotonic_wall: bool,
    /// Transformed format with `%.X` already rewritten to `%X.` + 6
    /// placeholder bytes.
    format: Vec<u8>,
    /// Byte offsets of each 6-byte microsecond patch field.
    usec_patches: Vec<usize>,
    clock: libc::clockid_t,
    start: Timespec,
    /// realtime - monotonic captured at start; used by `-m`.
    utc_offset: Timespec,
    last: Timespec,
}

impl Ts {
    /// Create a `ts` engine. `format` is the user's strftime format
    /// (`None` selects the mode default). `monotonic` is `-m`.
    pub fn new(mode: Mode, monotonic: bool, format: Option<&str>) -> io::Result<Self> {
        let fmt = format.unwrap_or(match mode {
            Mode::Absolute => "%b %d %H:%M:%S",
            _ => "%H:%M:%S",
        });
        let clock = match mode {
            Mode::Absolute if monotonic => libc::CLOCK_MONOTONIC,
            Mode::Absolute => libc::CLOCK_REALTIME,
            _ => libc::CLOCK_MONOTONIC,
        };
        let (format, usec_patches) = transform_format(fmt.as_bytes());
        // OpenBSD forces TZ=UTC for interval calculations so that both
        // localtime and strftime's TZ-sensitive specs (%s, %z) render
        // durations correctly. glibc applies the TZ offset to %s even
        // for gmtime-produced tm, so we must set the environment —
        // exactly like the reference setenv("TZ", "UTC", 1).
        if mode != Mode::Absolute {
            // Process-global like the C original's setenv().
            std::env::set_var("TZ", "UTC");
        }
        let start = clock_gettime(clock)?;
        // OpenBSD: utc_offset = realtime - monotonic at start (used by -m).
        let utc_offset = if monotonic && mode == Mode::Absolute {
            Timespec::sub(clock_gettime(libc::CLOCK_REALTIME)?, start)
        } else {
            Timespec::default()
        };
        Ok(Self {
            mode,
            monotonic_wall: monotonic,
            format,
            usec_patches,
            clock,
            start,
            utc_offset,
            last: start,
        })
    }

    /// Sample the clock and render the timestamp for the next line.
    pub fn timestamp(&mut self) -> io::Result<Vec<u8>> {
        let now = clock_gettime(self.clock)?;
        let ts = match self.mode {
            Mode::Absolute => {
                if self.monotonic_wall {
                    Timespec::add(now, self.utc_offset)
                } else {
                    now
                }
            }
            Mode::Incremental => {
                let d = Timespec::sub(now, self.last);
                self.last = now;
                d
            }
            Mode::SinceStart => Timespec::sub(now, self.start),
        };
        self.format_ts(&ts)
    }

    /// strftime the (possibly patched) format for `ts`.
    fn format_ts(&self, ts: &Timespec) -> io::Result<Vec<u8>> {
        // SAFETY: `t` is a fully initialized `struct tm` produced by
        // localtime_r/gmtime_r; `raw` is a NUL-terminated C string view
        // of `self.format` (transform_format appends the NUL).
        let mut t: libc::tm = unsafe { std::mem::zeroed() };
        let timep = ts.sec as libc::time_t;
        // All modes render through localtime: interval modes run under
        // TZ=UTC (set in `new`), absolute modes honor the process TZ.
        let tm_ptr =
            // SAFETY: `t` is a valid out-pointer; `timep` is a time_t.
            unsafe { libc::localtime_r(&timep, &mut t) };
        if tm_ptr.is_null() {
            return Err(io::Error::last_os_error());
        }

        // Patch microsecond fields: tv_nsec / 1000 as %06d.
        let mut patched = self.format.clone();
        if !self.usec_patches.is_empty() {
            let us = format!("{:06}", ts.nsec / 1000);
            for &pos in &self.usec_patches {
                patched[pos..pos + 6].copy_from_slice(us.as_bytes());
            }
        }

        // strftime with doubling buffer until it fits (obsize *= 2).
        let mut cap = self.format.len().max(64) * 2;
        loop {
            let mut buf = vec![0u8; cap];
            // SAFETY: `buf` is writable for `cap` bytes; `patched` is
            // NUL-terminated; `t` is a valid `struct tm`.
            let n = unsafe {
                libc::strftime(
                    buf.as_mut_ptr() as *mut libc::c_char,
                    cap,
                    patched.as_ptr() as *const libc::c_char,
                    &t,
                )
            };
            if n == 0 {
                cap *= 2;
                continue;
            }
            buf.truncate(n);
            return Ok(buf);
        }
    }

    /// Stream `input` to `output`, prefixing each line with a timestamp
    /// and a single space — matching the OpenBSD char-loop contract.
    pub fn process<R: BufRead, W: Write>(&mut self, mut input: R, mut output: W) -> io::Result<()> {
        let mut line: Vec<u8> = Vec::new();
        loop {
            line.clear();
            let n = input.read_until(b'\n', &mut line)?;
            if n == 0 {
                break;
            }
            let ts = self.timestamp()?;
            output.write_all(&ts)?;
            output.write_all(b" ")?;
            output.write_all(&line)?;
        }
        output.flush()
    }
}

/// Port of OpenBSD `fmtfmt`: rewrite `%.S`/`%.s`/`%.T` into the matching
/// strftime spec followed by `.` and six patchable bytes; returns the
/// transformed format (NUL-terminated for `strftime`) plus patch offsets.
fn transform_format(format: &[u8]) -> (Vec<u8>, Vec<usize>) {
    let mut buf = Vec::with_capacity(format.len() * 10 + 1);
    buf.extend_from_slice(format);
    buf.push(0);
    let mut patches = Vec::new();
    let mut i = 0usize;
    while i + 1 < buf.len() {
        if buf[i] != b'%' {
            i += 1;
            continue;
        }
        // Skip over "%%" pairs like strchr+f[1]=='%' loop.
        if buf[i + 1] == b'%' {
            i += 2;
            continue;
        }
        // Candidate specifier at i+1; check for %.S/%.s/%.T.
        if i + 2 < buf.len() && buf[i + 1] == b'.' {
            let spec = buf[i + 2];
            if matches!(spec, b'S' | b's' | b'T') {
                // "%.<spec>" -> "%<spec>." + 6 placeholder bytes
                buf[i + 1] = spec;
                buf[i + 2] = b'.';
                let pos = i + 3;
                patches.push(pos);
                // Insert 6 bytes at pos.
                let tail: Vec<u8> = buf[pos..].to_vec();
                buf.truncate(pos);
                buf.extend_from_slice(&[0u8; 6]);
                buf.extend_from_slice(&tail);
                i = pos + 6;
                continue;
            }
        }
        i += 1;
    }
    (buf, patches)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transform_plain_format_untouched() {
        let (buf, patches) = transform_format(b"%Y-%m-%d");
        assert!(patches.is_empty());
        assert_eq!(&buf[..buf.len() - 1], b"%Y-%m-%d");
        assert_eq!(buf.last(), Some(&0));
    }

    #[test]
    fn transform_subsecond_specs() {
        let (buf, patches) = transform_format(b"%H:%M:%.S end %.s %.T");
        assert_eq!(patches.len(), 3);
        let s = String::from_utf8_lossy(&buf);
        assert!(s.contains("%S."));
        assert!(s.contains("%s."));
        assert!(s.contains("%T."));
        // each patch position is followed by 6 bytes then more content
        for &p in &patches {
            assert!(p + 6 < buf.len());
        }
    }

    #[test]
    fn transform_skips_escaped_percent() {
        let (_buf, patches) = transform_format(b"%%.S %%.T");
        assert!(patches.is_empty());
    }

    #[test]
    fn timestamp_absolute_renders() {
        let mut ts = Ts::new(Mode::Absolute, false, Some("%Y")).unwrap();
        let out = ts.timestamp().unwrap();
        assert_eq!(out.len(), 4);
        assert!(out.iter().all(|b| b.is_ascii_digit()));
    }

    #[test]
    fn timestamp_default_format() {
        let mut ts = Ts::new(Mode::Absolute, false, None).unwrap();
        let out = ts.timestamp().unwrap();
        // "%b %d %H:%M:%S" -> e.g. "Dec 28 10:30:00"
        let s = String::from_utf8_lossy(&out);
        let parts: Vec<&str> = s.split_whitespace().collect();
        assert_eq!(parts.len(), 3);
        assert!(parts[2].contains(':'));
    }

    #[test]
    fn incremental_grows() {
        std::thread::sleep(std::time::Duration::from_millis(20));
        let mut ts = Ts::new(Mode::Incremental, false, Some("%H:%M:%S")).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(30));
        let first = ts.timestamp().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(1100));
        let second = ts.timestamp().unwrap();
        // first measures time since engine start (>0), second since first
        let s1 = String::from_utf8_lossy(&first);
        let s2 = String::from_utf8_lossy(&second);
        assert_ne!(first, second);
        assert!(s1.contains(':') && s2.contains(':'));
    }

    #[test]
    fn subsecond_patch_renders_digits() {
        let mut ts = Ts::new(Mode::Absolute, false, Some("%H:%M:%.S")).unwrap();
        let out = ts.timestamp().unwrap();
        let s = String::from_utf8_lossy(&out);
        // "HH:MM:SS.ffffff"
        let tail = s.rsplit('.').next().unwrap();
        assert_eq!(tail.len(), 6);
        assert!(tail.chars().all(|c| c.is_ascii_digit()));
    }

    #[test]
    fn process_prefixes_each_line() {
        let mut ts = Ts::new(Mode::Absolute, false, Some("%Y")).unwrap();
        let input = b"foo\n\nbar\npartial".as_slice();
        let mut out = Vec::new();
        ts.process(input, &mut out).unwrap();
        let s = String::from_utf8_lossy(&out);
        let lines: Vec<&str> = s.lines().collect();
        assert_eq!(lines.len(), 4);
        for l in lines {
            assert!(l.starts_with(|c: char| c.is_ascii_digit()));
            assert!(l[4..].starts_with(' '));
        }
        assert!(s.contains("foo"));
        assert!(s.contains("partial"));
    }

    #[test]
    fn empty_input_produces_no_output() {
        let mut ts = Ts::new(Mode::Absolute, false, None).unwrap();
        let mut out = Vec::new();
        ts.process(b"".as_slice(), &mut out).unwrap();
        assert!(out.is_empty());
    }

    #[test]
    fn timespec_sub_borrow() {
        let a = Timespec {
            sec: 10,
            nsec: 500_000_000,
        };
        let b = Timespec {
            sec: 5,
            nsec: 800_000_000,
        };
        let d = Timespec::sub(a, b);
        assert_eq!(d.sec, 4);
        assert_eq!(d.nsec, 700_000_000);
    }
}
