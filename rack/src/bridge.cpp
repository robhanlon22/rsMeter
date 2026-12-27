// Rack 2 exposes its engine and panel as C++ classes. Voltages pass directly
// between SDK ports. Rust receives a read-only tap on the selected stereo pair.
#include <rack.hpp>
#include <atomic>

using namespace rack;
namespace
{
struct Audio;
struct Screen;
struct Handles
{
    Audio *audio;
    Screen *screen;
};
struct Quad
{
    float x, y, w, h;
    float fill[4];
    float radius, stroke;
    float edge[4];
};
struct Frame
{
    const Quad *quads;
    size_t count;
    uint32_t rate;
    int32_t score;
    int8_t signs[3];
    bool held, changed;
};
static_assert(sizeof(Quad) == 56 && sizeof(Frame) == 32);
static_assert(engine::PORT_MAX_CHANNELS == 16);

extern "C"
{
    Handles rsm_new();
    void rsm_free(Handles);
    void rsm_sample(Audio *, float rate, float left, float right, bool connected, bool hold,
                    bool reset);
    Frame rsm_frame(Screen *, float width, float height, bool dark);
}

enum
{
    Channel,
    Hold,
    Reset
};
enum
{
    Left,
    Right,
    Gate,
    Trig
};
enum
{
    Frozen,
    Cleared
};

struct Meter : engine::Module
{
    Handles handles = rsm_new();
    dsp::SchmittTrigger gate, trigger;
    dsp::BooleanTrigger holdButton, resetButton;
    bool manual = false;
    bool initialize = true;
    int previous = -1;
    std::atomic<int> channel{1};

    Meter()
    {
        config(3, 4, 2, 2);
        auto ch = configParam(Channel, 1, 16, 1, "Analysis channel");
        ch->snapEnabled = true;
        ch->smoothEnabled = false;
        configButton(Hold, "Toggle hold");
        configButton(Reset, "Clear and resume");
        configInput(Gate, "Hold gate");
        configInput(Trig, "Reset trigger");
        configLight(Frozen, "Held");
        configLight(Cleared, "Reset");
        for (int i : {Left, Right})
        {
            configInput(i, i == Left ? "Left" : "Right");
            configOutput(i, i == Left ? "Left through" : "Right through");
            configBypass(i, i);
        }
    }
    ~Meter() override { rsm_free(handles); }

    void onReset(const ResetEvent &event) override
    {
        engine::Module::onReset(event);
        initialize = true;
    }

