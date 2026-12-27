# rsMeter

See how bass, peaks and transients move together. Insert the meter on a
stereo track or mix bus, or open a WAV in the standalone app.

## What to look for

Loop a passage with a kick and a sustained bass note. Watch the bass
settle in the top lane. Follow a kick down the same column to see its
peak and how sharply it starts. Click the plot to hold that moment.

![Four falling Zero cross traces line up with rising peaks below a blue ribbon and its striped cursor](rsMeter.png)

Follow the solid trace down toward 100 Hz in **Zero cross**. In the same
columns below, the peak rises toward −6 dB while the slew drops.

<h2 id="sweep">Read the sweep</h2>

The cursor advances about every 43 milliseconds. Both channels share a
column. When the cursor reaches the right edge it overwrites the oldest
measurements. Widen the editor to see more history.

The trace is dark on light backgrounds and pale on dark backgrounds.
Read dots in the same column to compare the three measurements.
Blue marks larger peak dots. For smaller ones, red means the slew
marker is higher in its lane than the peak marker is in its own.
The remaining dots are green. Each dot’s height gives its value.

**Zero cross.** Longer gaps between sign changes land lower. Use the
frequency marks as a guide for simple tones. Several notes playing
together can produce the same interval.

**Peak.** Each dot marks a channel’s highest absolute sample. Near
silence, the dots and solid trace disappear. Peaks near full scale leave
red streaks that rise from the bottom of the lane. Lower the level before
the meter to see them recede.

**Slew.** Larger changes between adjacent samples reach higher. Compare
the attack of a kick with its tail. Two sounds can reach the same peak
with very different slew. A sharp transient can put a slew dot above the
top of its lane.

<h2 id="score">How the score works</h2>

Follow the striped cursor across the ribbon at the top. Darker stripes
show where the dots cluster. The cursor widens as the dots spread more
evenly across the rows.

The meter flashes when the three moving bars line up. Close alignment
and an even spread of ribbon dots both tend to lower the score. Quiet
parts of a fade carry extra weight. The score favors sustained builds:
increases in the running balance ratio are tracked gradually, while
decreases are tracked immediately. The displayed score cannot go below 1.

The score accumulates over time and has no loudness units. A dash means
the score is undefined or at least 1,000. To compare two mixes, use the
same version of rsMeter, reset before each pass, and play the same
passage for the same duration. Keep the editor open throughout both
passes.

<h2 id="controls">Controls</h2>

| Control | Gesture | Result |
| --- | --- | --- |
| **Hold** / **Resume** | Click the button or the plot. | Pause or resume measurement. |
| **Reset** | Click the button or double-click the plot. | Clear the sweep and score. Follow the host transport again. |
| Window size | Resize the window. | Change the history span. Small windows show a compact score. |

Look for the score and buttons below the scale or along the bottom
of the window. In compact view they replace the scale, keeping the
trace clear. If your host forwards keys, press Tab or Shift+Tab to
move between buttons. Press Enter or Space to use the focused button.

If your host reports a stopped playhead past the start, the meter pauses
automatically. A click reverses that behavior. In the plug-in, the audio
passes through unchanged.

## Differences from Airwindows Meter

The Rust port draws its own GPUI editor. Resizing changes the visible
history and keeps the score intact. Closing and reopening the editor
rebuilds the score from up to about 220 seconds of retained measurements.
After a longer pass, the score can change when you reopen the editor.
The right bass marker uses the right channel’s peak for both dimensions.

Chris’s Meter and rsMeter have separate plug-in IDs. You can install
both and compare them on the same track.
