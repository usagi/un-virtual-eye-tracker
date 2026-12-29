# U.N. Virtual Eye Tracker · UNVET

**Check a mirror with a small head turn. Keep your eyes on the screen.**

Windows x64 · English and Japanese UI · Built in Rust

[日本語](README.md) · [User manual](docs/manual.en.md) · [Download the latest Windows release](https://github.com/usagi/un-virtual-eye-tracker/releases/latest) · [Release history](https://github.com/usagi/un-virtual-eye-tracker/releases)

![UNVET 2.2.0 driving cockpit showing a rightward view held at 56% while the eyes turn left](docs/releases/2.2.0/hold-en.png)

In this simulated input replay, your head turns **22° right** (yellow), your eyes turn **24° left** (blue) and the simulated view stays **56% right** (green). Game output is off. Turn your head back to center to release the hold.

UNVET turns face tracking into camera control for **Euro Truck Simulator 2** and **American Truck Simulator**. Use a webcam with [U.N. Motion](https://github.com/usagi/un-motion), or send iFacialMocap, VMC/OSC or UNLink data from a compatible tracker. Head movement alone is enough for Driving Mode. You do not need dedicated eye-tracking hardware.

## Try Driving Mode in 2.2.0

To switch languages, open **App settings → General → Language** (アプリ設定 → 一般 → 表示言語) and select **English**.

1. Extract the Windows x64 ZIP and open <code>unvet.exe</code> before launching the game.
2. Start your tracker. For U.N. Motion on the same PC, use UNLink and check that the head indicator moves. For other sources, match the input and port in the connection settings.
3. Select **Driving** in the cockpit. Leave game output off while you check the view monitor.
4. Start the game. While parked, face the center of the screen and press the shortcut shown under **Auto center**. Look at the crosshair until centering is confirmed, then choose **Allow game output**.
5. Look at the dashboard with just your eyes, turn your head to check a mirror, then face forward. Save the settings you like. Game output starts off each time.

**Upgrading from 2.1.0** — Close the game and UNVET. Open [standalone U.N. Package Manager for Windows x64](https://github.com/usagi/un-packagemanager/releases/download/2.12.1/un-packagemanager-2.12.1-windows-x86_64.zip), select **Choose** next to **Add from a folder** in **Settings**, pick the folder containing `unvet-desktop.exe`, confirm the version and path, then choose the backup and migration action. Keep your existing configuration in place. [Illustrated changes](docs/releases/2.2.0/README.md) · [Migration and recovery in Japanese](docs/migration-2.2.md)

## Tune the view

![Driving mode with Head start, Sensitivity and Hold in the Basic tab](docs/releases/2.2.0/cockpit-en.png)

| What you notice | What to try |
| --- | --- |
| Turning toward the mirror takes too much effort | Reduce **Head start** under **Basic**. |
| The view slips back while reading the mirror | Increase **Hold** under **Basic**. |
| Checking the instruments moves the camera | Increase the downward dead zone under vertical settings. |
| The game also responds to a shortcut | Check the base key in the game bindings, then use the shortcut suggestions. |

## Architecture

The Rust [mapping core](crates/core/) sits between the input adapters and [game output](crates/output-ets2/). [UNLink](crates/input-unmf-z/) carries UNMF 2 motion frames locally. The [native cockpit](apps/native/) uses UNUIT to display head, eye and mapped view independently. VMC/OSC forwarding can feed a second application while UNVET controls the game camera.

The [MIT license](LICENSE) covers the project code. See [third-party notices](THIRD_PARTY_NOTICES.md) for bundled components.

## License and official branding

Our code, themes and action pictograms are MIT licensed. Official names, brand and product logos and app icons (including tray icons) are separate. You may use and redistribute official releases unchanged with notices intact, copy the assets as part of the source and build locally, and use them for accurate identification in coverage, reviews, support or compatibility guides. Keep logos and icons unchanged except for proportional downscaling. Do not imply endorsement. When distributing a modified or independent build, use your own name and icons, retain attribution and do not use official logos as your branding. Standalone redistribution, modification or reuse of brand assets requires separate permission. Statutory rights and prior permissions remain unaffected. Standalone works and third-party assets retain their own terms.
