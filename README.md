# LastDose

A terminal (TUI) counter of time spent free from a bad habit: smoking,
alcohol, bad food, drugs, short videos, or a detox.
Written in Rust with [Ratatui](https://ratatui.rs). An Android app shares the
counters through your own server. Your companion is Ray, a pixel-art owl: a bird,
for the freedom you are winning back.

A truecolor terminal shows Ray and the medals best; the layout adapts to
the window, from 34×10 up.

```sh
make -C rust install     # ~/.local/bin/lastdose
lastdose
```

A build from public sources works fully, except for the final message: it stays
sealed, see below. Official binaries are built with
`make -C rust release`.

## Time you can't cheat

LastDose never reads the computer clock to count progress.

- On launch it syncs with NTP servers (`time.cloudflare.com`, `time.google.com`,
  `pool.ntp.org`) and takes the median answer. HTTPS `Date` headers are the
  fallback for networks that block UDP 123.
- After the sync, time advances on an internal clock that ignores changes to the
  system date. On Linux it also counts the time the computer sleeps; on other
  systems that time may appear only after the resync that follows waking up.
- A detected jump (manual change, suspend) triggers a resync, and the app also
  resyncs every 10 minutes. Failed attempts repeat every 10 seconds.
- An internet connection is required to start. Without one, the app waits on
  the sync screen and retries every 10 seconds. If the network drops later, it
  keeps counting on the internal clock.
- If the system clock is off by more than a minute, the app shows that the
  offset is ignored.

`state.json` stores the start moment, taken from network time. Elapsed time is
always `network now - start`, so nothing runs in the background. `last_seen` is
saved on exit, every 10 seconds, and on SIGHUP/SIGTERM/SIGQUIT (for example, when
the terminal window is closed).

## Time zone

The zone is detected online from your public IP (`ipinfo.io`, `ipapi.co`) and
offered as the default. The system zone, a list of common zones and manual
entry are also available. The zone only changes how dates are displayed.

## Relapse

Pressing `r` and confirming wipes the counter and every badge of the habit. To
track it again, start the counter again from scratch. Only the event log stays.

## Event log

Counter starts, earned badges, relapses and resets are written with timestamps
to `state.events.jsonl` next to `state.json`, one JSON object per line. The
habit's page lists them under the key help, newest first, when the window is
tall enough. Badges earned while the app was closed get the moment they were
actually reached. The log is not signed, so the start of a
running counter is never taken from it.

## Badges

There are 12 steps: 24 hours, then each step doubles. The last badge unlocks
after 2048 days (~5.6 years), which covers 5 years with room to spare. Names and
mottos are in `rust/tui/src/achievements.rs`. Ray, the medal and the
timer digits are pixel art in `rust/tui/src/art.rs`, drawn with half blocks (`▀▄`).

## Final congratulation

The message shown after the last badge is a secret until the journey is over.
Only its encrypted form, `assets/final_message.enc` (AES-256-GCM), is in the
repository. The plaintext and the key never are.

- The message is decrypted only when a habit has really reached 2048 days by
  network time. Counters in `state.json` cannot trigger it.
- `-demo` never shows the real message.
- The start of every counter in `state.json` is signed with the same key, so a
  start date moved back by hand is detected and that counter is discarded.

For the maintainer:

```sh
$EDITOR assets/final_message.txt   # plaintext, gitignored
make -C rust seal                  # writes final_message.enc, creates .final_message.key
make -C rust release               # binary with the key compiled in
```

`.final_message.key` is created once. Back it up (in a password manager, for
example) and use the same key for every release: with another key, old
releases' messages do not open and users' signed counters are rejected. The
key gets into the binary only with the `release-key` feature: `build.rs` masks it
and writes it to the gitignored `target/` directory.

Limits: the key has to be inside the binary for the app to work offline, so a
determined person can still pull it out with a disassembler. Encryption keeps
the message off GitHub and out of `strings`, but it is not a vault.

## Keys

| Screen     | Keys                                                                  |
|------------|-----------------------------------------------------------------------|
| Dashboard  | `tab` habit, `a` badges, `t` time zone, `r` relapsed, `q` quit         |
| Badges     | arrows or `h/j/k/l` browse, `esc` back                                |
| Time zones | `/` search, `enter` select, `esc` back                                |
| Popup      | `enter` accept, `s` accept all                                        |

## Flags

```sh
lastdose -data path/to/state.json   # another state file
lastdose -demo 100h                 # throwaway state, smoking quit 100h ago
```

`-demo` works on a temporary file that is deleted on exit, so your real progress
is never touched.

## Sync and Android

```sh
lastdose -connect        # asks for a sync code: https://host/path#token
lastdose                 # -disconnect stops syncing

cd android && ./gradlew :app:assembleRelease
```

In the Android app, tap the cloud and paste the same code.

Devices exchange events (starts, relapses, resets) and accepted badges, never
the counters themselves. A merge is the union of both sets, so nothing done
offline is lost. If two devices started one counter apart, the earlier start
wins. The code gives full access to the history: keep it secret.

The sync code is in `state.sync` next to `state.json`. A build with the release
key drops unsigned counters and takes them back from the server.

To run the server, put the `rust/` directory on a machine with Docker:

```sh
cd server
echo "LASTDOSE_TOKEN=$(openssl rand -hex 16)" > .env
mkdir data && sudo chown 10001 data
docker compose up -d --build
```

It listens on `127.0.0.1:24961`, so it needs a proxy with HTTPS for
`/api/lastdose/`. The history is one file, `data/history.json`.

## License

Copyright (C) 2026 orik

LastDose is free software: you can redistribute it and/or modify it under the
terms of the [GNU General Public License v3.0](LICENSE) as published by the Free
Software Foundation. Anyone who distributes LastDose or a modified version must
release the source code under the same license.
