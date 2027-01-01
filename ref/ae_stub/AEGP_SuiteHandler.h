#pragma once
// ---------------------------------------------------------------------------
// AE SDK stub: AEGP_SuiteHandler.h
// The legacy About() handler uses AEGP_SuiteHandler(in_data->pica_basicP)
// and ANSIACallbacksSuite1()->sprintf() to build its about message. The
// harness supplies a working sprintf built on vsnprintf; no host suites exist.
// See ref/README.md for the stub-replacement list.
// ---------------------------------------------------------------------------

#include <stdarg.h>
#include <stdio.h>
#include "AE_Effect.h"

typedef struct PF_ANSICallbacksSuite1 {
    int (*sprintf)(char* dst, const char* fmt, ...);
} PF_ANSICallbacksSuite1;

static inline int stretch_ref_sprintf(char* dst, const char* fmt, ...)
{
    va_list ap;
    va_start(ap, fmt);
    const int r = vsnprintf(dst, 256, fmt, ap);
    va_end(ap);
    return r;
}

class AEGP_SuiteHandler
{
public:
    AEGP_SuiteHandler(SPBasicSuite* basicP)
        : m_basicP(basicP)
    {
    }

    PF_ANSICallbacksSuite1* ANSICallbacksSuite1()
    {
        static PF_ANSICallbacksSuite1 suite = { &stretch_ref_sprintf };
        return &suite;
    }

private:
    SPBasicSuite* m_basicP;
};
