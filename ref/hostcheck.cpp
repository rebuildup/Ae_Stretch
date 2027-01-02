// ---------------------------------------------------------------------------
// ref/hostcheck.cpp — end-to-end check of the NEW host layer (Stretch.cpp)
// linked against the real Rust staticlib (librender_ffi.a), compared with the
// golden fixtures produced by the legacy kernel (verify/golden).
//
// - depth 8/16: full EffectMain pipeline (FRAME_SETUP + RENDER) must be
//   byte-identical to the legacy golden output.
// - depth 32: skipped at the host dispatch level. The legacy and new dispatch
//   are identical (world_flags DEEP -> 16bpp path, else 8bpp; a 32bpc world
//   carries no DEEP flag), so the float golden cannot be produced through
//   either host. The 32bpp core path is verified by the Rust golden test.
// ---------------------------------------------------------------------------
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <cmath>
#include <algorithm>
#include <string>
#include <vector>

#include "../external/adobe-sdk-stubs/AE_Effect.h"

A_Fixed stretch_ref_anchor_x_fixed = 0;
A_Fixed stretch_ref_anchor_y_fixed = 0;
size_t stretch_ref_pixel_bytes = 0;

#include "Stretch_Strings.cpp" // NOLINT
#include "Stretch.cpp" // NOLINT: the NEW host layer (root file, stub SDK)

// ---------------------------------------------------------------------------
// golden case list (must match ref/harness.cpp kCases)
// ---------------------------------------------------------------------------
namespace {

struct CaseDef {
    const char* name;
    int width, height;
    float shift_amount, angle_deg;
    int direction;
    int anchor_x, anchor_y;
    int pattern;
    uint32_t seed;
    int in_pad, out_pad;
    int ds_num, ds_den; // must match ref/harness.cpp kCases (cross-checked below)
};

const CaseDef kCases[] = {
    { "shift0_identity",            32, 24, 0.0f,   0.0f,  1, 11,  8,   0,  1,  5,  3, 1, 1 },
    { "tiny_shift_identity",        32, 24, 0.005f, 30.0f, 1, 16, 12,   0,  2,  0,  8, 1, 1 },
    { "micro_shift_both",       24, 16, 0.02f,  90.0f, 1, 12,  8,   0,  3,  1,  1, 1, 1 },
    { "horiz_both",             40, 28, 25.0f,  90.0f, 1, 13,  9,   0,  4,  0,  4, 1, 1 },
    { "horiz_forward",          40, 28, 25.0f,  90.0f, 2, 13,  9,   0,  5,  2,  6, 1, 1 },
    { "horiz_backward",         40, 28, 25.0f,  90.0f, 3, 27, 19,   0,  6,  2,  6, 1, 1 },
    { "vert_both",              32, 40, 30.0f,   0.0f, 1, 16, 20,   0,  7,  4,  0, 1, 1 },
    { "diag_both",              36, 26, 28.0f,  45.0f, 1, 18, 13,   0,  8,  8,  8, 1, 1 },
    { "diag_forward_odd",       33, 25, 33.0f,  37.0f, 2, 17, 12,   1,  9,  3,  5, 1, 1 },
    { "diag_backward",          33, 25, 19.0f, 143.0f, 3, 17, 12,   0, 10,  1,  7, 1, 1 },
    { "anchor_offscreen_neg",   28, 20, 15.0f,  63.0f, 1, -40, -25, 0, 11,  0,  2, 1, 1 },
    { "anchor_offscreen_pos",   28, 20, 15.0f,  63.0f, 2, 200, 150, 0, 12,  6,  6, 1, 1 },
    { "odd_width_halfalpha_edge", 33, 21, 11.0f, 90.0f, 2, 17, 10,   1, 13,  1,  1, 1, 1 },
    { "upper_limit_slider",     16, 12, 500.0f, 90.0f, 1,  8,  6,   0, 14,  0,  0, 1, 1 },
    { "boundary_last_rowcol",   34, 22, 17.0f,  90.0f, 1, 33, 21,   1, 15,  2,  2, 1, 1 },
    { "negative_angle",         30, 22, 23.0f, -45.0f, 2, 15, 11,   0, 16,  4,  4, 1, 1 },
    { "downsample_2_1",         32, 24, 20.0f,  37.0f, 1, 16, 12,   0, 17,  2,  3, 1, 2 },
};

uint32_t hash2(uint32_t x, uint32_t y, uint32_t seed)
{
    uint32_t h = seed + x * 374761393u + y * 668265263u;
    h = (h ^ (h >> 13)) * 1274126177u;
    h ^= h >> 16;
    return h;
}

void gen_pixel(int x, int y, int w, int h, int pattern, uint32_t seed,
               double* a, double* r, double* g, double* b)
{
    const uint32_t hh = hash2(uint32_t(x), uint32_t(y), seed);
    if (pattern == 0) {
        *r = (x < w / 2) ? 0.90 : 0.15;
        *g = (y < h / 2) ? 0.80 : 0.25;
        *b = (((x + y) % 7) < 3) ? 0.50 : 0.05;
        *r = std::fmod(*r + double(hh & 255) / 255.0 * 0.20, 1.0);
        *g = std::fmod(*g + double((hh >> 8) & 255) / 255.0 * 0.20, 1.0);
        *b = std::fmod(*b + double((hh >> 16) & 255) / 255.0 * 0.20, 1.0);
        *a = 0.30 + 0.70 * double(y) / double(h > 0 ? h : 1);
        if (x >= w / 4 && x < w / 4 + 4 && y >= h / 4 && y < h / 4 + 3) {
            *a = 0.0;
        }
        if (x == w - 3) *a = 0.50;
        if (x == w - 2) *a = 0.25;
    } else {
        *r = double(((y * 5) % 255) / 255.0);
        *g = double(((y * 3 + 17) % 255) / 255.0);
        *b = double(((y * 11 + 91) % 255) / 255.0);
        *a = ((y % 4) == 0) ? 0.85 : 0.35;
        if (x == 17) *a = 0.125;
        if (x == 18) *a = 0.375;
        if (x == 19) *a = 0.625;
        if (x == 20) *a = 0.875;
        if (x == w - 1 || y == h - 1) {
            *a = 1.0;
            *r = 0.75; *g = 0.5; *b = 0.25;
        }
        (void)hh;
    }
    if (*a < 0.0) *a = 0.0;
    if (*a > 1.0) *a = 1.0;
}

void write_pixel(uint8_t* p, int depth, double a, double r, double g, double b)
{
    if (depth == 8) {
        p[0] = uint8_t(std::lround(std::min(1.0, std::max(0.0, a)) * 255.0));
        p[1] = uint8_t(std::lround(std::min(1.0, std::max(0.0, r)) * 255.0));
        p[2] = uint8_t(std::lround(std::min(1.0, std::max(0.0, g)) * 255.0));
        p[3] = uint8_t(std::lround(std::min(1.0, std::max(0.0, b)) * 255.0));
    } else {
        auto q16 = [](double v) -> uint16_t {
            double x = std::lround(std::min(1.0, std::max(0.0, v)) * 32768.0);
            if (x > 32768.0) x = 32768.0;
            return uint16_t(x);
        };
        const uint16_t v[4] = { q16(a), q16(r), q16(g), q16(b) };
        for (int i = 0; i < 4; ++i) {
            p[2 * i] = uint8_t(v[i] & 0xff);
            p[2 * i + 1] = uint8_t(v[i] >> 8);
        }
    }
}

} // namespace

