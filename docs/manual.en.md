# U.N. Virtual Eye Tracker User Manual

[日本語](manual.ja.md) · [README](../README.en.md)

## Quick start in 3 steps

1. **Open**: Open `unvet.exe` before the game. Face tracking comes from U.N. Motion or another app.
2. **Center your view**: Look at the middle of the screen and press **Auto center**.
3. **Send to the game**: While parked, press **Allow game output**. Output starts stopped every time.

**Trying the beta** — Close the current app, back up your settings and install the beta in a separate folder. To go back, close the beta and use the previous version with the settings you backed up.

When in doubt, look for the **gold button**. Only the next step you need is gold.

**Upgrading from an older version** — Update both sender and receiver to versions that support UNLink. Keeping your settings does not make a Zenoh-only app compatible. UNVET receives UNLink motion from Motion on this PC. Clear any old TCP address in connection settings, confirm, save and restart. For a different PC, use VMC / OSC.

## Screens

### Cockpit

Compare your head, your eyes, and the view sent to the game on the left. Tune the feel on the right. Changes apply right away and can be reverted until you press **Save all**.

![Cockpit](images/manual-home.png)

With **Driving**, glancing at the gauges does not move the view. It moves only when you turn your head toward a mirror.

### Input and connection

Choose the input in **App settings → Connection**. Save, then press **Restart now** to switch.

![Connection](images/manual-connection.png)

## FAQ

### Q1. It stays on "No input"
Use the gold button at the lower left to check the input. For U.N. Motion, choose **UNLink** and check that the U.N. Avatar target is on in U.N. Motion.

### Q2. The view in the game does not move
Check that "Game output off" is not shown and that head tracking is on in the game. Open UNVET before the game.

### Q3. The view returns before I finish checking a mirror
Raise **Hold** in **Driving → Basic**. To start with less head movement, lower **Head start**.

<details>
<summary>Details (controls, inputs, files, updates)</summary>

### Requirements
- Windows 10 or 11 (64-bit)
- If it does not open and reports a missing VCRUNTIME140.dll, install the [Visual C++ Redistributable (x64)](https://learn.microsoft.com/en-us/cpp/windows/latest-supported-vc-redist) from Microsoft.

### Hotkeys (default)
- Center view: `Ctrl+F8`
- Allow or stop game output: `Ctrl+Shift+F8`
- Undo centering: `Alt+F8`

Change them with the pencil on each key. UNVET warns you when a game already uses one.

### Keyboard in the window
- `Tab`, `Enter`: move to the next control, press it. On a slider, use `←` `→`, or `Enter` to type a value
- `Ctrl+S`: save all
- `Esc`: go back

### Inputs
| Input | How to use it |
| --- | --- |
| UNLink | Receives from U.N. Motion. Nothing to set up on the same PC. |
| VMC / OSC | Match the sender's port (39539 by default). |
| iFacialMocap | Set this PC as the destination on the iPhone (UDP 49983, TCP 49986). |

### Settings file
`config\unvet.toml` beside `unvet.exe`. Comments and unknown entries are kept.

### Updates and recovery
Open UNPackageManager from **App settings → Diagnostics, about & updates**. If an update was interrupted, UNVET stops at startup and tells you so. Recover with standalone UNPackageManager.

</details>
