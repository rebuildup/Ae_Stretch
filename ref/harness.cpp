// ---------------------------------------------------------------------------
// ref/harness.cpp — golden generator for the legacy Stretch render kernel.
//
// Compiles the legacy plugin sources VERBATIM (ref/legacy/) against minimal
// AE SDK stubs (external/adobe-sdk-stubs/), emulates the AE host around the legacy
// FrameSetup/Render pipeline, and dumps fixed inputs plus expected outputs
// as raw byte buffers with a manifest.json (see SUPERVISION.md §5.3).
//
// Modeling decisions and the stub-replacement list are documented in
// ref/README.md.
// ---------------------------------------------------------------------------

#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <cmath>
#include <string>
#include <vector>

#include "../external/adobe-sdk-stubs/AE_Effect.h"

// --- stub state (consumed by the entry.h / AE_EffectCB.h stubs) -----------
A_Fixed stretch_ref_anchor_x_fixed = 0;
A_Fixed stretch_ref_anchor_y_fixed = 0;
size_t stretch_ref_pixel_bytes = 0;

// --- verbatim legacy sources ----------------------------------------------
#include "legacy/Stretch_Strings.cpp" // NOLINT: GetStringPtr used via STR()
#include "legacy/Stretch.cpp"         // NOLINT: the legacy render pipeline

// ---------------------------------------------------------------------------
// SHA-256 (compact, standard construction; only used for manifest hashes).
// ---------------------------------------------------------------------------
namespace {

struct Sha256 {
    uint32_t h[8];
    uint64_t len = 0;
    uint8_t buf[64];
    size_t buf_len = 0;

    Sha256()
    {
        static const uint32_t init[8] = { 0x6a09e667u, 0xbb67ae85u, 0x3c6ef372u,
                                          0xa54ff53au, 0x510e527fu, 0x9b05688cu,
                                          0x1f83d9abu, 0x5be0cd19u };
        memcpy(h, init, sizeof h);
    }

    static uint32_t rotr(uint32_t x, int n) { return (x >> n) | (x << (32 - n)); }

    void block(const uint8_t* p)
    {
        static const uint32_t k[64] = {
            0x428a2f98u, 0x71374491u, 0xb5c0fbcfu, 0xe9b5dba5u, 0x3956c25bu,
            0x59f111f1u, 0x923f82a4u, 0xab1c5ed5u, 0xd807aa98u, 0x12835b01u,
            0x243185beu, 0x550c7dc3u, 0x72be5d74u, 0x80deb1feu, 0x9bdc06a7u,
            0xc19bf174u, 0xe49b69c1u, 0xefbe4786u, 0x0fc19dc6u, 0x240ca1ccu,
            0x2de92c6fu, 0x4a7484aau, 0x5cb0a9dcu, 0x76f988dau, 0x983e5152u,
            0xa831c66du, 0xb00327c8u, 0xbf597fc7u, 0xc6e00bf3u, 0xd5a79147u,
            0x06ca6351u, 0x14292967u, 0x27b70a85u, 0x2e1b2138u, 0x4d2c6dfcu,
            0x53380d13u, 0x650a7354u, 0x766a0abbu, 0x81c2c92eu, 0x92722c85u,
            0xa2bfe8a1u, 0xa81a664bu, 0xc24b8b70u, 0xc76c51a3u, 0xd192e819u,
            0xd6990624u, 0xf40e3585u, 0x106aa070u, 0x19a4c116u, 0x1e376c08u,
            0x2748774cu, 0x34b0bcb5u, 0x391c0cb3u, 0x4ed8aa4au, 0x5b9cca4fu,
            0x682e6ff3u, 0x748f82eeu, 0x78a5636fu, 0x84c87814u, 0x8cc70208u,
            0x90befffau, 0xa4506cebu, 0xbef9a3f7u, 0xc67178f2u
        };
        uint32_t w[64];
        for (int i = 0; i < 16; ++i) {
            w[i] = (uint32_t(p[4 * i]) << 24) | (uint32_t(p[4 * i + 1]) << 16) |
                   (uint32_t(p[4 * i + 2]) << 8) | uint32_t(p[4 * i + 3]);
        }
        for (int i = 16; i < 64; ++i) {
            const uint32_t s0 = rotr(w[i - 15], 7) ^ rotr(w[i - 15], 18) ^ (w[i - 15] >> 3);
            const uint32_t s1 = rotr(w[i - 2], 17) ^ rotr(w[i - 2], 19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16] + s0 + w[i - 7] + s1;
        }
        uint32_t a = h[0], b = h[1], c = h[2], d = h[3];
        uint32_t e = h[4], f = h[5], g = h[6], hh = h[7];
        for (int i = 0; i < 64; ++i) {
            const uint32_t S1 = rotr(e, 6) ^ rotr(e, 11) ^ rotr(e, 25);
            const uint32_t ch = (e & f) ^ (~e & g);
            const uint32_t t1 = hh + S1 + ch + k[i] + w[i];
            const uint32_t S0 = rotr(a, 2) ^ rotr(a, 13) ^ rotr(a, 22);
            const uint32_t maj = (a & b) ^ (a & c) ^ (b & c);
            const uint32_t t2 = S0 + maj;
            hh = g; g = f; f = e; e = d + t1;
            d = c; c = b; b = a; a = t1 + t2;
        }
        h[0] += a; h[1] += b; h[2] += c; h[3] += d;
        h[4] += e; h[5] += f; h[6] += g; h[7] += hh;
    }

