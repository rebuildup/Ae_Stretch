# Reference harness for the legacy Stretch render kernel (SUPERVISION.md §5.3).
#
#   make -C ref               build the golden generator and the bench library (-O2)
#   make -C ref golden        (re)generate verify/golden/ raw dumps + manifest.json
#   make -C ref hostcheck     E2E: NEW host layer + real Rust staticlib vs golden
#                             (requires cargo build --release -p render-ffi in the repo root (crates/ workspace);
#                             cross-checks the hostcheck case table against manifest.json)
#   make -C ref clean         remove build artifacts
#
# GOLDEN_OUT overrides the output directory (default ../verify/golden), e.g.
#   make -C ref golden GOLDEN_OUT=.tmp/golden-check
# to regenerate into a scratch directory and diff against the committed files.

CXX      ?= g++
CXXFLAGS ?= -O2 -std=c++17 -ffp-contract=off -Wall -Wextra -Wno-unused-parameter -I../external/adobe-sdk-stubs -pthread
GOLDEN_OUT ?= ../verify/golden

all: ref_harness libstretch_ref.a

ref_harness: harness.cpp legacy/Stretch.cpp legacy/Stretch.h legacy/Stretch_Strings.cpp $(wildcard ../external/adobe-sdk-stubs/*.h)
	$(CXX) $(CXXFLAGS) harness.cpp -o $@

libstretch_ref.a: reflib.cpp legacy/Stretch.cpp legacy/Stretch.h legacy/Stretch_Strings.cpp $(wildcard ../external/adobe-sdk-stubs/*.h)
	$(CXX) $(CXXFLAGS) -c reflib.cpp -o reflib.o
	ar rcs $@ reflib.o

golden: ref_harness
	./ref_harness "$(GOLDEN_OUT)"

clean:
	rm -f ref_harness libstretch_ref.a reflib.o

.PHONY: all golden clean

# End-to-end check: the NEW host layer (../Stretch.cpp) linked against the
# real Rust staticlib must reproduce the legacy golden fixtures byte-exactly
# for depths 8/16 through the full EffectMain pipeline (stub SDK).
# Requires: cargo build --release -p render-ffi (run in the repo root; crates/ workspace).
RUSTLIB = ../target/release/librender_ffi.a

hostcheck: hostcheck.cpp ../Stretch.cpp ../Stretch.h $(RUSTLIB) $(wildcard ../external/adobe-sdk-stubs/*.h)
	$(CXX) $(CXXFLAGS) -I.. -I. -I../external/adobe-sdk-stubs hostcheck.cpp $(RUSTLIB) -o hostcheck -lpthread -ldl -lm
	./hostcheck

.PHONY: hostcheck
