# rsMeter for VCV Rack 2

The Meter module shows the peak level, slew, and zero crossings of one
stereo voice in a patch. Every channel passes through at its original
voltage. The panel follows Rack’s light or dark panel preference.

<!-- patch -->

<h2 id="patch">Patch the meter</h2>

1. Add **rsAirwindows → Meter** and connect your signal to **IN L**
   and **IN R**.
2. Patch **THRU L** and **THRU R** to the next module, or leave the
   outputs unconnected to monitor in parallel. Meter copies each input
   in the same processing step, including during hold, reset and bypass.
   Rack delays each cable by
   [one sample](https://vcvrack.com/manual/VoltageStandards). Monitoring
   in parallel keeps the timing of the original path.
3. Use **CH** to select a pair of channels from 1 to 16. Changing
   channels starts a fresh trace. So does changing the channel count on
   either input. Follow the [zero-crossing, peak and slew lanes](https://robhanlon22.github.io/rsAirwindows/meter/#sweep)
   to read the signal. The meter treats ±5 V as full scale.

<h2 id="polyphony">Mono and polyphonic signals</h2>

One input cable feeds both sides of the measurement. Its signal still
leaves only the corresponding output. A mono cable supplies the same
reading for every **CH** setting. A polyphonic cable contributes zero
for a missing voice. If neither cable supplies the selected voice, the
sweep waits.

For example, connect a four-voice chord to the left input and a mono
bass to the right. Turn **CH** from 1 to 4 to compare each note with the
same bass. The left output still carries all four notes.

<h2 id="hold">Hold and reset</h2>

To capture a phrase, start with **GATE** low. Send a rising edge to
**TRIG** on the first beat, then raise **GATE** after the last note
to freeze the sweep.

Press **HOLD** to freeze or resume the sweep manually. The button lights
for either a manual hold or a high gate. A manual hold stays on when
the gate falls.

**RESET** and a rising edge at **TRIG** both clear the sweep, the partial
measurement window, the score, and the manual hold. If you reset with
**GATE** high, the display stays blank until the gate falls. Both control
inputs switch on at 1 V and rearm at 0.1 V. Bring **TRIG** low between
resets.

<!-- credits -->

Chris Johnson created [Airwindows Meter](https://github.com/airwindows/Meter).
[Support Chris on Patreon](https://www.patreon.com/airwindows).
