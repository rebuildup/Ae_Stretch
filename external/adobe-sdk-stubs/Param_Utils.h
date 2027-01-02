#pragma once
// ---------------------------------------------------------------------------
// AE SDK stub: Param_Utils.h
// The PF_ADD_* parameter macros of the legacy ParamsSetup. The harness never
// executes the parameter-add path; the stubs only need to compile.
// ParamsSetup's out_data->num_params = STRETCH_NUM_PARAMS is asserted by the
// harness (contract fixture).
// ---------------------------------------------------------------------------

#define PF_ADD_FLOAT_SLIDERX(NAME, VMIN, VMAX, SMIN, SMAX, DEFLT, PREC, UF, DF, ID) \
    do { static_cast<void>(NAME); static_cast<void>(VMIN); \
         static_cast<void>(VMAX); static_cast<void>(SMIN); \
         static_cast<void>(SMAX); static_cast<void>(DEFLT); \
         static_cast<void>(PREC); static_cast<void>(UF); \
         static_cast<void>(DF); static_cast<void>(ID); } while (0)

#define PF_ADD_POINT(NAME, X, Y, RESTRICT, ID) \
    do { static_cast<void>(NAME); static_cast<void>(X); \
         static_cast<void>(Y); static_cast<void>(RESTRICT); \
         static_cast<void>(ID); } while (0)

#define PF_ADD_ANGLE(NAME, DEFLT, ID) \
    do { static_cast<void>(NAME); static_cast<void>(DEFLT); \
         static_cast<void>(ID); } while (0)

#define PF_ADD_POPUP(NAME, N, DEFLT, CHOICES, ID) \
    do { static_cast<void>(NAME); static_cast<void>(N); \
         static_cast<void>(DEFLT); static_cast<void>(CHOICES); \
         static_cast<void>(ID); } while (0)
