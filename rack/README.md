# rsMeter for VCV Rack 2

In Rack, choose **Help → Open user folder**, then quit Rack. Put the
`.vcvplugin` in `plugins-mac-arm64/` on Apple silicon or `plugins-lin-x64/`
on x86-64 Linux. Launch Rack and add **rsAirwindows → Meter**.

Patch a stereo signal into **IN L** and **IN R**. Each **THRU** output copies
its input voltages and channels in the same processing step, even during
hold, reset or bypass. [Rack delays each cable by one sample](https://vcvrack.com/manual/VoltageStandards).
To keep the original signal path intact, monitor in parallel and leave
the outputs unpatched.

- **CH** selects one pair of channels, 1 through 16. Changing the selected
  channel starts a fresh trace. The other channels still pass through.
- One input cable drives both sides of the *measurement*. A mono input
  supplies the same value for every channel. An absent voice on a polyphonic
  cable contributes zero. The meter treats ±5 V as full scale.
- Press **HOLD** to freeze or resume analysis. A high **GATE** also freezes
  the display. Releasing the gate leaves a manual hold in place.
- Press **RESET** or send a rising edge to **TRIG** to clear the sweep,
  partial window, score and manual hold. A high gate still holds the meter.
  Both CV inputs go high at 1 V and low at 0.1 V.

See the [meter guide](https://robhanlon22.github.io/rsAirwindows/meter/)
for the scales, colored ribbon and score. To build from source, set
`RACK_DIR` to an unpacked Rack 2 SDK and run `cargo xtask package rack`
in the workspace root. Run `cargo xtask verify rack` to load the staged module.