int main()
{
    const char* golden_root = "../verify/golden";
    int checked = 0, failed = 0;
    const int n_cases = int(sizeof kCases / sizeof kCases[0]);

    // -----------------------------------------------------------------
    // Automatic cross-check (review m4): the kCases table above must cover
    // EXACTLY the case names in the golden manifest.json generated by
    // ref/harness.cpp. A drifted table (missing or extra case) fails here
    // before any render, instead of silently skipping fixtures.
    // -----------------------------------------------------------------
    {
        FILE* mf = std::fopen((std::string(golden_root) + "/manifest.json").c_str(), "rb");
        if (!mf) {
            std::printf("hostcheck: cannot open %s/manifest.json\n", golden_root);
            return 1;
        }
        std::string manifest;
        char buf[4096];
        size_t got;
        while ((got = std::fread(buf, 1, sizeof buf, mf)) > 0) manifest.append(buf, got);
        std::fclose(mf);

        // Unique case names in the manifest: every occurrence of "case": "..." .
        std::vector<std::string> manifest_names;
        const std::string needle = "\"case\": \"";
        size_t pos = 0;
        while ((pos = manifest.find(needle, pos)) != std::string::npos) {
            const size_t start = pos + needle.size();
            const size_t end = manifest.find('"', start);
            if (end == std::string::npos) break;
            const std::string name = manifest.substr(start, end - start);
            if (std::find(manifest_names.begin(), manifest_names.end(), name) == manifest_names.end())
                manifest_names.push_back(name);
            pos = end;
        }
        std::vector<std::string> table_names;
        for (int ci = 0; ci < n_cases; ++ci) {
            const std::string name = kCases[ci].name;
            if (std::find(table_names.begin(), table_names.end(), name) == table_names.end())
                table_names.push_back(name);
        }
        if (manifest_names != table_names) {
            std::printf("hostcheck: case table out of sync with manifest.json\n");
            for (const std::string& n : table_names)
                if (std::find(manifest_names.begin(), manifest_names.end(), n) == manifest_names.end())
                    std::printf("  only in hostcheck table: %s\n", n.c_str());
            for (const std::string& n : manifest_names)
                if (std::find(table_names.begin(), table_names.end(), n) == table_names.end())
                    std::printf("  only in manifest: %s\n", n.c_str());
            return 1;
        }
        std::printf("hostcheck: case table matches manifest (%zu cases)\n", table_names.size());
    }

    for (int ci = 0; ci < n_cases; ++ci) {
        const CaseDef& c = kCases[ci];
        for (int depth : { 8, 16 }) {
            const int px = (depth == 8) ? 4 : 8;
            const long in_rowbytes = long(c.width) * px + c.in_pad;

            std::vector<uint8_t> in_buf(size_t(in_rowbytes) * size_t(c.height), 0);
            for (int y = 0; y < c.height; ++y) {
                for (int x = 0; x < c.width; ++x) {
                    double a, r, g, b;
                    gen_pixel(x, y, c.width, c.height, c.pattern, c.seed, &a, &r, &g, &b);
                    write_pixel(in_buf.data() + size_t(y) * size_t(in_rowbytes) + size_t(x) * px,
                                depth, a, r, g, b);
                }
            }

            PF_InData in_data;
            memset(&in_data, 0, sizeof in_data);
            in_data.downsample_x.num = c.ds_num; in_data.downsample_x.den = c.ds_den;
            in_data.downsample_y.num = c.ds_num; in_data.downsample_y.den = c.ds_den;
            in_data.time_scale = 1;

            PF_OutData out_data;
            memset(&out_data, 0, sizeof out_data);

            PF_ParamDef p_input, p_shift, p_anchor, p_angle, p_dir;
            memset(&p_input, 0, sizeof p_input);
            memset(&p_shift, 0, sizeof p_shift);
            memset(&p_anchor, 0, sizeof p_anchor);
            memset(&p_angle, 0, sizeof p_angle);
            memset(&p_dir, 0, sizeof p_dir);
            p_input.u.ld.world_flags = (depth == 16) ? PF_WorldFlag_DEEP : PF_WorldFlag_NONE;
            p_input.u.ld.data = in_buf.data();
            p_input.u.ld.rowbytes = in_rowbytes;
            p_input.u.ld.width = c.width;
            p_input.u.ld.height = c.height;
            p_shift.u.fs_d.value = double(c.shift_amount);
            p_angle.u.ad.value = A_Fixed(std::llround(double(c.angle_deg) * 65536.0));
            p_dir.u.pd.value = A_short(c.direction);

            PF_ParamDef* params[STRETCH_NUM_PARAMS + 1] = {
                &p_input, &p_shift, &p_anchor, &p_angle, &p_dir, nullptr
            };
            stretch_ref_anchor_x_fixed = A_Fixed(c.anchor_x) << 16;
            stretch_ref_anchor_y_fixed = A_Fixed(c.anchor_y) << 16;
            stretch_ref_pixel_bytes = size_t(px);

            PF_LayerDef output;
            memset(&output, 0, sizeof output);

            if (EffectMain(PF_Cmd_FRAME_SETUP, &in_data, &out_data, params, &output, nullptr) != PF_Err_NONE) {
                std::printf("FAIL %s_%d: frame setup error\n", c.name, depth);
                ++failed;
                continue;
            }
            if (out_data.width == 0) {
                out_data.width = c.width;
                out_data.height = c.height;
                out_data.origin.h = 0;
                out_data.origin.v = 0;
            }
            const long out_w = out_data.width;
            const long out_h = out_data.height;
            const long out_rowbytes = out_w * px + c.out_pad;
            std::vector<uint8_t> out_buf(size_t(out_rowbytes) * size_t(out_h), 0);

            output.world_flags = (depth == 16) ? PF_WorldFlag_DEEP : PF_WorldFlag_NONE;
            output.data = out_buf.data();
            output.rowbytes = out_rowbytes;
            output.width = out_w;
            output.height = out_h;
            in_data.output_origin_x = out_data.origin.h;
            in_data.output_origin_y = out_data.origin.v;

            if (EffectMain(PF_Cmd_RENDER, &in_data, &out_data, params, &output, nullptr) != PF_Err_NONE) {
                std::printf("FAIL %s_%d: render error\n", c.name, depth);
                ++failed;
                continue;
            }

            // Compare against the golden expected dump.
            std::string path = std::string(golden_root) + "/cases/" + c.name + "_" +
                               std::to_string(depth) + "/expected.raw";
            FILE* f = std::fopen(path.c_str(), "rb");
            if (!f) {
                std::printf("FAIL %s_%d: missing golden %s\n", c.name, depth, path.c_str());
                ++failed;
                continue;
            }
            std::vector<uint8_t> expected(size_t(out_rowbytes) * size_t(out_h));
            const size_t got = std::fread(expected.data(), 1, expected.size(), f);
            std::fclose(f);
            if (got != expected.size()) {
                std::printf("FAIL %s_%d: golden size mismatch\n", c.name, depth);
                ++failed;
                continue;
            }
            if (expected != out_buf) {
                size_t first = 0, count = 0;
                for (size_t i = 0; i < expected.size(); ++i) {
                    if (expected[i] != out_buf[i]) {
                        if (count == 0) first = i;
                        ++count;
                    }
                }
                std::printf("FAIL %s_%d: %zu differing bytes (first at %zu)\n",
                            c.name, depth, count, first);
                ++failed;
                continue;
            }
            ++checked;
        }
    }
    std::printf("hostcheck: %d matched, %d failed (depth 8/16 through EffectMain + rust core)\n",
                checked, failed);
    return failed == 0 ? 0 : 1;
}
