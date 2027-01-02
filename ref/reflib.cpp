// ---------------------------------------------------------------------------
// ref/reflib.cpp — C ABI wrapper around the legacy Stretch kernel for
// benchmarking (Rust core vs legacy kernel through FFI, same process).
// See SUPERVISION.md §5.4 and ref/README.md.
// ---------------------------------------------------------------------------

#include <cstdint>
#include <cstring>

#include "../external/adobe-sdk-stubs/AE_Effect.h"

// --- stub state (consumed by the entry.h / AE_EffectCB.h stubs) -----------
A_Fixed stretch_ref_anchor_x_fixed = 0;
A_Fixed stretch_ref_anchor_y_fixed = 0;
size_t stretch_ref_pixel_bytes = 0;

// --- verbatim legacy sources ----------------------------------------------
#include "legacy/Stretch_Strings.cpp" // NOLINT
#include "legacy/Stretch.cpp"         // NOLINT

namespace {

template <typename Pixel>
PF_Err run_kernel(int width, int height,
                  int input_width, int input_height,
                  const unsigned char* in_data, long in_rowbytes,
                  unsigned char* out_data, long out_rowbytes,
                  float shift_amount, float angle_deg, int direction,
                  int anchor_x, int anchor_y,
                  float origin_x, float origin_y)
{
    PF_InData in_data_s;
    memset(&in_data_s, 0, sizeof in_data_s);
    in_data_s.downsample_x.num = 1; in_data_s.downsample_x.den = 1;
    in_data_s.downsample_y.num = 1; in_data_s.downsample_y.den = 1;
    in_data_s.time_scale = 1;
    in_data_s.output_origin_x = long(origin_x);
    in_data_s.output_origin_y = long(origin_y);

    PF_OutData out_data_s;
    memset(&out_data_s, 0, sizeof out_data_s);

    PF_ParamDef p_input, p_shift, p_anchor, p_angle, p_dir;
    memset(&p_input, 0, sizeof p_input);
    memset(&p_shift, 0, sizeof p_shift);
    memset(&p_anchor, 0, sizeof p_anchor);
    memset(&p_angle, 0, sizeof p_angle);
    memset(&p_dir, 0, sizeof p_dir);

    p_input.u.ld.data = const_cast<unsigned char*>(in_data);
    p_input.u.ld.rowbytes = in_rowbytes;
    p_input.u.ld.width = input_width;
    p_input.u.ld.height = input_height;
    p_shift.u.fs_d.value = double(shift_amount);
    p_angle.u.ad.value = A_Fixed(std::llround(double(angle_deg) * 65536.0));
    p_dir.u.pd.value = A_short(direction);

    PF_ParamDef* params[STRETCH_NUM_PARAMS + 1] = {
        &p_input, &p_shift, &p_anchor, &p_angle, &p_dir, nullptr
    };

    stretch_ref_anchor_x_fixed = A_Fixed(anchor_x) << 16;
    stretch_ref_anchor_y_fixed = A_Fixed(anchor_y) << 16;
    stretch_ref_pixel_bytes = sizeof(Pixel);

    PF_LayerDef output;
    memset(&output, 0, sizeof output);
    output.data = out_data;
    output.rowbytes = out_rowbytes;
    output.width = width;
    output.height = height;

    return RenderGeneric<Pixel>(&in_data_s, &out_data_s, params, &output);
}

} // namespace

extern "C" int stretch_ref_render(int depth, int width, int height,
                                  int input_width, int input_height,
                                  const unsigned char* in_data, long in_rowbytes,
                                  unsigned char* out_data, long out_rowbytes,
                                  float shift_amount, float angle_deg, int direction,
                                  int anchor_x, int anchor_y,
                                  float origin_x, float origin_y)
{
    switch (depth) {
    case 8:
        return int(run_kernel<PF_Pixel>(width, height, input_width, input_height,
                                        in_data, in_rowbytes, out_data, out_rowbytes,
                                        shift_amount, angle_deg, direction,
                                        anchor_x, anchor_y, origin_x, origin_y));
    case 16:
        return int(run_kernel<PF_Pixel16>(width, height, input_width, input_height,
                                          in_data, in_rowbytes, out_data, out_rowbytes,
                                          shift_amount, angle_deg, direction,
                                          anchor_x, anchor_y, origin_x, origin_y));
    case 32:
        return int(run_kernel<PF_PixelFloat>(width, height, input_width, input_height,
                                             in_data, in_rowbytes, out_data, out_rowbytes,
                                             shift_amount, angle_deg, direction,
                                             anchor_x, anchor_y, origin_x, origin_y));
    default:
        return 4; // unsupported depth (AcStatus::UnsupportedDepth value)
    }
}
