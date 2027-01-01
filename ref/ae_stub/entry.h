#pragma once
// ---------------------------------------------------------------------------
// AE SDK stubs: entry.h / AE_EffectCB.h / AE_EffectCBSuites.h / AE_GeneralPlug.h
// See ref/README.md for the stub-replacement list.
// ---------------------------------------------------------------------------

#include <string.h>
#include "AE_Effect.h"

typedef void* PF_PluginDataPtr;
typedef void* PF_PluginDataCB2;

// PF_CHECKOUT_PARAM / PF_CHECKIN_PARAM / PF_COPY replacements.
// The legacy render code checks out exactly one parameter (STRETCH_ANCHOR_POINT)
// and checks it back in immediately. The harness supplies the checked-out value
// through stretch_ref_set_anchor(); every other field of the checked-out
// PF_ParamDef is zero (AEFX_CLR_STRUCT semantics of the caller).
extern A_Fixed stretch_ref_anchor_x_fixed;
extern A_Fixed stretch_ref_anchor_y_fixed;
// Pixel size used by the PF_COPY stub. 0 = derive from PF_WorldFlag_DEEP
// (4 bytes without the flag, 8 with it), which reproduces the legacy
// Render() dispatch. The harness sets it explicitly when driving a depth
// that dispatch never selects (32bpc), so the shift~0 copy path stays exact.
extern size_t stretch_ref_pixel_bytes;

#ifdef __cplusplus
static inline PF_Err stretch_ref_stub_checkout_param(PF_ParamDef* def)
{
    def->u.td.x_value = stretch_ref_anchor_x_fixed;
    def->u.td.y_value = stretch_ref_anchor_y_fixed;
    return PF_Err_NONE;
}
static inline PF_Err stretch_ref_stub_copy(PF_LayerDef* src, PF_LayerDef* dst)
{
    // Models PF_COPY(src, dst, NULL, NULL): copies min(src,dst) width pixels of
    // each row, honoring rowbytes. Row padding is not touched.
    if (!src->data || !dst->data) {
        return PF_Err_BAD_CALLBACK_PARAM;
    }
    const size_t px = stretch_ref_pixel_bytes
        ? stretch_ref_pixel_bytes
        : ((src->world_flags & PF_WorldFlag_DEEP) ? 8 : 4);
    const A_long w = (src->width < dst->width) ? src->width : dst->width;
    const A_long h = (src->height < dst->height) ? src->height : dst->height;
    const A_long bytes = w * (A_long)px;
    for (A_long y = 0; y < h; ++y) {
        const unsigned char* s = reinterpret_cast<const unsigned char*>(src->data) + y * src->rowbytes;
        unsigned char* d = reinterpret_cast<unsigned char*>(dst->data) + y * dst->rowbytes;
        if (bytes > 0) {
            memcpy(d, s, (size_t)bytes);
        }
    }
    return PF_Err_NONE;
}
#endif

#define PF_CHECKOUT_PARAM(in_data, index, time, step, scale, def) \
    stretch_ref_stub_checkout_param(def)
#define PF_CHECKIN_PARAM(in_data, def) (PF_Err_NONE)
#define PF_COPY(src, dst, src_rect, dst_rect) stretch_ref_stub_copy(src, dst)

// PF_REGISTER_EFFECT_EXT2: registers the effect with the host. The harness has
// no host registry; the call is recorded as a stub returning success.
#define AE_RESERVED_INFO 0
#define PF_REGISTER_EFFECT_EXT2(inPtr, cb, name, match, category, reserved, entry, url) \
    (static_cast<void>(inPtr), static_cast<void>(cb), static_cast<void>(name), \
     static_cast<void>(match), static_cast<void>(category), static_cast<void>(entry), \
     static_cast<void>(url), PF_Err_NONE)
