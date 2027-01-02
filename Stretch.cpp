#include "Stretch.h"
#include "AE_EffectCBSuites.h"

#include <algorithm>
#include <cmath>
#include <cstring>

// -----------------------------------------------------------------------------
// UI / boilerplate
// -----------------------------------------------------------------------------

static PF_Err
About(PF_InData* in_data, PF_OutData* out_data, PF_ParamDef* params[], PF_LayerDef* output)
{
    (void)params;
    (void)output;

    // Null pointer check before dereferencing suites
    if (!in_data || !out_data) {
        return PF_Err_BAD_CALLBACK_PARAM;
    }

    AEGP_SuiteHandler suites(in_data->pica_basicP);
    auto* ansi_suite = suites.ANSICallbacksSuite1();
    if (!ansi_suite) {
        return PF_Err_BAD_CALLBACK_PARAM;
    }

    ansi_suite->sprintf(out_data->return_msg,
        "%s v%d.%d\r%s",
        STR(StrID_Name),
        MAJOR_VERSION,
        MINOR_VERSION,
        STR(StrID_Description));
    return PF_Err_NONE;
}

static PF_Err
GlobalSetup(PF_InData* in_data, PF_OutData* out_data, PF_ParamDef* params[], PF_LayerDef* output)
{
    (void)in_data;
    (void)params;
    (void)output;

    out_data->my_version = PF_VERSION(MAJOR_VERSION, MINOR_VERSION, BUG_VERSION, STAGE_VERSION, BUILD_VERSION);

    out_data->out_flags = PF_OutFlag_DEEP_COLOR_AWARE |
                          PF_OutFlag_PIX_INDEPENDENT |
                          PF_OutFlag_I_EXPAND_BUFFER;

    out_data->out_flags2 = PF_OutFlag2_SUPPORTS_THREADED_RENDERING |
                           PF_OutFlag2_REVEALS_ZERO_ALPHA;

    return PF_Err_NONE;
}

