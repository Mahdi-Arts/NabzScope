# Recordings

The flight recorder writes `.tligtrace` files into `~/.local/share/tlig-benchmark/recordings/`. Each one is gzip compressed text: a header line, then one JSON line for each sample. You can read one without the app:

```bash
zcat "recording.tligtrace" | head -2
```

- **What is inside:** measured readings and the busiest processes, represented by recording-local synthetic aliases. Readings and time axes remain useful for replay.
- **What is left out:** actual process names, PID/PPID, UID, application identifiers, command lines, executable paths, user names, hardware/interface/storage/sensor identifiers and private denial reasons. New files are owner-only (0600 on Linux). Time, relative process start, usage and other numeric measurements remain: a trace is privacy-reduced, not anonymous. Older recordings remain readable and may contain private details; do not share them without review.
- **If the computer crashes** while recording, everything up to about the last ten samples can still be opened. The app tells you that the file was cut short.
- **Without a window:** `nabzscope --record 60` records for 60 seconds and prints the file name.

A value that couldn't be measured is stored as `null`, `"Unsupported"` or `{"Denied": "Access restricted"}`. It is never stored as zero.

## Safe replay limits

Replay loads only complete newline-terminated frames, with a 64 MiB decompressed stream budget, 8 MiB per frame and 64 KiB header limits, at most 36,000 frames, and a conservative 128 MiB retained allocation estimate. These are protective budgets, not exact RSS guarantees. If a limit is reached, the UI clearly labels the readable prefix as a limited preview; the original file is unchanged. A trace that exceeds limits before its first complete frame is rejected. Damaged/incomplete files are separately labelled. Older valid traces within limits remain readable. Older traces may contain private process/device identifiers and must not be automatically shared; the local replay never rewrites them. Public projection is applied to new recordings and public exports only.
