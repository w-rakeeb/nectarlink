# Fork changelog and roadmap

Changes maintained by [Wrakeeb](https://github.com/w-rakeeb) in this NectarLink fork. For official changes, see the [upstream changelog](https://github.com/thtbee/nectarlink/blob/main/CHANGELOG.md).

[Update history](#update-history) · [Earlier upstream contributions](#earlier-upstream-contributions) · [Planned work](#planned-work)

## Update history

### 2026-12-02

| Change | What landed | Status |
| --- | --- | --- |
| Android Home Now playing controls | A chevron folds the card, and **Settings › Appearance › Show Now playing on Home** keeps it enabled by default and lets you turn it off. The individual device players stay available. Labels are translated into all 12 supported Android languages. | The upstream Android checks passed, and the controls were tested on a OnePlus 15. [Upstream PR #902](https://github.com/thtbee/nectarlink/pull/902) |
| Windows portrait monitor sharing | Send the Windows monitor in its configured orientation so the Android inline and full-screen views are upright and the remote pointer lines up. | Windows CI and live capture passed. The portrait display was tested on a OnePlus 15. [Upstream PR #906](https://github.com/thtbee/nectarlink/pull/906) |

### 2026-12-01

| Change | What landed | Status |
| --- | --- | --- |
| Photos Cut, Copy, Move, and batched transfers | Added Windows multi-item Copy and Cut, confirmed Move, and a themed context menu. Reordered the toolbar and highlighted Save, Move, and Save to folder. The gallery supports up to 500 selected items, runs transfers in batches of up to 200, shows destination and queue progress, and bounds faster wheel scrolling while pages load. Save and Move transfer the original files. | In the fork. All required checks passed on [upstream PR #860](https://github.com/thtbee/nectarlink/pull/860), which is awaiting review. |
| Quit confirmation | Added an explicit Quit action in the Android Settings menu and Windows app. The dialog lets users cancel or close the app and stop its background activity. Added translations for the action and confirmation. | In the fork. [Upstream PR #815](https://github.com/thtbee/nectarlink/pull/815) is open. |
| Bluetooth HID gamepad and PlayStation layout | Added an Android Bluetooth HID mode, a host picker, and PlayStation-style controls. The PC's existing ViGEmBus mode remains available. | In the fork. Android layout switching, HID registration, and controller report encoding were verified. Windows pairing and live gameplay input still need testing. [Commit](https://github.com/w-rakeeb/nectarlink/commit/5dc09f2a) |
| Nightly source history | Preserved the official [Nightly 13](https://github.com/w-rakeeb/nectarlink/tree/v0.1.6-nightly.13) and [Nightly 14](https://github.com/w-rakeeb/nectarlink/tree/v0.1.6-nightly.14) tags. The [Nightly 13 updates](https://github.com/w-rakeeb/nectarlink/tree/updates/nightly-13) and [Nightly 14 updates](https://github.com/w-rakeeb/nectarlink/tree/updates/nightly-14) branches show what was added to each baseline. | The fork's default branch is [main](https://github.com/w-rakeeb/nectarlink/tree/main). |

## Earlier upstream contributions

Both official nightly baselines already contain these contributions.

| Date | Change |
| --- | --- |
| 2026-11-25 | Start unlock for a locked Windows PC from the phone. [Upstream commit](https://github.com/thtbee/nectarlink/commit/507e1c61) |
| 2026-11-24 | Restart a paired Windows PC from Android. [Upstream commit](https://github.com/thtbee/nectarlink/commit/e2f344f8) |
| 2026-11-22 | Android Home card presets and custom colors. [Upstream commit](https://github.com/thtbee/nectarlink/commit/8b95b4f4) |
| 2026-11-22 | Send new Android screenshots to the PC clipboard. [Upstream commit](https://github.com/thtbee/nectarlink/commit/a6c2ad59) |
| 2026-11-22 | Offer NectarLink in the Windows telephone link picker. [Upstream commit](https://github.com/thtbee/nectarlink/commit/048f26be) |

## Planned work

| Item | Next milestone |
| --- | --- |
| Bluetooth gamepad and PlayStation layout | Verify Windows Bluetooth pairing and live button, trigger, and stick input without ViGEmBus. |
| Phone sound to PC volume spike | Reproduce the jump to maximum volume when the stream starts and check how the cast volume control tracks adjustments. |
| Discord and other Android call audio on PC | Investigate what call audio Android allows NectarLink to route to the PC. |
| Use a PC microphone on the phone | Check whether Android supports using a selected Windows input for calls or other phone apps. |
| View a specific PC app or window on Android | Add a window picker to View PC screen and stream the selected window. |
| Passwordless setup for Unlock PC | Investigate Windows-supported setup options for Microsoft accounts configured without a password. |
| Stream media between PC and phone | Longer-term project. Design shared-folder browsing and playback for movies, series, and other media in both directions. |

For each fork update, add the date, user-visible change, verification status, and any relevant PR link under **Update history**. Update the corresponding roadmap entry when its status changes. [Commit history](https://github.com/w-rakeeb/nectarlink/commits/main/)
