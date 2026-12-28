# Set up rsMeter

rsMeter measures stereo audio. To hear your track as you watch the meter,
[install the plug-in](#install) in your recording software. To inspect a
WAV file or live input in silence, [run the app](#standalone).
For a modular patch, use [Meter for VCV Rack 2](https://robhanlon22.github.io/rsAirwindows/meter/rack/).

<!-- downloads -->

<h2 id="standalone">Run the app</h2>

1. Open `dist/rsMeter.app` on macOS, `dist/rsMeter.exe` on Windows, or
   `dist/rsMeter` on Linux. The window title shows the build number.
2. Drop a WAV onto the window or choose **Open WAV** (<kbd>⌘O</kbd> on
   macOS, <kbd>Ctrl+O</kbd> elsewhere). The file advances silently at
   its own sample rate. The app has no audio output.
3. Press <kbd>H</kbd> to hold the sweep on an attack. Press it again
   to resume from the same sample. Press <kbd>R</kbd> to clear the
   trace and score.

At **Finished**, the last sweep stays visible. Reopen the file to measure
it from the beginning. Use the [three lanes](https://robhanlon22.github.io/rsAirwindows/meter/#sweep)
to compare the attack with the rest of the note.

### Measure live input

Choose **Stop** if a file is running, then **Start input** to measure
the default device. Allow microphone access if prompted. **Stop** releases
the device. If you pause the display, rsMeter skips the live audio that
arrives until you resume.

The app reads the first two channels of a WAV or live input. If the
source is mono, both sides of the meter show the same signal.

<h2 id="install">Install a plug-in</h2>

<!-- folders -->

For experimental AUv3, move `rsMeter.app` to Applications and open it
once. Leave the extension inside the app. AUv2 and AUv3 use different
plug-in IDs.

<!-- /folders -->

For LV2, copy the entire `.lv2` folder to `~/.lv2/`. The optional time
input follows playback. Without transport information the sweep runs
freely.

<h3 id="check">Check the plug-in</h3>

Reopen your host and rescan. Look for **rsMeter** under **rsAirwindows**.
Insert it on a stereo track and start playback. Click the plot to hold
the sweep. The audio should continue unchanged. Double-click to clear
the sweep and score and follow playback again.

The AUv2 editor fits the available screen on first use. Resize it in
your host to keep that size when you reopen the window.

<!-- i686 -->

<h3 id="rack">VCV Rack 2</h3>

On Apple silicon or x86-64 Linux, build the `.vcvplugin` package separately.
See [Meter for VCV Rack 2](https://robhanlon22.github.io/rsAirwindows/meter/rack/)
to patch the meter and hold a sweep with a gate.
