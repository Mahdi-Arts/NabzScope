# 📊 NabzScope — system monitor and benchmark

[MahdiArts Studio](https://mahdiarts.ir/) · [GitHub](https://github.com/Mahdi-Arts)

![GitHub License](https://img.shields.io/github/license/Mahdi-Arts/NabzScope?style=for-the-badge&labelColor=%230B0E13&color=%234285F4)
![GitHub last commit](https://img.shields.io/github/last-commit/Mahdi-Arts/NabzScope?style=for-the-badge&labelColor=%230B0E13&color=%234285F4)

**MahdiYar edition maintainer:** [Mahdi Baghebanpour (Mahdi-Arts)](https://github.com/Mahdi-Arts). Original project and creator: [The Linux IT Guy](https://github.com/TheLinuxITGuy/tlig-benchmark). The MIT license and upstream attribution are retained.

**Development candidate — 0.2.0; not a published release until all acceptance gates pass.** This edition preserves the Rust baseline from the original TLIG Benchmark. See [scope, attribution and privacy](docs/mahdiyar-edition.md). Fourteen-language localization, contextual help, 13 themes, 17 popout skins, 14 screensavers and native COSMIC panel integration are under verification. The frozen candidate passed 111 application and 28 panel automated tests; live visual acceptance and distribution testing are not complete. See [release acceptance](docs/release-acceptance.md).

A system monitor, flight recorder and benchmark for Linux, written in Rust. See what your computer is doing, record it, play it back and measure how fast it is. The application is free and open source, with no account required and no added analytics. System appearance follows the COSMIC light/dark setting or available Omarchy theme; unsupported configurations use a built-in fallback. The optional update check contacts the independent project's GitHub release endpoint.

> Screenshots below are retained upstream baseline illustrations, not final NabzScope acceptance images.

![Summary](screenshots/summary.png)

| Performance | Processes | Flight recorder |
|:---:|:---:|:---:|
| ![Performance](screenshots/performance.png) | ![Processes](screenshots/processes.png) | ![Flight recorder](screenshots/recorder.png) |
| **Benchmarks** | **Disk space** | **Screensaver** |
| ![Benchmarks](screenshots/benchmarks.png) | ![Disk space](screenshots/disk-space.png) | ![Screensaver](screenshots/screensaver.png) |

> [!NOTE]
> #### Target distributions (not all release-tested)
> ![Static Badge](https://img.shields.io/badge/Omarchy-%230B0E13?style=for-the-badge&logo=arch%20linux&logoColor=%234285F4)
> ![Static Badge](https://img.shields.io/badge/Arch-%230B0E13?style=for-the-badge&logo=arch%20linux&logoColor=%234285F4)
> ![Static Badge](https://img.shields.io/badge/Debian-%230B0E13?style=for-the-badge&logo=debian&logoColor=%234285F4)
> ![Static Badge](https://img.shields.io/badge/Ubuntu-%230B0E13?style=for-the-badge&logo=ubuntu&logoColor=%234285F4)
> ![Static Badge](https://img.shields.io/badge/Fedora-%230B0E13?style=for-the-badge&logo=fedora&logoColor=%234285F4)

## Features

- **Contextual help.** The ? button or F1 explains the current page and important controls in the selected language. Help is read-only and available without internet access. Full control-by-control coverage is a release acceptance requirement.

- **Summary and Performance.** Processor, every core, memory, graphics, disks, network, power, temperatures and fans, with up to an hour of history.
- **Processes.** Grouped by app, as a tree or as a list. End, suspend, change the priority, choose processors and see open files. It asks before it stops anything.
- **Flight recorder.** Record monitoring samples to a file and replay historical readings. Recordings omit some private details, but may still contain process names and system information: review them before sharing.
- **Benchmarks.** 18 tests for the processor, memory, disk and graphics card, with a score, a history, a comparison and CSV or JSON export. [How scores work](docs/benchmarks.md).
- **Disk space.** A map of what fills your disk, the largest files, and what grew since the last scan.
- **Connections.** Inspect observed sockets, owners where available and bind scope. An address or listening port does not prove reachability from the internet; interface traffic is not an internet speed measurement.
- **Services, startup apps, users, installed apps and drivers.** Start and stop services and read their logs, turn off startup apps, uninstall packages from pacman, apt, dnf, Flatpak and Snap.
- **App history.** What each app used over days, not only right now.
- **Popout window** with 17 skins, including the upstream designs, plus [your own](docs/skins.md).
- **Phone view.** Remote phone monitoring is disabled in this candidate pending secure pairing and recovery acceptance. The localized interface is not an enabled remote service.
- **Screensaver** with 14 candidate designs, and an optional native COSMIC panel. Background/closed-window behavior is not yet accepted.
- **Measurement integrity.** Unknown network state, invalid metadata and incomplete physical-interface totals are distinguished from measured idle values. Report remaining data and permission limitations explicitly.
- **Comfortable.** 13 color themes, high contrast, text up to 200%, keyboard control, screen reader names, and fourteen locale catalogs: English, Persian, Arabic, Turkish, German, French, Spanish, Russian, Simplified Chinese, Italian, Brazilian Portuguese, Urdu, Japanese and Hindi. Complete visual and linguistic acceptance remains required, including RTL and system fonts.

| Default | Dials | Traces | Columns | Terminal | Porthole |
|:---:|:---:|:---:|:---:|:---:|:---:|
| ![Default skin](screenshots/skins/default.png) | ![Dials skin](screenshots/skins/dials.png) | ![Traces skin](screenshots/skins/traces.png) | ![Columns skin](screenshots/skins/columns.png) | ![Terminal skin](screenshots/skins/terminal.png) | ![Porthole skin](screenshots/skins/porthole.png) |

## Developer build (candidate only)

This independent repository develops the Rust edition on `main`. Do not replace a working installation until the release checks and visual acceptance pass. The original upstream project remains separately available.

For developers with Rust 1.95+ and Fedora build dependencies already installed:

```bash
git clone https://github.com/Mahdi-Arts/NabzScope.git
cd NabzScope
cargo build --release --locked
```

The candidate RPM workflow is intentionally manual and does not upload executables or publish a release. See `packaging/` and the [edition scope](docs/mahdiyar-edition.md). The upstream application remains available from its own repository. Never run two benchmark jobs concurrently on constrained hardware.

## Keys

| Key | What it does |
|---|---|
| Ctrl + 1 to 9 | Go to a page |
| Ctrl + F | Search |
| Ctrl + R | Start or stop recording |
| Space | Freeze the graphs |
| Ctrl + B | Show or hide the menu |
| Delete | End the selected process |
| F12 | Screensaver |

## Command line

```
nabzscope                         open the window
nabzscope FILE.tligtrace     open a recording
nabzscope --page Processes   open on a page
nabzscope --popout           only the popout window
nabzscope --tray             only the notification area icon
nabzscope --bench            run the benchmarks and print the results
nabzscope --record 60        record for 60 seconds
nabzscope --json             print every reading once
```

## Good to know

- Network use per program counts TCP only, because Linux doesn't count the rest per program.
- Remote phone access and privileged memory helper are disabled pending dedicated security/recovery acceptance.
- Fedora RPM has been built and verified internally; DEB, AppImage and Flatpak are planned, not released. Flatpak host-wide monitoring is limited by sandbox permissions.
- Recordings are described in [docs/recordings.md](docs/recordings.md).

>[!NOTE]
> - The fonts are Barlow, Chakra Petch and IBM Plex Mono, under the SIL Open Font License. The icons are Phosphor, under the MIT license.
> - MIT licensed
