# rsMeter for VCV Rack 2

The rsMeter module lets you inspect one voice of a polyphonic patch
while every voice passes through. To keep the original signal path and
timing, branch a cable to the meter and leave **THRU L** and **THRU R**
empty.

## Install the module

Use the complete `.vcvplugin` file from [your local build](#build).
In Rack, choose **Help → Open user folder**, then quit Rack. Copy the
file into the matching folder and relaunch Rack. Rack unpacks it for you.

| Platform | File ending | Folder inside the Rack user folder |
| --- | --- | --- |
| Apple silicon | `-mac-arm64.vcvplugin` | `plugins-mac-arm64/` |
| x86-64 Linux | `-lin-x64.vcvplugin` | `plugins-lin-x64/` |

## Follow a voice

1. Add **rsAirwindows → Meter**. Connect a polyphonic source to **IN L**.
   With **IN R** empty, the meter shows the selected voice on both sides.
2. Turn **CH** from 1 to 2. If the second voice is playing, a fresh trace
   appears. Changing **CH** or either input’s channel count clears the
   previous measurement.
3. Connect **IN R** to compare the same channel on two cables. A mono input
   supplies the same reading for all 16 positions. A polyphonic input
   contributes zero for a missing voice. If neither cable supplies the
   selected voice, the sweep waits.

The meter treats ±5 V as full scale. **THRU L** copies only **IN L**,
and **THRU R** copies only **IN R**. Each output carries all its input
channels through hold, reset, and bypass. The module copies them during
the same processing step. [Each Rack cable adds one sample of delay](https://vcvrack.com/manual/VoltageStandards).

## Capture a phrase

Send a rising edge to **TRIG** at the start of the phrase. Raise **GATE**
at the end to keep the trace visible. If the display stays blank, check
whether **GATE** was already high when you reset.

| Control | Effect on the display |
| --- | --- |
| **HOLD** | Toggles a manual hold. The button lights for either manual hold or a high gate. |
| **GATE** | Holds while high. Releasing it leaves any manual hold in effect. |
| **RESET** or **TRIG** | Clears the sweep, incomplete measurement, score, and manual hold. A high gate keeps the cleared display frozen. |

Both control inputs switch high at 1 V and return low at 0.1 V.
Bring **TRIG** low between resets. See the
[meter guide](https://robhanlon22.github.io/rsAirwindows/meter/)
to read the three lanes and the score.

## Build

Start in the [rsMeter source folder](https://github.com/robhanlon22/rsMeter#build).
Follow the [Rack build requirements](https://github.com/robhanlon22/rsMeter/blob/main/CONTRIBUTING.md#vcv-rack-2).
Set `RACK_DIR` to the unpacked Rack 2 SDK directory containing `plugin.mk`,
then run both commands from the workspace root.

```sh
cargo xtask package rack
cargo xtask verify rack
```

The package appears in `dist/`. Verification loads the staged module with
the SDK and leaves your Rack user folder alone.
