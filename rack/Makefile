# Rack's SDK supplies the C++ ABI, linker rules and .vcvplugin archive.
ifndef RUST_LIB
$(error Set RACK_DIR and run cargo xtask package rack from the workspace)
endif
SOURCES := src/bridge.cpp
OBJECTS := $(RUST_LIB)
EXTRA_CXXFLAGS += -std=c++17
EXTRA_FLAGS += -fno-unsafe-math-optimizations
include $(RACK_DIR)/arch.mk
ifdef ARCH_MAC
EXTRA_LDFLAGS += -framework CoreFoundation -framework Security -Wl,-exported_symbol,_init
EXTRA_FLAGS += -mmacosx-version-min=11.0
DISPLAY_LIBS := -framework CoreFoundation -framework Security -framework OpenGL
endif
ifdef ARCH_LIN
EXTRA_LDFLAGS += -Wl,--exclude-libs,ALL
DISPLAY_LIBS := -lGL
endif
DISTRIBUTABLES += build/notices
ZSTD_COMPRESSION_LEVEL ?= 9
include $(RACK_DIR)/plugin.mk

.PHONY: notices
dist: notices
notices:
	mkdir -p build/notices
	cp ../LICENSE ../THIRD_PARTY.md ../DEPENDENCIES.txt README.md build/notices/

.PHONY: verify
verify:
	$(CXX) $(CXXFLAGS) ../validation/rack.cpp -L$(RACK_DIR) -lRack -o build/host
	DYLD_LIBRARY_PATH=$(RACK_DIR) LD_LIBRARY_PATH=$(RACK_DIR) build/host ./dist/$(SLUG)/$(TARGET)

# Use an external font and a real GL surface to check the display without
# installing a module. Neither the test executable nor font ships in the archive.
ifdef RACK_DISPLAY_FONT
.PHONY: display
verify: display
display:
	$(CXX) $(CXXFLAGS) -DGL_SILENCE_DEPRECATION ../validation/rack_display.cpp $(RUST_LIB) -L$(RACK_DIR) -lRack $(DISPLAY_LIBS) -o build/display
	DYLD_LIBRARY_PATH=$(RACK_DIR) LD_LIBRARY_PATH=$(RACK_DIR) build/display "$(RACK_DISPLAY_FONT)" build/display.png
endif
