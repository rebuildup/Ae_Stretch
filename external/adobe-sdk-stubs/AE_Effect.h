#pragma once
// ---------------------------------------------------------------------------
// AE SDK stub: AE_Effect.h
// Minimal AE scalar / pixel / world / data types used by the legacy kernel.
// Layouts follow the real SDK (verified against after-effects-sys 0.4.0
// bindings generated from the actual SDK headers):
//   - PF_Pixel / PF_Pixel16 / PF_PixelFloat fields are ordered
//     alpha, red, green, blue  => memory order is ARGB, NOT BGRA.
//   - PF_WorldFlag_DEEP = 1 (16bpc worlds only; 32bpc worlds are told apart
//     via PF_GetPixelFormat, which the legacy code never calls).
// See ref/README.md for the stub-replacement list.
// ---------------------------------------------------------------------------

#include <stdint.h>
#include <stddef.h>

typedef uint8_t  A_u_char;
typedef uint16_t A_u_short;
typedef uint32_t A_u_long;
typedef int32_t  A_long;
typedef int16_t  A_short;
typedef int32_t  A_Fixed;   // 16.16 fixed point
typedef char     A_char;
typedef int      A_boolean;
typedef float    PF_FpShort;
typedef double   PF_FpLong;
typedef void*    PF_Handle;
typedef void*    PF_ProgPtr;

// Error codes (real values from AE_Effect.h / after-effects-sys bindings).
typedef A_long PF_Err;
enum {
    PF_Err_NONE = 0,
    PF_Err_OUT_OF_MEMORY = 4,
    PF_Err_INTERNAL_STRUCT_DAMAGED = 512,
    PF_Err_INVALID_INDEX = 513,
    PF_Err_UNRECOGNIZED_PARAM_TYPE = 514,
    PF_Err_INVALID_CALLBACK = 515,
    PF_Err_BAD_CALLBACK_PARAM = 516
};

// World flags (real values).
typedef A_u_long PF_WorldFlags;
enum {
    PF_WorldFlag_NONE = 0,
    PF_WorldFlag_DEEP = 1,        // 16bpc worlds only (NOT set for 32bpc float)
    PF_WorldFlag_WRITEABLE = 2
};

// Out flags (real values, see StretchPiPL.r literals).
typedef A_u_long PF_OutFlags;
typedef A_u_long PF_OutFlags2;
#define PF_OutFlag_PIX_INDEPENDENT      0x00000200L
#define PF_OutFlag_I_EXPAND_BUFFER      0x00000400L
#define PF_OutFlag_DEEP_COLOR_AWARE     0x02000000L
#define PF_OutFlag2_REVEALS_ZERO_ALPHA  0x00000080L
#define PF_OutFlag2_SUPPORTS_THREADED_RENDERING 0x08000000L

// Version encoding. Matches the PiPL literal 589824 for (1,2,0,DEVELOP,0).
#define PF_VERSION(mj, mn, b, st, bl) \
    ((A_u_long)(((A_u_long)(mj) << 19) | ((A_u_long)(mn) << 15) | \
                ((A_u_long)(st) << 9)  |  (A_u_long)(b)))

// Command selector values are harness-local; only equality is meaningful.
typedef enum {
    PF_Cmd_ABOUT = 1,
    PF_Cmd_GLOBAL_SETUP = 2,
    PF_Cmd_PARAMS_SETUP = 3,
    PF_Cmd_FRAME_SETUP = 4,
    PF_Cmd_RENDER = 5
} PF_Cmd;

typedef struct { A_long h, v; } PF_Point;
typedef struct { A_long num; A_u_long den; } PF_RationalScale;
typedef struct { A_long left, top, right, bottom; } PF_UnionableRect;

// Pixels: field order alpha, red, green, blue (memory order ARGB).
typedef struct PF_Pixel {
    A_u_char alpha, red, green, blue;
} PF_Pixel;
typedef PF_Pixel PF_Pixel8;

typedef struct PF_Pixel16 {
    A_u_short alpha, red, green, blue;
} PF_Pixel16;

typedef struct PF_PixelFloat {
    PF_FpShort alpha, red, green, blue;
} PF_PixelFloat;
typedef PF_PixelFloat PF_Pixel32;

typedef void* PF_PixelPtr;

// Effect world / layer param.
typedef struct PF_LayerDef {
    void*            reserved0;
    void*            reserved1;
    PF_WorldFlags    world_flags;
    PF_PixelPtr      data;
    A_long           rowbytes;
    A_long           width;
    A_long           height;
    PF_UnionableRect extent_hint;
    void*            platform_ref;
    A_long           reserved_long1;
    void*            reserved_long4;
    PF_RationalScale pix_aspect_ratio;
    void*            reserved_long2;
    A_long           origin_x;
    A_long           origin_y;
    A_long           reserved_long3;
} PF_LayerDef;
typedef PF_LayerDef PF_EffectWorld;

// Parameter value structures (only the fields the legacy code touches).
typedef enum { PF_Precision_INTEGER = 0 } PF_Precision;

typedef struct PF_FloatSliderDef {
    PF_FpLong  value;
    PF_FpLong  phase;
    A_char     value_desc[32];
    PF_FpShort valid_min;
    PF_FpShort valid_max;
    PF_FpShort slider_min;
    PF_FpShort slider_max;
    PF_FpShort dephault;
    PF_Precision precision;
    A_u_long   display_flags;
    A_u_long   fs_flags;
    PF_FpShort curve_tolerance;
    A_boolean  useExponent;
    PF_FpShort exponent;
} PF_FloatSliderDef;

typedef struct PF_AngleDef {
    A_Fixed value;
    A_Fixed dephault;
    A_Fixed valid_min;
    A_Fixed valid_max;
} PF_AngleDef;

typedef struct PF_PointDef {
    A_Fixed   x_value;
    A_Fixed   y_value;
    A_char    reserved[3];
    A_boolean restrict_bounds;
    A_Fixed   x_dephault;
    A_Fixed   y_dephault;
} PF_PointDef;

typedef struct PF_PopupDef {
    A_short       value;
    A_short       num_choices;
    A_short       dephault;
    const A_char* nameptr;
} PF_PopupDef;

typedef union PF_ParamDefU {
    PF_LayerDef      ld;
    PF_FloatSliderDef fs_d;
    PF_AngleDef      ad;
    PF_PointDef      td;
    PF_PopupDef      pd;
} PF_ParamDefU;

typedef struct PF_ParamDef {
    A_u_long     param_flags;
    A_u_long     param_type;
    A_char       name[32];
    PF_ParamDefU u;
} PF_ParamDef;

// In/out data (only the fields the legacy code touches).
typedef struct SPBasicSuite { void* AcquireSuite; void* ReleaseSuite; } SPBasicSuite;

typedef struct PF_InData {
    PF_ProgPtr      effect_ref;
    A_long          num_params;
    A_long          current_time;
    A_long          time_step;
    A_u_long        time_scale;
    A_long          output_origin_x;
    A_long          output_origin_y;
    PF_RationalScale downsample_x;
    PF_RationalScale downsample_y;
    SPBasicSuite*   pica_basicP;
} PF_InData;

typedef struct PF_OutData {
    A_u_long     my_version;
    PF_Handle    global_data;
    A_long       num_params;
    A_long       width;
    A_long       height;
    PF_Point     origin;
    PF_OutFlags  out_flags;
    A_char       return_msg[256];
    PF_OutFlags2 out_flags2;
} PF_OutData;
