// Load the packaged binary through the public SDK only. No access to the
// Rust library, Rack installation, patch files or audio device is needed.
#ifdef NDEBUG
#undef NDEBUG
#endif
#include <rack.hpp>
#include <cassert>
#include <cstdio>
#include <cstring>
#include <dlfcn.h>
#include <memory>

using namespace rack;
static void check(plugin::Model *model)
{
    std::unique_ptr<engine::Module> m(model->createModule());
    assert(m && m->params.size() == 3 && m->lights.size() == 2);
    assert(m->inputs.size() == 4 && m->outputs.size() == 2);
    assert(m->paramQuantities[0]->snapEnabled);
    assert(m->paramQuantities[0]->minValue == 1 && m->paramQuantities[0]->maxValue == 16);
    for (auto &out : m->outputs)
        out.channels = 1;
    m->inputs[2].channels = m->inputs[3].channels = 1;
    int64_t index = 0;
    for (float rate : {44100.f, 48000.f, 96000.f, 192000.f})
    {
        m->onSampleRateChange({rate, 1 / rate});
        auto step = [&](bool bypass = false) {
            engine::Module::ProcessArgs args{rate, 1 / rate, index++};
            if (bypass)
                m->processBypass(args);
            else
                m->process(args);
            for (int side : {0, 1})
            {
                auto &in = m->inputs[side];
                auto &out = m->outputs[side];
                int n = in.getChannels();
                assert(out.getChannels() == std::max(n, 1));
                if (n)
                    assert(!std::memcmp(in.getVoltages(), out.getVoltages(), n * sizeof(float)));
                else
                    assert(out.getVoltage() == 0);
            }
        };
        for (int n : {16, 2, 0, 1, 8})
        {
            m->inputs[0].channels = n;
            m->inputs[1].channels = 16 - n;
            for (int side : {0, 1})
                for (int c = 0; c < m->inputs[side].getChannels(); ++c)
                    m->inputs[side].setVoltage(c ? (side ? -1.f : 1.f) * (c + .25f) : -0.f, c);
            for (int voice = 1; voice <= 16; voice++)
            {
                m->params[0].setValue(voice);
                step();
                step(true);
            }
        }
        auto held = [&]() { return m->lights[0].getBrightness() > .5f; };
        auto &gate = m->inputs[2], &trig = m->inputs[3];
        m->params[1].setValue(1.f);
        step();
        assert(held());
        m->params[1].setValue(0.f);
        gate.setVoltage(5.f);
        step();
        gate.setVoltage(0.f);
        step();
        assert(held());
        trig.setVoltage(1.f);
        step();
        assert(!held() && m->lights[1].getBrightness() == 1.f);
        // A held trigger must not clear a later manual latch on every sample.
        m->params[1].setValue(1.f);
        step();
        assert(held());
        m->params[1].setValue(0.f);
        m->params[2].setValue(1.f);
        step();
        assert(!held());
        m->params[2].setValue(0.f);
        trig.setVoltage(0.f);
        gate.setVoltage(1.f);
        step();
        assert(held());
        gate.setVoltage(.5f);
        step();
        assert(held());
        gate.setVoltage(.1f);
        step();
        assert(!held());
        for (int i = 0; i < 10000; ++i)
            step();
    }
}

int main(int argc, char **argv)
{
    assert(argc == 2);
    auto lib = dlopen(argv[1], RTLD_NOW | RTLD_LOCAL);
    if (!lib)
    {
        std::fprintf(stderr, "%s\n", dlerror());
        return 1;
    }
    auto start = reinterpret_cast<decltype(&::init)>(dlsym(lib, "init"));
    assert(start);
    {
        plugin::Plugin plugin;
        start(&plugin);
        assert(plugin.models.size() == 1);
        auto model = plugin.models.front();
        assert(model->slug == "Meter");
        check(model);
    }
    dlclose(lib);
    std::puts(
        "Rack Meter: four rates, exact polyphonic audio and bypass, hold, gate and trigger passed");
}
