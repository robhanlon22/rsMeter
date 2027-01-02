# rsMeter

Stereo peak, slew and zero-crossing interval meter. No modification of the input signal.

![Four falling Zero cross traces line up with rising peaks below a blue ribbon and its striped cursor](rsMeter.png)

Zero-crossing intervals, peak amplitudes and slew on a common time axis.

<h2 id="sweep">Read the sweep</h2>

Each column aggregates a measurement window for both channels (approximately 43 ms at 48 kHz). The sweep overwrites its oldest columns. Peak and slew maxima need not occur at the same sample.

**Zero cross** tracks the longest time the waveform stays on the same
side of zero in each column. Longer gaps put the dots lower down. The
frequency scale helps you follow a single tone. In a mix, several notes
can produce the same gap, so the scale can’t tell you which note is playing.

**Peak** shows how far the signal gets from zero in each channel. Near
silence, the dots and solid trace disappear. Red streaks rise from the
bottom as the peaks approach full scale. Lower the level going into the
meter to see them recede.

**Slew** shows the biggest change from one sample to the next. A very
sharp change can put a dot above the lane.

Read each dot’s position for its value. The three dots for one channel
share a color. When the peak dot is large, all three are blue. For
smaller peak dots, red means the slew dot sits higher in its lane than
the peak dot does in its own. Otherwise the dots are green. The solid
trace is dark on a light background and pale on a dark one.

<h2 id="score">How the score works</h2>

The score measures correlation and distribution across the three readings, not loudness. Compare identical passages from the same version, resetting the meter before each pass.

The striped cursor in the top ribbon shows where the dots cluster.
Darker stripes mark denser rows. When the dots spread more evenly, the
cursor widens. The display flashes when the three moving bars line up.
Closer alignment and a more even spread both tend to lower the score.

Quiet parts of a fade carry extra weight. The meter also gives more
weight to sustained rises than to brief jumps. The lowest displayed
score is 1. A dash means the meter can’t calculate a score yet or the
score is 1,000 or higher. See the [scoring formula](https://github.com/robhanlon22/rsMeter/blob/main/PORTING.md#score-since-020)
for the exact calculation.

<h2 id="controls">Controls</h2>

| Control | Gesture | Result |
| --- | --- | --- |
| **Hold** / **Resume** | Click the button or the plot. | Pause or resume measurement. |
| **Reset** | Click the button or double-click the plot. | Clear the sweep and score. Follow the host transport again. |
| Window size | Resize the window. | Change the history span. Small windows show a compact score. |

Tab / Shift+Tab moves focus; Enter / Space activates the focused button when the host forwards keys. The sweep follows host transport where available. Click the plot to override hold/resume; double-click resets and resumes transport following.

## Differences from Airwindows Meter

Resizing changes how much history you see and keeps the score intact.
Closing and reopening the editor rebuilds the score from up to about
220 seconds of retained measurements. If you measure a longer passage,
the score can change when you reopen the editor.

The right channel’s **Zero cross** marker uses the right channel’s
peak for both its width and its height.

Chris’s Meter and rsMeter have separate plug-in IDs. You can install
both and compare them on the same track.
