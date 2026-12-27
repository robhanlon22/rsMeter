// Exercise the actual engine, history, panel paint and NanoVG output using
// the SDK. Rack adds its stock knob, jack and button widgets over this layer.
#ifdef NDEBUG
#undef NDEBUG
#endif
#include "../rack/src/bridge.cpp"
#include <cassert>
#include <stb_image_write.h>
#ifdef __APPLE__
#include <OpenGL/CGLRenderers.h>
#include <OpenGL/OpenGL.h>
#endif

int main(int argc, char **argv)
{
    assert(argc == 3);
    constexpr int W = Width * 2, H = 380 * 2;
#ifdef __APPLE__
    // Hosted Macs can lack a window-backed OpenGL context. Use Apple's
    // software renderer and the same Rack framebuffer on both platforms.
    CGLPixelFormatAttribute attributes[] = {kCGLPFARendererID,
                                            CGLPixelFormatAttribute(kCGLRendererGenericFloatID),
                                            CGLPixelFormatAttribute(0)};
    CGLPixelFormatObj format = nullptr;
    GLint count = 0;
    assert(CGLChoosePixelFormat(attributes, &format, &count) == kCGLNoError && count);
    CGLContextObj context = nullptr;
    assert(CGLCreateContext(format, nullptr, &context) == kCGLNoError);
    CGLReleasePixelFormat(format);
    assert(CGLSetCurrentContext(context) == kCGLNoError);
#else
    assert(glfwInit());
    glfwWindowHint(GLFW_VISIBLE, GLFW_FALSE);
    auto win = glfwCreateWindow(W, H, "rsMeter panel", nullptr, nullptr);
    assert(win);
    glfwMakeContextCurrent(win);
#endif
    assert(glewInit() == GLEW_OK);
    auto vg = nvgCreateGL2(NVG_ANTIALIAS | NVG_STENCIL_STROKES);
    assert(vg);
    auto surface = nvgluCreateFramebuffer(vg, W, H, 0);
    assert(surface);
    nvgluBindFramebuffer(surface);
    std::printf("OpenGL panel renderer: %s\n", glGetString(GL_RENDERER));
    int font = nvgCreateFont(vg, "panel", argv[1]);
    assert(font >= 0);
    Meter m;
    m.inputs[Left].channels = m.inputs[Right].channels = 16;
    m.inputs[Gate].channels = m.inputs[Trig].channels = 1;
    m.params[Channel].setValue(16);
    int64_t sample = 0;
    auto step = [&]() { m.process({44100.f, 1.f / 44100, sample++}); };
    settings::preferDarkPanels = true;
    auto update = [&]() {
        return rsm_frame(m.handles.screen, PlotWidth, Height, settings::preferDarkPanels);
    };
    auto render = [&](const Frame &frame) {
        glViewport(0, 0, W, H);
        glClear(GL_COLOR_BUFFER_BIT | GL_STENCIL_BUFFER_BIT);
        nvgBeginFrame(vg, Width, 380, 2);
        panel(vg, font, frame, m.channel.load());
        nvgEndFrame(vg);
        std::vector<unsigned char> data(W * H * 4);
        glReadPixels(0, 0, W, H, GL_RGBA, GL_UNSIGNED_BYTE, data.data());
        assert(glGetError() == GL_NO_ERROR);
        return data;
    };
    step();
    auto blank = update();
    assert(blank.changed && blank.score == -1 && blank.count > 20);
    auto empty = render(blank);
    // Only the selected last voice has audio. The other fifteen stay silent.
    uint32_t seed = 1;
    // Round the square edges so the slew dots stay in the lane we test.
    float left = 0, right = 0;
    for (int w = 0; w < 813; ++w)
    {
        float level = (1 + w * 7 % 31) / 32.f;
        for (int i = 0; i < 1882; ++i)
        {
            seed = seed * 1664525u + 1013904223u;
            float l = (sample / (2 + w % 191)) % 2 ? level : -level;
            float r = (sample / (3 + w % 107)) % 2 ? level * .5f : -level * .5f;
            left += .04f * (l + ((seed >> 16) / 32768.f - 1) * .125f - left);
            right += .04f * (r + ((seed & 65535) / 32768.f - 1) * .25f - right);
            m.inputs[Left].setVoltage(5 * left, 15);
            m.inputs[Right].setVoltage(5 * right, 15);
            step();
        }
    }
    auto live = update();
    assert(live.changed && !live.held && live.count > 1000 && live.rate == 44100);
    assert(live.score >= 0 && live.score < 1000);
    auto pixels = render(live);
    // Check each lane below the ribbon and away from the cursor flash.
    for (int lane = 0; lane < 3; ++lane)
    {
        int changed = 0;
        for (int y = 0; y < 150; ++y)
            for (int x = 2 * Rail; x < 2 * (Rail + PlotWidth / 3); ++x)
            {
                int row = H - 1 - int(2 * (Top + lane * Height / 3)) - 24 - y;
                int idx = 4 * (row * W + x);
                changed += std::abs(int(pixels[idx]) - int(empty[idx])) > 15;
            }
        assert(changed > 1000);
    }
    assert(stbi_write_png(argv[2], W, H, 4, pixels.data() + W * (H - 1) * 4, -W * 4));
    m.inputs[Gate].setVoltage(5);
    for (int i = 0; i < 10000; ++i)
        step();
    auto frozen = update();
    assert(frozen.held && !frozen.changed && frozen.score == live.score);
    settings::preferDarkPanels = false;
    auto light = update();
    assert(light.held && light.changed && light.score == live.score && light.count == live.count);
    auto day = render(light);
    assert(!update().changed);
    const int background = 4 * (W * 4 + 4);
    assert(pixels[background] < 50 && day[background] > 200);
    auto path = std::string(argv[2]) + ".light.png";
    assert(stbi_write_png(path.c_str(), W, H, 4, day.data() + W * (H - 1) * 4, -W * 4));
    settings::preferDarkPanels = true;
    auto restored = update();
    assert(restored.changed && restored.held && restored.score == live.score);
    m.inputs[Trig].setVoltage(5);
    step();
    auto cleared = update();
    assert(cleared.changed && cleared.held && cleared.count == blank.count && cleared.score == -1);
    m.inputs[Gate].setVoltage(0);
    for (int i = 0; i < 4000; ++i)
        step();
    assert(update().count > blank.count);
    m.params[Channel].setValue(1);
    step();
    assert(update().count == blank.count);
    nvgluBindFramebuffer(nullptr);
    nvgluDeleteFramebuffer(surface);
    nvgDeleteGL2(vg);
#ifdef __APPLE__
    CGLSetCurrentContext(nullptr);
    CGLReleaseContext(context);
#else
    glfwDestroyWindow(win);
    glfwTerminate();
#endif
    std::printf("NanoVG: %zu live primitives, score %d, both themes, three lanes, hold, trigger and channel "
                "change passed\n",
                live.count, live.score);
}
