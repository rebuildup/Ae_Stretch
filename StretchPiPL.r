#include "AEConfig.h"
#include "AE_EffectVers.h"

/* Include AE_General.r for resource definitions on Mac */
#ifdef AE_OS_MAC
	#include <AE_General.r>
#endif

#if defined(__MACH__) && !defined(AE_OS_MAC)
	#define AE_OS_MAC 1
	#include <AE_General.r>
#endif
	
resource 'PiPL' (16000) {
	{	
		Kind {
			AEEffect
		},
		
		Name {
			"Stretch"
		},
		
		Category {
			"361do_plugins"
		},
#ifdef AE_OS_WIN
	#ifdef AE_PROC_INTELx64
		CodeWin64X86 {"EffectMain"},
	#endif
#else
	#ifdef AE_OS_MAC
		CodeMacIntel64 {"EffectMain"},
		CodeMacARM64 {"EffectMain"},
	#endif
#endif
		
		AE_PiPL_Version {
			2,
			0
		},
		
	AE_Effect_Spec_Version {
		PF_PLUG_IN_VERSION,
		PF_PLUG_IN_SUBVERS
	},
	
	AE_Effect_Version {
		/* PF_VERSION(1, 3, 0, PF_Stage_DEVELOP, 1) = 0x00098001.
		   Encoding per potistudio/aexlo crates/aexlo/src/pipl.rs EffectVersion::bits
		   (major<<19 | minor<<15 | bugfix<<11 | stage<<9 | build, Develop=0).
		   The previous literal 589824 encoded 1.2.0 develop build 0. */
		622593
	},
	
	AE_Effect_Info_Flags {
		0
	},
	
	AE_Effect_Global_OutFlags {
		// PF_OutFlag_DEEP_COLOR_AWARE | PF_OutFlag_PIX_INDEPENDENT | PF_OutFlag_I_EXPAND_BUFFER
		0x02000600
	},
		
		AE_Effect_Global_OutFlags_2 {
			// PF_OutFlag2_SUPPORTS_THREADED_RENDERING | PF_OutFlag2_REVEALS_ZERO_ALPHA
			0x08000080
		},
		
		AE_Effect_Match_Name {
			"361do Stretch"
		},
		
		AE_Reserved_Info {
			0
		},
		
		AE_Effect_Support_URL {
			"https://github.com/rebuildup/Ae_Stretch"
		}
	}
};