static PF_Err
FrameSetup(PF_InData* in_data, PF_OutData* out_data, PF_ParamDef* params[], PF_LayerDef* output)
{
    (void)output;

    PF_Err err = PF_Err_NONE;

    // Null pointer checks
    if (!in_data || !params || !params[STRETCH_INPUT]) {
        return PF_Err_BAD_CALLBACK_PARAM;
    }

    // Get input dimensions
    PF_LayerDef* input = &params[STRETCH_INPUT]->u.ld;
    const int input_width = input->width;
    const int input_height = input->height;

    if (input_width <= 0 || input_height <= 0) {
        return PF_Err_NONE;
    }

    // Get parameters
    const float shift_amount = static_cast<float>(params[STRETCH_SHIFT_AMOUNT]->u.fs_d.value);
    float angle_deg = static_cast<float>(params[STRETCH_ANGLE]->u.ad.value >> 16);
    const int direction = params[STRETCH_DIRECTION]->u.pd.value;

    // Downsample adjustment with division by zero protection (check both num > 0 and den != 0)
    const float downsample_x = (in_data->downsample_x.num > 0 && in_data->downsample_x.den != 0)
        ? static_cast<float>(in_data->downsample_x.den) / static_cast<float>(in_data->downsample_x.num)
        : 1.0f;
    const float downsample_y = (in_data->downsample_y.num > 0 && in_data->downsample_y.den != 0)
        ? static_cast<float>(in_data->downsample_y.den) / static_cast<float>(in_data->downsample_y.num)
        : 1.0f;
    const float downsample = std::min(downsample_x, downsample_y);

    // Effective shift in pixels
    float effective_shift = (downsample > 0.0f) ? (shift_amount / downsample) : shift_amount;

    // If no shift, no expansion needed
    if (std::abs(effective_shift) < 0.01f) {
        return PF_Err_NONE;
    }

    // Direction adjustment (Both mode splits the shift)
    if (direction == 1) { // Both
        effective_shift *= 0.5f;
    }

    // Calculate shift vector from angle
    const float angle_rad = angle_deg * (static_cast<float>(M_PI) / 180.0f);
    const float sn = std::sin(angle_rad);
    const float cs = std::cos(angle_rad);

    // Perpendicular vector (direction of shift)
    const float perp_x = -sn;
    const float perp_y = cs;

    // Calculate maximum shift vector
    const float shift_vec_x = perp_x * effective_shift;
    const float shift_vec_y = perp_y * effective_shift;

    // Calculate bounding box
    float min_x = 0.0f;
    float max_x = static_cast<float>(input_width);
    float min_y = 0.0f;
    float max_y = static_cast<float>(input_height);

    const float corners[4][2] = {
        {0.0f, 0.0f},
        {static_cast<float>(input_width), 0.0f},
        {0.0f, static_cast<float>(input_height)},
        {static_cast<float>(input_width), static_cast<float>(input_height)}
    };

    for (int i = 0; i < 4; i++) {
        const float x = corners[i][0];
        const float y = corners[i][1];

        if (direction == 1) { // Both
            float x_pos = x + shift_vec_x;
            float y_pos = y + shift_vec_y;
            float x_neg = x - shift_vec_x;
            float y_neg = y - shift_vec_y;

            min_x = std::min({min_x, x_pos, x_neg});
            max_x = std::max({max_x, x_pos, x_neg});
            min_y = std::min({min_y, y_pos, y_neg});
            max_y = std::max({max_y, y_pos, y_neg});
        }
        else if (direction == 2) { // Forward
            // Forward: pixels shift in -shift_vec direction (sampling from -shift_vec)
            // So the image appears to move in +shift_vec direction
            // We need to expand buffer in +shift_vec direction
            float x_shifted = x + shift_vec_x;
            float y_shifted = y + shift_vec_y;

            min_x = std::min(min_x, x_shifted);
            max_x = std::max(max_x, x_shifted);
            min_y = std::min(min_y, y_shifted);
            max_y = std::max(max_y, y_shifted);
        }
        else { // Backward (direction == 3)
            // Backward: pixels shift in +shift_vec direction (sampling from +shift_vec)
            // So the image appears to move in -shift_vec direction
            // We need to expand buffer in -shift_vec direction
            float x_shifted = x - shift_vec_x;
            float y_shifted = y - shift_vec_y;

            min_x = std::min(min_x, x_shifted);
            max_x = std::max(max_x, x_shifted);
            min_y = std::min(min_y, y_shifted);
            max_y = std::max(max_y, y_shifted);
        }
    }

    // Calculate required expansion
    int expand_left = static_cast<int>(std::ceil(-min_x));
    int expand_top = static_cast<int>(std::ceil(-min_y));
    int expand_right = static_cast<int>(std::ceil(max_x - input_width));
    int expand_bottom = static_cast<int>(std::ceil(max_y - input_height));

    if (expand_left < 0) expand_left = 0;
    if (expand_top < 0) expand_top = 0;
    if (expand_right < 0) expand_right = 0;
    if (expand_bottom < 0) expand_bottom = 0;

    // Set output dimensions and origin with integer overflow protection
    // Clamp to short range (-32768 to 32767) to prevent overflow when casting to short
    constexpr int short_max = 32767;
    const int clamped_expand_left = std::min(expand_left, short_max);
    const int clamped_expand_top = std::min(expand_top, short_max);

    out_data->width = input_width + expand_left + expand_right;
    out_data->height = input_height + expand_top + expand_bottom;
    out_data->origin.h = static_cast<short>(clamped_expand_left);
    out_data->origin.v = static_cast<short>(clamped_expand_top);

    return err;
}


static PF_Err ParamsSetup(PF_InData* in_data, PF_OutData* out_data, PF_ParamDef* params[], PF_LayerDef* output)
{
    (void)in_data;
    (void)params;
    (void)output;

    PF_Err err = PF_Err_NONE;
    PF_ParamDef def;

    AEFX_CLR_STRUCT(def);

    PF_ADD_FLOAT_SLIDERX(
        "Shift Amount",
        0,
        10000,
        0,
        500,
        0,
        PF_Precision_INTEGER,
        0,
        0,
        SHIFT_AMOUNT_DISK_ID);

    AEFX_CLR_STRUCT(def);

    PF_ADD_POINT("Anchor Point",
        50, 50,
        false,
        ANCHOR_POINT_DISK_ID);

    AEFX_CLR_STRUCT(def);

    PF_ADD_ANGLE("Angle", 0, ANGLE_DISK_ID);

    AEFX_CLR_STRUCT(def);

    PF_ADD_POPUP(
        "Direction",
        3,
        1,
        "Both|Forward|Backward",
        DIRECTION_DISK_ID);

    out_data->num_params = STRETCH_NUM_PARAMS;
    return err;
}

// -----------------------------------------------------------------------------
// Render: SDK-owning host layer. The render kernel itself lives in the Rust
// core (crates/render-ffi, symbol stretch_render_frame). This layer keeps the
// SDK responsibilities of the legacy RenderGeneric: parameter checkout,
// unit conversion (fixed >> 16, downsample division), buffer geometry,
// depth dispatch (unchanged world_flags semantics) and error mapping.
// -----------------------------------------------------------------------------

