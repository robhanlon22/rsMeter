"""Regenerate the checked-in measurements from the pinned original, without JUCE.

Only the validation step uses C++. The analyzer loops, message dispatch, drawing
calculations, and idle callback come directly from the original Git objects.
Discard actual drawing calls. Model one idle tick and paint per complete window.
"""

import argparse
import os
import subprocess
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
REV = "abb9b21bc19a64fbe10612266fec32a0e0507684"


def read(name):
    return subprocess.check_output(["git", "show", f"{REV}:source/{name}"], cwd=ROOT, text=True)


def between(text, start, end):
    pos = text.index(start)
    return text[pos : text.index(end, pos)]


def loop(kind):
    src = read("PluginProcessor.cpp").split(f"AudioBuffer<{kind}>& buffer")[1]
    constants = between(src, "double windowSize", "for (int i")
    step = between(src, "if (audioPlaying !=", "*outL =")
    send = between(src, "if (windowCount >", "windowCount = 0;")
    return f"""
    void push({kind} left, {kind} right) {{
        double inputSampleL = left, inputSampleR = right;
        {constants}
        {step}
        {send}
        windowCount = 0;
        }}
    }}
    """


def oracle():
    header = read("PluginProcessor.h")
    ui = read("AirwindowsUI.h")
    paint = read("AirwindowsUI.cpp")
    # Capture the original cursor's row opacities before JUCE quantizes them.
    paint = paint.replace("float dotWeight =", "float dotWeight = cursorRows[trackDots] =")
    idle = read("PluginEditor.cpp")
    return (
        r"""
#include <array>
#include <cmath>
#include <cstdint>
#include <cstdio>
#include <string>
#include <vector>
using namespace std;
namespace juce {
    struct String {
        String() = default;
        String(int) {}
        String(const char*) {}
    };
    struct Colour {
        Colour() = default;
        Colour(int,int,int) {}
        static Colour fromFloatRGBA(float,float,float,float) { return {}; }
        float getFloatRed() const { return 0; }
        float getFloatGreen() const { return 0; }
        float getFloatBlue() const { return 0; }
    };
    namespace Colours { Colour white, black; }
}
struct Graphics {
    void setColour(juce::Colour) {}
    void setOpacity(float) {}
    void fillRect(float,float,float,float) {}
    void drawRect(float,float,float,float,float) {}
};
struct PluginProcessor {
    double rate;
    double getSampleRate() const { return rate; }
"""
        + between(header, "enum Parameters", "template <typename")
        + between(header, "double peakLeft", "private:")
        + r"""
    struct Queue {
        vector<AudioToUIMessage> messages;
        void push(AudioToUIMessage msg) { messages.push_back(msg); }
    } audioToUI;
"""
        + loop("float")
        + loop("double")
        + r"""
};
struct Display {
    void repaint() {}
    float markerAnimation = 0, markerFactor = 0;
"""
        + between(ui, "static constexpr int dataPoints", "\n};")
        + r"""
    array<float, totalBar> cursorRows{};
    void tick(const vector<PluginProcessor::AudioToUIMessage>& messages) {
        auto& meter = *this;
        bool repaintTS = false;
        for (auto msg : messages) {
"""
        + between(idle, "switch (msg.what)", "default:")
        + r"""
            default: break;
            }
        }
        // The source leaves spare bin 14 uninitialized. It is never read for scoring.
        Graphics g;
        float vS = 1;
"""
        + between(paint, "for (unsigned long count = 0", "float scaleFont")
        + f"""
        // The cursor radius uses the animation value before this paint's update.
        markerAnimation = animateUp;
        {between(paint, "float scoreFactor = ", ";")};
        markerFactor = scoreFactor;
        if (indicateUp) {between(paint, "animateUp = ", ";")};
        {between(paint, "else animateUp = ", ";")};
        """
        + r"""
    }
};
template<class T>
void run(int hz) {
    PluginProcessor processor{};
    processor.rate = hz;
    Display meter{};
    meter.resetArrays();
    int n = 0;
    int period = 1 + int((1881.0 / 44100.0) * hz);
    uint32_t seed = 12345;
    int windows = hz == 48000 ? 1344 : 16;
    for (int w = 0; w < windows; w++) {
        for (int i = 0; i < period; ++i, ++n) {
            // Binary fractions give both languages exactly the same samples.
            seed = seed * 1664525u + 1013904223u;
            double a = ((int(seed >> 16) - 32768) / 32768.0);
            double b = ((int(seed & 65535) - 32768) / 32768.0);
            double level = (1 + ((w * 7) % 31)) / 32.;
            double l = ((n / (2 + w % 191)) & 1 ? 1. : -1.) * level + a * 0.125;
            double r = ((n / (3 + w % 107)) & 1 ? 0.5 : -0.5) * level + b * 0.25;
            if (w == 0) l = r = 0;
            if (w == 1) { l = i == 0 ? -1.25 : 0; r = 0.25; }
            if (w == 2) { l = -0.125; r = i % 8 ? 0 : 0.5; }
            if (w >= 8 && w < 12) { l = a * 1.125; r = b; }
            if (w >= 832 && w < 896) {
                double fade = (895 - w) / 64.;
                l = ((n / (2 + w % 191)) & 1 ? 1. : -1.) * fade;
                r = ((n / (3 + w % 107)) & 1 ? 0.5 : -0.5) * fade;
            }
            if (w >= 896 && w < 912) l = r = 0;
            processor.push(T(l), T(r));
        }
        const auto& messages = processor.audioToUI.messages;
        if (messages.size() != 19) abort();
        meter.tick(messages);
        int window = w + 1;
        if (w < 16 || window % 32 == 0 || (window >= 895 && window <= 898)
                || (window >= 1278 && window <= 1282)) {
            int slot = w % meter.displayWidth;
            printf("%d,%zu,%d,%d", hz, sizeof(T)*8, w+1, period);
            for (int i = 0; i < 18; ++i) printf(",%.9g", messages[i].newValue);
            for (double x : {double(meter.peakBar), double(meter.slewBar), double(meter.bassBar),
                            double(meter.peakBarWidth), double(meter.slewBarWidth), double(meter.bassBarWidth),
                            meter.storeR, meter.storeG, meter.storeB, meter.wideFlash, meter.scoreNub,
                            meter.numberScore, double(meter.backP[slot]), double(meter.backK[slot]),
                            double(meter.markerAnimation), double(meter.indicateUp),
                            meter.cumulativePlus / meter.durationPlus, double(meter.markerFactor)}) printf(",%.12g", x);
            printf(",%.9g", meter.totalDotWeight / meter.highestDotWeight);
            for (int row = 1; row < meter.totalBar; ++row) printf(",%.9g", meter.cursorRows[row]);
            puts("");
        }
        processor.audioToUI.messages.clear();
    }
}
int main() {
    printf("hz,bits,window,period,peakL,peakR,slewL,slewR,zeroL,zeroR,beamSlewL,beamSlewR,beamLevelL,beamLevelR,beamZeroL,beamZeroR,depSlewL,depSlewR,depLevelL,depLevelR,depZeroL,depZeroR,peakBar,slewBar,bassBar,peakWidth,slewWidth,bassWidth,red,green,blue,flash,nub,score,mark,opacity,animation,rising,progress,factor,spread");
    for (int row = 1; row < Display::totalBar; ++row) printf(",row%d", row);
    puts("");
    for (int hz : {44100,48000,88200,96000,132300,176400,192000}) {
        run<float>(hz);
        run<double>(hz);
    }
}
"""
    )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--check", action="store_true", help="compare without rewriting the fixture")
    mode.add_argument("--output", type=Path, help="write fresh measurements outside the fixture")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="rsmeter-") as scratch:
        binary = Path(scratch) / "reference"
        subprocess.run(
            [
                os.environ.get("CXX", "c++"),
                "-std=c++20",
                "-O2",
                "-ffp-contract=off",
                "-x",
                "c++",
                "-",
                "-o",
                binary,
            ],
            text=True,
            input=oracle(),
            check=True,
        )
        result = subprocess.check_output([binary])
    fixture = ROOT / "validation/reference.csv"
    if args.check:
        if fixture.read_bytes() != result:
            raise SystemExit("The regenerated reference differs from validation/reference.csv")
        print(f"Matched {len(result.splitlines()) - 1} windows from {REV}")
    else:
        output = args.output or fixture
        output.write_bytes(result)
        print(f"Wrote {len(result.splitlines()) - 1} windows from {REV} to {output}")