    void process(const ProcessArgs &args) override
    {
        // Never depend on whether the analyzer is running to write the outputs.
        for (int i : {Left, Right})
        {
            int count = inputs[i].getChannels();
            outputs[i].setChannels(count);
            if (count)
                outputs[i].writeVoltages(inputs[i].getVoltages());
        }
        float selected = params[Channel].getValue();
        int voice =
            std::isfinite(selected) ? int(std::round(std::clamp(selected, 1.f, 16.f))) - 1 : 0;
        int l = inputs[Left].getChannels(), r = inputs[Right].getChannels();
        int source = (l * 17 + r) * 16 + voice;
        bool changed = previous != source;
        if (changed)
        {
            previous = source;
            channel.store(voice + 1, std::memory_order_relaxed);
        }

        // The gate and front-panel latch are independent. A reset clears the
        // latch but a still-high gate continues to hold the empty display.
        if (holdButton.process(params[Hold].getValue() >= .5f))
            manual = !manual;
        bool button = resetButton.process(params[Reset].getValue() >= .5f);
        bool edge = trigger.process(inputs[Trig].getNormalVoltage(0.f), .1f, 1.f);
        bool clear = initialize || button || edge;
        if (clear)
            manual = false;
        initialize = false;
        gate.process(inputs[Gate].getNormalVoltage(0.f), .1f, 1.f);
        bool held = manual || gate.isHigh();
        lights[Frozen].setBrightness(held);
        lights[Cleared].setBrightnessSmooth(button || edge, args.sampleTime);

        // A single cable is mirrored for measurement only. Mono fans out to
        // every voice. A missing channel in a polyphonic cable reads as zero.
        bool hasL = l == 1 || l > voice, hasR = r == 1 || r > voice;
        float left = hasL ? inputs[Left].getPolyVoltage(voice) : 0.f;
        float right = hasR ? inputs[Right].getPolyVoltage(voice) : 0.f;
        rsm_sample(handles.audio, args.sampleRate, l ? left : right, r ? right : left, hasL || hasR,
                   held, clear || changed);
    }
};

constexpr int Width = 26 * 15;
constexpr float Rail = 69, Top = 36, Height = 264, PlotWidth = Width - Rail - 8;
void rect(NVGcontext *vg, float x, float y, float w, float h, NVGcolor color)
{
    nvgBeginPath(vg);
    nvgRect(vg, x, y, w, h);
    nvgFillColor(vg, color);
    nvgFill(vg);
}

void text(NVGcontext *vg, float x, float y, float size, NVGcolor color, const char *label,
          int align = NVG_ALIGN_CENTER)
{
    nvgTextAlign(vg, align | NVG_ALIGN_MIDDLE);
    nvgFontSize(vg, size);
    nvgFillColor(vg, color);
    nvgText(vg, x, y, label, nullptr);
}

NVGcolor rgba(const float *v) { return nvgRGBAf(v[0], v[1], v[2], v[3]); }

void sweep(NVGcontext *vg, const Frame &frame, NVGcolor paper, NVGcolor rule)
{
    nvgSave(vg);
    nvgTranslate(vg, Rail, Top);
    nvgIntersectScissor(vg, 0, 0, PlotWidth, Height);
    if (!frame.count)
    {
        rect(vg, 0, 0, PlotWidth, Height, paper);
        for (int lane = 1; lane < 3; ++lane)
            rect(vg, 0, lane * Height / 3, PlotWidth, 1, rule);
    }
    for (size_t i = 0; i < frame.count; ++i)
    {
        const auto &q = frame.quads[i];
        if (!q.radius)
        {
            rect(vg, q.x, q.y, q.w, q.h, rgba(q.fill));
        }
        else
        {
            nvgBeginPath(vg);
            nvgCircle(vg, q.x + q.radius, q.y + q.radius, q.radius - q.stroke / 2);
            nvgFillColor(vg, rgba(q.fill));
            nvgFill(vg);
            nvgStrokeWidth(vg, q.stroke);
            nvgStrokeColor(vg, rgba(q.edge));
            nvgStroke(vg);
        }
    }
    nvgRestore(vg);
}

// Draw a sparse subset of the desktop scale at the same 600-unit positions.
void panel(NVGcontext *vg, int font, const Frame &frame, int channel)
{
    nvgSave(vg);
    const bool dark = settings::preferDarkPanels;
    const auto ink = dark ? nvgRGB(245, 245, 247) : nvgRGB(20, 38, 35);
    const auto soft = dark ? nvgRGB(194, 201, 213) : nvgRGB(43, 52, 66);
    const auto accent = dark ? nvgRGB(132, 222, 193) : nvgRGB(0, 78, 68);
    const auto face = dark ? nvgRGB(22, 32, 31) : nvgRGB(228, 236, 232);
    const auto paper = dark ? nvgRGB(20, 24, 25) : nvgRGB(255, 255, 255);
    const auto rule = dark ? nvgRGB(106, 131, 125) : nvgRGB(115, 135, 128);
    nvgFontFaceId(vg, font);
    rect(vg, 0, 0, Width, RACK_GRID_HEIGHT, face);
    rect(vg, 0, 0, Width, Top - 2, paper);
    text(vg, 10, 18, 15, soft, "rsMeter", NVG_ALIGN_LEFT);
    text(vg, 122, 18, 12, soft, "Score");
    char value[32];
    if (frame.score >= 0)
        std::snprintf(value, sizeof(value), "%d", frame.score);
    text(vg, 168, 18, 21, ink, frame.score < 0 ? "–" : value);
    if (frame.rate)
    {
        text(vg, 242, 18, 12, frame.held ? accent : soft, frame.held ? "HOLD" : "LIVE");
        std::snprintf(value, sizeof(value), "%g kHz", frame.rate / 1000.);
        text(vg, Width - 12, 18, 12, soft, value, NVG_ALIGN_RIGHT);
    }
    sweep(vg, frame, paper, rule);
    const char *names[] = {"ZERO", "PEAK", "SLEW"};
    for (int i = 0; i < 3; ++i)
    {
        float y = Top + i * Height / 3;
        rect(vg, 8, y, Rail - 8, 1, rule);
        text(vg, 10, y + 12, 11, ink, names[i], NVG_ALIGN_LEFT);
        if (frame.signs[i])
            text(vg, Rail - 12, y + 12, 14, frame.signs[i] > 0 ? accent : ink,
                 frame.signs[i] > 0 ? "+" : "−");
    }
    struct Tick
    {
        float y;
        const char *label;
    };
    for (auto t : {Tick{58, "1 kHz"},
                   {103.02f, "200 Hz"},
                   {130.02f, "100 Hz"},
                   {164.9f, "45 Hz"},
                   {260, "−6 dB"},
                   {301.02f, "−12 dB"},
                   {330.02f, "−18 dB"},
                   {364.9f, "−30 dB"},
                   {460, "exciting"},
                   {501.02f, "present"},
                   {530.02f, "absent"}})
        text(vg, Rail - 8, Top + t.y * Height / 600, 10, soft, t.label, NVG_ALIGN_RIGHT);
    rect(vg, Rail - 1, Top, 1, Height, rule);
    rect(vg, 8, Top + Height, Width - 16, 1, rule);
    rect(vg, 93, 311, 1, 56, rule);
    rect(vg, Width - 93, 309, 86, 60, ink);
    for (int i : {0, 1})
    {
        text(vg, 29 + 40 * i, 320, 10.5f, ink, i ? "IN R" : "IN L");
        text(vg, Width - 69 + 40 * i, 320, 10, face, i ? "THRU R" : "THRU L");
    }
    text(vg, 113, 320, 10, accent, "GATE");
    text(vg, 148, 320, 10, ink, "HOLD");
    std::snprintf(value, sizeof(value), "CH %d", channel);
    text(vg, 195, 320, 11, ink, value);
    text(vg, 242, 320, 10, ink, "RESET");
    text(vg, 277, 320, 10, accent, "TRIG");
    nvgRestore(vg);
}

struct Display : widget::Widget
{
    Frame frame{};
    int channel = 1;
    bool dark = settings::preferDarkPanels;
    Display()
    {
        box.size = Vec(Width, RACK_GRID_HEIGHT);
        frame.score = -1;
    }
    void draw(const DrawArgs &args) override
    {
        panel(args.vg, APP->window->uiFont->handle, frame, channel);
    }
};

struct Face : app::ModuleWidget
{
    Meter *meter;
    widget::FramebufferWidget *cache = new widget::FramebufferWidget;
    Display *display = new Display;

