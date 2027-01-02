# rsMeter

Read CONTRIBUTING.md for builds and tests, PORTING.md for the source map and prior corrections, and the airwindows-meter-sync skill for upstream updates.

Preserve Chris’s weirdness unless there’s a demonstrated problem. Keep Meter’s original measurements, scoring and display behavior unless the evidence supports a correction. Plug-ins pass audio through unchanged with zero latency.

Keep the audio path allocation-free and lock-free. Keep native unsafe code at the host boundary. Pin shared rsAirwindows crates to the same commit.

Fix the actual problem. Prefer focused existing tests, compare measurements against the original C++ in both precisions, and record intentional deviations in PORTING.md. Let CI cover the wider build matrix.

Write the manual for people using Meter, not people reading its source.
