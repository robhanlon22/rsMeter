# rsMeter

rsMeter is a stereo meter that shows the peak level of a signal, how
sharply it changes, and the time between zero crossings. Insert the
plug-in on a track or a mix bus to watch all three readings as the music
plays. It leaves the audio unchanged.

## Follow a drum hit

Play a kick drum over a steady bass note. Find a hit in **Peak** and
look straight down at **Slew** for the sharp change at the start of
the hit. Look up at **Zero cross** as the bass rings out. Click the
plot to freeze the picture while the music keeps playing.

![Four falling Zero cross traces line up with rising peaks below a blue ribbon and its striped cursor](rsMeter.png)

Follow the solid trace down toward 100 Hz in **Zero cross**. In the same
columns below, the peak rises toward −6 dB while the slew drops.

<h2 id="sweep">Read the sweep</h2>

The moving cursor draws a column about every 43 milliseconds. Each
column shows both channels. When the cursor reaches the right edge,
it starts again on the left and writes over the oldest measurements.
Widen the window to see a longer stretch of audio.

A column summarizes a short stretch of sound. Its highest peak and
sharpest change can come from different samples. Solo the drum track
if another instrument makes the attack hard to pick out.

**Zero cross** tracks the longest time the waveform stays on the same
side of zero in each column. Longer gaps put the dots lower down. The
frequency scale helps you follow a single tone. In a mix, several notes
can produce the same gap, so the scale can’t tell you which note is playing.

**Peak** shows how far the signal gets from zero in each channel. Near
silence, the dots and solid trace disappear. Red streaks rise from the
bottom as the peaks approach full scale. Lower the level going into the
meter to see them recede.

**Slew** shows the biggest change from one sample to the next. A drum
hit and a sustained note can have the same peak, but the drum’s attack
usually puts its slew dot higher. A very sharp change can put a dot above
the lane.

Read each dot’s position for its value. The three dots for one channel
share a color. When the peak dot is large, all three are blue. For
smaller peak dots, red means the slew dot sits higher in its lane than
the peak dot does in its own. Otherwise the dots are green. The solid
trace is dark on a light background and pale on a dark one.

<h2 id="score">How the score works</h2>

The score summarizes how the three readings move together over a
passage. It has no loudness units. Use it to compare two passes of the
same music. A lower number alone can’t tell you which mix sounds better.

1. Open the same version of rsMeter for both mixes. Leave the editor open.
2. Click **Reset** immediately before each pass.
3. Play the same section for the same length of time. Compare the scores
   and look for places where the three traces differ.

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

Look for the score and buttons below the scale or along the bottom
of the window. In compact view they replace the scale, keeping the
trace clear. If your host forwards keys, press Tab or Shift+Tab to
move between buttons. Press Enter or Space to use the focused button.

When you stop playback partway through a song, the plug-in pauses the
sweep if your recording software tells it where you stopped. Click the
plot to reverse that behavior. Double-click to clear the display and
follow playback again.

## Differences from Airwindows Meter

Resizing changes how much history you see and keeps the score intact.
Closing and reopening the editor rebuilds the score from up to about
220 seconds of retained measurements. If you measure a longer passage,
the score can change when you reopen the editor.

The right channel’s **Zero cross** marker uses the right channel’s
peak for both its width and its height.

Chris’s Meter and rsMeter have separate plug-in IDs. You can install
both and compare them on the same track.