// Compile-time ABI parity with the Rust side (crates/render-ffi/src/lib.rs is
// the source of truth for these layouts).
static_assert(sizeof(AcGeometry) == 16, "AcGeometry must match the Rust AcGeometry");
static_assert(sizeof(AcBuffer) == 32, "AcBuffer must match the Rust AcBuffer");
static_assert(sizeof(AcParams) == 36, "AcParams must match the Rust AcParams");

static PF_Err
RenderCore(PF_InData* in_data, PF_OutData* out_data, PF_ParamDef* params[], PF_LayerDef* output, int depth)
{
    (void)out_data;

    // Null pointer checks
    if (!in_data || !params || !params[STRETCH_INPUT] || !output) {
        return PF_Err_BAD_CALLBACK_PARAM;
    }

    // Checkout parameters for complex parameter access (especially ANCHOR_POINT)
    // This is required per Adobe SDK guidelines for accessing nested parameter data
    PF_ParamDef param;
    AEFX_CLR_STRUCT(param);

    // Checkout anchor point parameter to safely access its nested data
    PF_Err err = PF_CHECKOUT_PARAM(in_data,
                                   STRETCH_ANCHOR_POINT,
                                   in_data->current_time,
                                   in_data->time_step,
                                   in_data->time_scale,
                                   &param);
    if (err != PF_Err_NONE) {
        return err;
    }

    // Get anchor point values before checkin
    const int anchor_x = (param.u.td.x_value >> 16);
    const int anchor_y = (param.u.td.y_value >> 16);

    // Checkin the parameter immediately after extracting needed values
    err = PF_CHECKIN_PARAM(in_data, &param);
    if (err != PF_Err_NONE) {
        return err;
    }

    PF_EffectWorld* input = &params[STRETCH_INPUT]->u.ld;

    // Check data pointers
    if (!input->data || !output->data) {
        return PF_Err_BAD_CALLBACK_PARAM;
    }

    const int width = output->width;
    const int height = output->height;
    const int input_width = input->width;
    const int input_height = input->height;

    if (width <= 0 || height <= 0) {
        return PF_Err_NONE;
    }

    // Maximum size validation to prevent memory issues
    constexpr int MAX_WIDTH = 16384;
    constexpr int MAX_HEIGHT = 16384;
    if (width > MAX_WIDTH || height > MAX_HEIGHT) {
        return PF_Err_BAD_CALLBACK_PARAM;
    }

    // Parameters (anchor_x and anchor_y already extracted via PF_CHECKOUT_PARAM above)
    float angle_deg = static_cast<float>(params[STRETCH_ANGLE]->u.ad.value >> 16);
    const float shift_amount = static_cast<float>(params[STRETCH_SHIFT_AMOUNT]->u.fs_d.value);
    const int direction = params[STRETCH_DIRECTION]->u.pd.value;

    // Downsample adjustment with division by zero protection (check both num > 0 and den != 0)
    const float downsample_x = (in_data->downsample_x.num > 0 && in_data->downsample_x.den != 0)
        ? static_cast<float>(in_data->downsample_x.den) / static_cast<float>(in_data->downsample_x.num)
        : 1.0f;
    const float downsample_y = (in_data->downsample_y.num > 0 && in_data->downsample_y.den != 0)
        ? static_cast<float>(in_data->downsample_y.den) / static_cast<float>(in_data->downsample_y.num)
        : 1.0f;
    const float downsample = std::min(downsample_x, downsample_y);

    // Effective shift in pixels with NaN/infinity validation
    float effective_shift = (downsample > 0.0f && std::isfinite(downsample))
        ? (shift_amount / downsample)
        : shift_amount;

    // Validate effective_shift is finite
    if (!std::isfinite(effective_shift)) {
        effective_shift = 0.0f;
    }

    if (std::abs(effective_shift) < 0.01f) {
        PF_Err copy_err = PF_COPY(input, output, nullptr, nullptr);
        if (copy_err != PF_Err_NONE) {
            return copy_err;
        }
        return PF_Err_NONE;
    }

    // Direction halving, sin/cos, row parallelism and all sampling now run in
    // the Rust core; the host passes the already-converted units.
    AcParams core_params;
    AEFX_CLR_STRUCT(core_params);
    core_params.shift_amount = effective_shift;
    core_params.angle_deg = angle_deg;
    core_params.direction = direction;
    core_params.anchor_x = anchor_x;
    core_params.anchor_y = anchor_y;
    core_params.output_origin_x = static_cast<float>(in_data->output_origin_x);
    core_params.output_origin_y = static_cast<float>(in_data->output_origin_y);
    core_params.input_width = static_cast<unsigned int>(input_width);
    core_params.input_height = static_cast<unsigned int>(input_height);

    AcBuffer core_input;
    AEFX_CLR_STRUCT(core_input);
    core_input.ptr = reinterpret_cast<unsigned char*>(input->data);
    core_input.geom.width = static_cast<unsigned int>(input_width);
    core_input.geom.height = static_cast<unsigned int>(input_height);
    core_input.geom.row_bytes = static_cast<size_t>(input->rowbytes);
    core_input.depth = static_cast<unsigned char>(depth);

    AcBuffer core_output;
    AEFX_CLR_STRUCT(core_output);
    core_output.ptr = reinterpret_cast<unsigned char*>(output->data);
    core_output.geom.width = static_cast<unsigned int>(width);
    core_output.geom.height = static_cast<unsigned int>(height);
    core_output.geom.row_bytes = static_cast<size_t>(output->rowbytes);
    core_output.depth = static_cast<unsigned char>(depth);

    AcStatus status = AcStatus_INTERNAL;
    const AcStatus returned = stretch_render_frame(&core_params, &core_input, &core_output, &status);
    if (returned != AcStatus_OK) {
        // The Rust core validates geometry/alignment/aliasing and contains
        // panics; any failure means the effect damaged its own buffers.
        return PF_Err_INTERNAL_STRUCT_DAMAGED;
    }

    return PF_Err_NONE;
}

