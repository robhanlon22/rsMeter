# rsMeter for VCV Rack 2

**rsAirwindows → Meter** lets you watch one voice of a chord while
every voice passes through at its original voltage. The meter treats
±5 V as full scale. To keep the timing of the original path, branch a
cable to the meter and leave **THRU L** and **THRU R** empty.

## Build

Start in the [rsMeter source folder](https://github.com/robhanlon22/rsMeter#build).
Follow the [Rack build requirements](https://github.com/robhanlon22/rsMeter/blob/main/CONTRIBUTING.md#vcv-rack-2).
Set `RACK_DIR` to the extracted Rack 2 SDK folder containing `plugin.mk`.
With the SDK in `~/Rack-SDK`, run these commands from the workspace root.

```sh
export RACK_DIR="$HOME/Rack-SDK"
cargo xtask package rack
cargo xtask verify rack
```

The package appears in `dist/`. Verification loads the staged module with
the SDK and leaves your Rack user folder alone.

## Install the module

In Rack, choose **Help → Open user folder**, then quit Rack. Copy the
complete `.vcvplugin` file from `dist/` into the matching folder and
relaunch Rack. Rack unpacks it for you.

| Platform | File ending | Folder inside the Rack user folder |
| --- | --- | --- |
| Apple silicon | `-mac-arm64.vcvplugin` | `plugins-mac-arm64/` |
| x86-64 Linux | `-lin-x64.vcvplugin` | `plugins-lin-x64/` |

## Follow a voice

**CH** selects the same channel (1–16) on both inputs. A mono input
gives the same reading at every setting. A missing voice on a polyphonic
cable reads as zero. If neither input carries the selected voice, the
sweep waits.

The [example patch](https://robhanlon22.github.io/rsAirwindows/meter/rack/#polyphony)
compares each note of a chord with the same bass line.

## Capture a phrase

**HOLD** and **GATE** work independently. A manual hold stays on when
the gate falls. See how to [capture a phrase with a trigger and gate](https://robhanlon22.github.io/rsAirwindows/meter/rack/#hold).