    void update(const uint8_t* p, size_t n)
    {
        len += n;
        while (n > 0) {
            const size_t take = (64 - buf_len < n) ? (64 - buf_len) : n;
            memcpy(buf + buf_len, p, take);
            buf_len += take;
            p += take;
            n -= take;
            if (buf_len == 64) {
                block(buf);
                buf_len = 0;
            }
        }
    }

    void final(uint8_t out[32])
    {
        const uint64_t bits = len * 8;
        uint8_t pad = 0x80;
        update(&pad, 1);
        pad = 0;
        while (buf_len != 56) {
            update(&pad, 1);
        }
        uint8_t tail[8];
        for (int i = 0; i < 8; ++i) {
            tail[i] = uint8_t(bits >> (56 - 8 * i));
        }
        len -= 8; // tail bytes are not part of the message length
        update(tail, 8);
        for (int i = 0; i < 8; ++i) {
            out[4 * i] = uint8_t(h[i] >> 24);
            out[4 * i + 1] = uint8_t(h[i] >> 16);
            out[4 * i + 2] = uint8_t(h[i] >> 8);
            out[4 * i + 3] = uint8_t(h[i]);
        }
    }
};

std::string sha256_hex(const std::vector<uint8_t>& data)
{
    Sha256 s;
    s.update(data.data(), data.size());
    uint8_t d[32];
    s.final(d);
    char hex[65];
    for (int i = 0; i < 32; ++i) {
        std::snprintf(hex + 2 * i, 3, "%02x", d[i]);
    }
    return std::string(hex);
}

// ---------------------------------------------------------------------------
// Deterministic input patterns (Issue #4: transparency, semi-transparent
// edges, odd widths, last row/column coverage).
// ---------------------------------------------------------------------------
uint32_t hash2(uint32_t x, uint32_t y, uint32_t seed)
{
    uint32_t h = seed + x * 374761393u + y * 668265263u;
    h = (h ^ (h >> 13)) * 1274126177u;
    h ^= h >> 16;
    return h;
}

// Returns channels as ARGB doubles in [0,1].
void gen_pixel(int x, int y, int w, int h, int pattern, uint32_t seed,
               double* a, double* r, double* g, double* b)
{
    const uint32_t hh = hash2(uint32_t(x), uint32_t(y), seed);
    if (pattern == 0) {
        // blocks + gradients + transparent hole + alpha ramp column
        *r = (x < w / 2) ? 0.90 : 0.15;
        *g = (y < h / 2) ? 0.80 : 0.25;
        *b = (((x + y) % 7) < 3) ? 0.50 : 0.05;
        // hash jitter (deterministic)
        *r = std::fmod(*r + double(hh & 255) / 255.0 * 0.20, 1.0);
        *g = std::fmod(*g + double((hh >> 8) & 255) / 255.0 * 0.20, 1.0);
        *b = std::fmod(*b + double((hh >> 16) & 255) / 255.0 * 0.20, 1.0);
        *a = 0.30 + 0.70 * double(y) / double(h > 0 ? h : 1);
        // fully transparent hole with nonzero RGB (exposes alpha-weighted fringe)
        if (x >= w / 4 && x < w / 4 + 4 && y >= h / 4 && y < h / 4 + 3) {
            *a = 0.0;
        }
        // semi-transparent edge column
        if (x == w - 3) *a = 0.50;
        if (x == w - 2) *a = 0.25;
    } else {
        // horizontal bands with a one-pixel alpha ramp edge and last-row/col coverage
        *r = double(((y * 5) % 255) / 255.0);
        *g = double(((y * 3 + 17) % 255) / 255.0);
        *b = double(((y * 11 + 91) % 255) / 255.0);
        *a = ((y % 4) == 0) ? 0.85 : 0.35;
        // semi-transparent vertical ramp across two pixel columns
        const double fx = double(x) / double(w > 0 ? w : 1);
        if (x == 17) *a = 0.125;
        if (x == 18) *a = 0.375;
        if (x == 19) *a = 0.625;
        if (x == 20) *a = 0.875;
        // last column and last row fully opaque isolated line
        if (x == w - 1 || y == h - 1) {
            *a = 1.0;
            *r = 0.75; *g = 0.5; *b = 0.25;
        }
        (void)fx;
        (void)hh;
    }
    if (*a < 0.0) *a = 0.0;
    if (*a > 1.0) *a = 1.0;
}

void write_pixel(uint8_t* p, int depth, double a, double r, double g, double b)
{
    // Memory order ARGB (PF_Pixel field order: alpha, red, green, blue).
    if (depth == 8) {
        p[0] = uint8_t(std::lround(std::min(1.0, std::max(0.0, a)) * 255.0));
        p[1] = uint8_t(std::lround(std::min(1.0, std::max(0.0, r)) * 255.0));
        p[2] = uint8_t(std::lround(std::min(1.0, std::max(0.0, g)) * 255.0));
        p[3] = uint8_t(std::lround(std::min(1.0, std::max(0.0, b)) * 255.0));
    } else if (depth == 16) {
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
    } else {
        const float v[4] = { float(a), float(r), float(g), float(b) };
        memcpy(p, v, sizeof v);
    }
}

// ---------------------------------------------------------------------------
// Golden case definitions.
// ---------------------------------------------------------------------------
struct CaseDef {
    const char* name;
    int width, height;
    float shift_amount;
    float angle_deg;
    int direction;
    int anchor_x, anchor_y;
    int pattern;
    uint32_t seed;
    int in_pad;  // extra bytes per input row beyond width*px
    int out_pad; // extra bytes per output row
    int ds_num, ds_den; // PF_InData downsample ratio; 1/1 except downsample_2_1
                        // (num/den = 1/2 -> factor den/num = 2, effective shift halved)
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

const int kDepths[] = { 8, 16, 32 };

int pixel_size(int depth)
{
    return depth == 8 ? 4 : (depth == 16 ? 8 : 16);
}

PF_WorldFlags world_flags_for(int depth)
{
    return (depth == 16) ? PF_WorldFlag_DEEP : PF_WorldFlag_NONE;
}

struct RenderOutcome {
    std::vector<uint8_t> out_buf;
    long out_width, out_height, out_rowbytes, origin_h, origin_v;
};

// Emulates the AE host around the legacy pipeline for one case at one depth.
RenderOutcome run_legacy(const CaseDef& c, int depth, std::vector<uint8_t>& in_buf)
{
    const int px = pixel_size(depth);
    const long in_rowbytes = long(c.width) * px + c.in_pad;
    in_buf.assign(size_t(in_rowbytes) * size_t(c.height), 0);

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

    p_input.u.ld.world_flags = world_flags_for(depth);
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

    // Checked-out anchor point (stubbed PF_CHECKOUT_PARAM target).
    stretch_ref_anchor_x_fixed = A_Fixed(c.anchor_x) << 16;
    stretch_ref_anchor_y_fixed = A_Fixed(c.anchor_y) << 16;
    stretch_ref_pixel_bytes = size_t(px);

    PF_LayerDef output;
    memset(&output, 0, sizeof output);

    // --- PF_Cmd_FRAME_SETUP: legacy bounding box / origin computation ---
    const PF_Err fe = EffectMain(PF_Cmd_FRAME_SETUP, &in_data, &out_data, params, &output, nullptr);
    if (fe != PF_Err_NONE) {
        std::fprintf(stderr, "frame setup failed for %s: %ld\n", c.name, long(fe));
        std::exit(1);
    }
    if (out_data.width == 0) {
        // Host default: output buffer matches the input layer (shift ~ 0 path).
        out_data.width = c.width;
        out_data.height = c.height;
        out_data.origin.h = 0;
        out_data.origin.v = 0;
    }

    const long out_w = out_data.width;
    const long out_h = out_data.height;
    const long out_rowbytes = out_w * px + c.out_pad;

    RenderOutcome oc;
    oc.out_width = out_w;
    oc.out_height = out_h;
    oc.out_rowbytes = out_rowbytes;
    oc.origin_h = out_data.origin.h;
    oc.origin_v = out_data.origin.v;
    oc.out_buf.assign(size_t(out_rowbytes) * size_t(out_h), 0);

    output.world_flags = world_flags_for(depth);
    output.data = oc.out_buf.data();
    output.rowbytes = out_rowbytes;
    output.width = out_w;
    output.height = out_h;

    // Host passes the frame-setup origin back as the output origin.
    in_data.output_origin_x = out_data.origin.h;
    in_data.output_origin_y = out_data.origin.v;

    // --- PF_Cmd_RENDER ---
    // 8/16bpc: through the legacy Render() dispatch (world_flags based).
    // 32bpc: the legacy dispatch never selects PF_PixelFloat (world_flags has
    // no float flag and the legacy code does not call PF_GetPixelFormat), so
    // the float instantiation of the same verbatim kernel is driven directly.
    // See ref/README.md (32bpc observation).
    PF_Err re;
    if (depth == 8 || depth == 16) {
        re = EffectMain(PF_Cmd_RENDER, &in_data, &out_data, params, &output, nullptr);
    } else {
        re = RenderGeneric<PF_PixelFloat>(&in_data, &out_data, params, &output);
    }
    if (re != PF_Err_NONE) {
        std::fprintf(stderr, "render failed for %s (depth %d): %ld\n", c.name, depth, long(re));
        std::exit(1);
    }
    return oc;
}

size_t count_nonfinite(const std::vector<uint8_t>& buf, long width, long height, long rowbytes)
{
    // Scan the pixel area only; row padding is not part of any pixel.
    size_t n = 0;
    for (long y = 0; y < height; ++y) {
        const uint8_t* row = buf.data() + size_t(y) * size_t(rowbytes);
        for (long x = 0; x < width; ++x) {
            for (int c = 0; c < 4; ++c) {
                float v;
                memcpy(&v, row + size_t(x) * 16 + 4 * c, 4);
                if (!std::isfinite(v)) ++n;
            }
        }
    }
    return n;
}

int ensure_dir(const std::string& path)
{
    std::string cmd = "mkdir -p '" + path + "'";
    return std::system(cmd.c_str());
}

void write_file_bytes(const std::string& path, const std::vector<uint8_t>& data)
{
    FILE* f = std::fopen(path.c_str(), "wb");
    if (!f) {
        std::fprintf(stderr, "cannot open %s\n", path.c_str());
        std::exit(1);
    }
    if (!data.empty()) {
        std::fwrite(data.data(), 1, data.size(), f);
    }
    std::fclose(f);
}

} // namespace

int main(int argc, char** argv)
{
    if (argc != 2) {
        std::fprintf(stderr, "usage: ref_harness <golden_output_dir>\n");
        return 2;
    }
    const std::string root = argv[1];
    const std::string cases_dir = root + "/cases";
    ensure_dir(cases_dir);

    // Little-endian check: raw dumps and the manifest assume LE hosts.
    {
        const uint16_t probe = 0x0102;
        uint8_t raw[2];
        memcpy(raw, &probe, 2);
        if (raw[0] != 0x02) {
            std::fprintf(stderr, "golden generation requires a little-endian host\n");
            return 1;
        }
    }

    // --- contract fixture: what the legacy pipeline reports at setup ---
    long contract_num_params = 0;
    unsigned long contract_out_flags = 0, contract_out_flags2 = 0, contract_my_version = 0;
    {
        PF_InData in_data;
        PF_OutData out_data;
        memset(&in_data, 0, sizeof in_data);
        memset(&out_data, 0, sizeof out_data);
        in_data.downsample_x.num = 1; in_data.downsample_x.den = 1;
        in_data.downsample_y.num = 1; in_data.downsample_y.den = 1;
        in_data.time_scale = 1;
        PF_ParamDef defs[STRETCH_NUM_PARAMS];
        memset(defs, 0, sizeof defs);
        PF_ParamDef* params[STRETCH_NUM_PARAMS + 1];
        for (int i = 0; i < STRETCH_NUM_PARAMS; ++i) params[i] = &defs[i];
        params[STRETCH_NUM_PARAMS] = nullptr;
        PF_LayerDef output;
        memset(&output, 0, sizeof output);
        if (EffectMain(PF_Cmd_GLOBAL_SETUP, &in_data, &out_data, params, &output, nullptr) != PF_Err_NONE ||
            EffectMain(PF_Cmd_PARAMS_SETUP, &in_data, &out_data, params, &output, nullptr) != PF_Err_NONE) {
            std::fprintf(stderr, "global/params setup failed\n");
            return 1;
        }
        contract_num_params = out_data.num_params;
        contract_out_flags = (unsigned long)out_data.out_flags;
        contract_out_flags2 = (unsigned long)out_data.out_flags2;
        contract_my_version = (unsigned long)out_data.my_version;
    }

    std::string manifest;
    manifest += "{\n";
    manifest += "  \"format_version\": 1,\n";
    manifest += "  \"generated_by\": \"ref/harness.cpp (make -C ref golden)\",\n";
    manifest += "  \"baseline_sha\": \"41813e7653c509fe22a1fc435b57f56f6c10df0d\",\n";
    manifest += "  \"legacy_sources\": {\n";
    manifest += "    \"Stretch.cpp\": \"0520160340afc1ac97a5ee11a2d83a23e77e5349\",\n";
    manifest += "    \"Stretch.h\": \"b1976255403fb8d904c74ea2638e6e9b784dec46\",\n";
    manifest += "    \"Stretch_Strings.cpp\": \"bbea628428de2110cfe4cd22cbab97ecab2a6978\"\n";
    manifest += "  },\n";
    manifest += "  \"pixel_order\": \"ARGB (PF_Pixel field order: alpha, red, green, blue)\",\n";
    manifest += "  \"endianness\": \"little\",\n";
    manifest += "  \"contract\": {\n";
    manifest += "    \"num_params\": " + std::to_string(contract_num_params) + ",\n";
    manifest += "    \"out_flags\": " + std::to_string(contract_out_flags) + ",\n";
    manifest += "    \"out_flags2\": " + std::to_string(contract_out_flags2) + ",\n";
    manifest += "    \"my_version\": " + std::to_string(contract_my_version) + "\n";
    manifest += "  },\n";
    manifest += "  \"tolerance\": {\n";
    manifest += "    \"depth8\": \"exact byte equality\",\n";
    manifest += "    \"depth16\": \"exact byte equality\",\n";
    manifest += "    \"depth32\": \"max_abs_err <= 1e-6 per channel, nonfinite == 0\"\n";
    manifest += "  },\n";
    manifest += "  \"cases\": [\n";

    const int n_cases = int(sizeof kCases / sizeof kCases[0]);
    const int n_depths = int(sizeof kDepths / sizeof kDepths[0]);
    int idx = 0;
    int total = n_cases * n_depths;
    for (int ci = 0; ci < n_cases; ++ci) {
        const CaseDef& c = kCases[ci];
        for (int di = 0; di < n_depths; ++di) {
            const int depth = kDepths[di];
            std::vector<uint8_t> in_buf;
            RenderOutcome oc = run_legacy(c, depth, in_buf);

            // Determinism: render again into a fresh buffer, must be byte-identical.
            std::vector<uint8_t> in_buf2;
            RenderOutcome oc2 = run_legacy(c, depth, in_buf2);
            if (in_buf2 != in_buf || oc2.out_buf != oc.out_buf) {
                std::fprintf(stderr, "nondeterministic render: %s depth %d\n", c.name, depth);
                return 1;
            }

            const std::string dir = cases_dir + "/" + c.name + "_" + std::to_string(depth);
            ensure_dir(dir);
            write_file_bytes(dir + "/input.raw", in_buf);
            write_file_bytes(dir + "/expected.raw", oc.out_buf);

            // The manifest's shift_amount is the EFFECTIVE shift the render
            // kernel received (legacy formula: shift / (den/num), guarded),
            // which is what the Rust core consumes. raw_shift_amount and
            // downsample keep the provenance. For 1/1 cases the effective
            // shift equals the raw slider value bit-exactly.
            const float ds_factor_x = (c.ds_num > 0 && c.ds_den != 0)
                ? float(c.ds_den) / float(c.ds_num) : 1.0f;
            const float ds_factor_y = (c.ds_num > 0 && c.ds_den != 0)
                ? float(c.ds_den) / float(c.ds_num) : 1.0f;
            const float ds = std::min(ds_factor_x, ds_factor_y);
            const float effective_shift = (ds > 0.0f && std::isfinite(ds))
                ? c.shift_amount / ds : c.shift_amount;
            char shift_s[32], raw_shift_s[32], angle_s[32];
            std::snprintf(shift_s, sizeof shift_s, "%.9g", double(effective_shift));
            std::snprintf(raw_shift_s, sizeof raw_shift_s, "%.9g", double(c.shift_amount));
            std::snprintf(angle_s, sizeof angle_s, "%.9g", double(c.angle_deg));

            manifest += "    {\n";
            manifest += "      \"case\": \"" + std::string(c.name) + "\",\n";
            manifest += "      \"depth\": " + std::to_string(depth) + ",\n";
            manifest += "      \"input_width\": " + std::to_string(c.width) + ",\n";
            manifest += "      \"input_height\": " + std::to_string(c.height) + ",\n";
            manifest += "      \"width\": " + std::to_string(oc.out_width) + ",\n";
            manifest += "      \"height\": " + std::to_string(oc.out_height) + ",\n";
            manifest += "      \"in_stride\": " + std::to_string(long(c.width) * pixel_size(depth) + c.in_pad) + ",\n";
            manifest += "      \"out_stride\": " + std::to_string(oc.out_rowbytes) + ",\n";
            manifest += "      \"origin\": [" + std::to_string(oc.origin_h) + ", " + std::to_string(oc.origin_v) + "],\n";
            manifest += "      \"shift_amount\": " + std::string(shift_s) + ",\n";
            manifest += "      \"raw_shift_amount\": " + std::string(raw_shift_s) + ",\n";
            manifest += "      \"downsample\": [" + std::to_string(c.ds_num) + ", " + std::to_string(c.ds_den) + "],\n";
            manifest += "      \"angle_deg\": " + std::string(angle_s) + ",\n";
            manifest += "      \"direction\": " + std::to_string(c.direction) + ",\n";
            manifest += "      \"anchor\": [" + std::to_string(c.anchor_x) + ", " + std::to_string(c.anchor_y) + "],\n";
            manifest += "      \"pattern\": " + std::to_string(c.pattern) + ",\n";
            manifest += "      \"seed\": " + std::to_string(c.seed) + ",\n";
            manifest += "      \"sha256_input\": \"" + sha256_hex(in_buf) + "\",\n";
            manifest += "      \"sha256_expected\": \"" + sha256_hex(oc.out_buf) + "\",\n";
            manifest += "      \"rerun_diff_bytes\": 0,\n";
            manifest += "      \"nonfinite\": " + std::to_string(depth == 32 ? count_nonfinite(oc.out_buf, oc.out_width, oc.out_height, oc.out_rowbytes) : 0) + "\n";
            manifest += "    }";
            if (++idx < total) manifest += ",";
            manifest += "\n";
        }
    }
    manifest += "  ]\n";
    manifest += "}\n";

    write_file_bytes(root + "/manifest.json",
                     std::vector<uint8_t>(manifest.begin(), manifest.end()));
    std::printf("golden: %d case/depth pairs written to %s\n", total, root.c_str());
    return 0;
}
