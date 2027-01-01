#pragma once
// ---------------------------------------------------------------------------
// AE SDK stub: String_Utils.h
// The legacy code reads its strings through STR(id) -> GetStringPtr(id),
// which is implemented by the plugin itself (Stretch_Strings.cpp), not by the
// SDK. The declaration lives in the SDK header; the definition comes from the
// verbatim legacy source compiled into the harness (same translation unit,
// C++ linkage on both sides).
// ---------------------------------------------------------------------------

char* GetStringPtr(int strNum);

#define STR(x) GetStringPtr(x)