static PF_Err Render(PF_InData* in_data, PF_OutData* out_data, PF_ParamDef* params[], PF_LayerDef* output)
{
    (void)out_data;

    // Null pointer checks
    if (!in_data || !output) {
        return PF_Err_BAD_CALLBACK_PARAM;
    }

    // Determine bit depth from world_flags (unchanged legacy semantics)
    // PF_WorldFlag_DEEP indicates 16-bit, absence indicates 8-bit
    // For 32-bit float, we check both input and output flags
    PF_EffectWorld* input = &params[STRETCH_INPUT]->u.ld;

    if ((output->world_flags & PF_WorldFlag_DEEP) ||
        (input->world_flags & PF_WorldFlag_DEEP)) {
        // 16-bit
        return RenderCore(in_data, out_data, params, output, 16);
    }
    else {
        // Default to 8-bit
        return RenderCore(in_data, out_data, params, output, 8);
    }
}

extern "C" DllExport
PF_Err PluginDataEntryFunction2(PF_PluginDataPtr inPtr,
    PF_PluginDataCB2 inPluginDataCallBackPtr,
    SPBasicSuite* inSPBasicSuitePtr,
    const char* inHostName,
    const char* inHostVersion)
{
    (void)inSPBasicSuitePtr;
    (void)inHostName;
    (void)inHostVersion;

    PF_Err result = PF_Err_INVALID_CALLBACK;
    result = PF_REGISTER_EFFECT_EXT2(
        inPtr,
        inPluginDataCallBackPtr,
        "Stretch",       // Name
        "361do Stretch", // Match Name
        "361do_plugins", // Category
        AE_RESERVED_INFO,
        "EffectMain",
        "https://github.com/rebuildup/Ae_Stretch");
    return result;
}

extern "C" DllExport
PF_Err EffectMain(PF_Cmd cmd,
    PF_InData* in_data,
    PF_OutData* out_data,
    PF_ParamDef* params[],
    PF_LayerDef* output,
    void* extra)
{
    (void)extra;

    PF_Err err = PF_Err_NONE;
    try {
        switch (cmd) {
        case PF_Cmd_ABOUT:
            err = About(in_data, out_data, params, output);
            break;
        case PF_Cmd_GLOBAL_SETUP:
            err = GlobalSetup(in_data, out_data, params, output);
            break;
        case PF_Cmd_FRAME_SETUP:
            err = FrameSetup(in_data, out_data, params, output);
            break;
        case PF_Cmd_PARAMS_SETUP:
            err = ParamsSetup(in_data, out_data, params, output);
            break;
        case PF_Cmd_RENDER:
            err = Render(in_data, out_data, params, output);
            break;
        default:
            break;
        }
    }
    catch (...) {
        err = PF_Err_INTERNAL_STRUCT_DAMAGED;
    }
    return err;
}