    explicit Face(Meter *m) : meter(m)
    {
        setModule(m);
        box.size = cache->box.size = display->box.size;
        cache->addChild(display);
        addChild(cache);
        for (int i : {Left, Right})
        {
            addInput(createInputCentered<DarkPJ301MPort>(Vec(29 + 40 * i, 347), m, i));
            addOutput(createOutputCentered<PJ301MPort>(Vec(Width - 69 + 40 * i, 347), m, i));
        }
        addInput(createInputCentered<DarkPJ301MPort>(Vec(113, 347), m, Gate));
        addInput(createInputCentered<DarkPJ301MPort>(Vec(277, 347), m, Trig));
        addParam(createParamCentered<RoundSmallBlackKnob>(Vec(195, 347), m, Channel));
        addParam(createLightParamCentered<VCVLightButton<MediumLight<YellowLight>>>(
            Vec(148, 347), m, Hold, Frozen));
        addParam(createLightParamCentered<VCVLightButton<MediumLight<BlueLight>>>(Vec(242, 347), m,
                                                                                  Reset, Cleared));
    }

    void step() override
    {
        // Rack can change the theme while a sweep is held or in the browser.
        if (display->dark != settings::preferDarkPanels)
        {
            display->dark = settings::preferDarkPanels;
            cache->setDirty();
        }
        if (meter)
        {
            auto frame = rsm_frame(meter->handles.screen, PlotWidth, Height, display->dark);
            int channel = meter->channel.load(std::memory_order_relaxed);
            if (frame.changed || frame.held != display->frame.held ||
                frame.rate != display->frame.rate || display->channel != channel)
                cache->setDirty();
            display->frame = frame;
            display->channel = channel;
        }
        app::ModuleWidget::step();
    }
};
} // namespace

void init(Plugin *plugin) { plugin->addModel(createModel<Meter, Face>("Meter")); }
