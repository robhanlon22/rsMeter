# Code and credits

Chris Johnson wrote [Airwindows Meter](https://github.com/airwindows/Meter).
The analyzer and display algorithms in this port are based on that work.
The original [MIT license](LICENSE) applies.

The GPUI window bridge, shared CLAP, VST3, LV2, AUv2 and AUv3 adapters,
validation host helpers, packaging and release tools come from
[rsAirwindows](https://github.com/robhanlon22/rsAirwindows) at the revision
pinned in the source tree’s [Cargo.toml](https://github.com/robhanlon22/rsMeter/blob/main/Cargo.toml).
The window bridge carries the same
2026 MIT notice. Build workflows and contributor tools draw on
[rsAirwindows 0.10.0](https://github.com/robhanlon22/rsAirwindows/tree/0a172dba60d4782b2882fd92ecc871a296619fbb).
See [DEPENDENCIES.txt](DEPENDENCIES.txt) for Rust dependency notices,
including the LV2 bindings from lv2-sys. The Baseview 0.4.2 MIT notice
also applies to airwindows-baseview, the suite’s adaptation for X11
and 32-bit Windows.

Parts of the Audio Unit host interface and VST3 validation code are adapted
from [rsAirwindows](https://github.com/robhanlon22/rsAirwindows/tree/3f3ce647163aad8f9109b838003e1831474b9450).
Rack packaging and SDK validation draw on
[rsAirwindowsConsolidated](https://github.com/robhanlon22/rsAirwindowsConsolidated/tree/747d442517d0aff0f5acd8585bac5b53652f3dbf).
Their MIT notices follow.

The Rack module uses the [VCV Rack 2 SDK](https://vcvrack.com/manual/Building),
copyright VCV. The SDK and Rack host library are separate downloads.
Rack supplies the standard control graphics used in the panel. These
Component Library graphics are © 2016–2023 VCV, licensed under
[CC BY-NC 4.0](https://creativecommons.org/licenses/by-nc/4.0/).
See the [Rack 2.6.6 licenses](https://github.com/VCVRack/Rack/blob/v2.6.6/LICENSE.md)
or the SDK’s `LICENSE.html` for the plug-in exception and terms.

MIT License

Copyright (c) 2018 Chris Johnson
Copyright 2019-2026, Paul Walker

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
