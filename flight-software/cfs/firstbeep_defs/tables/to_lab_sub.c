/* What TO_LAB sends to the ground. It sends nothing that is not listed here. */
#include "cfe_msgids.h"
#include "cfe_sb_api_typedefs.h"
#include "cfe_tbl_filedef.h"
#include "sample_app_msgids.h"
#include "ci_lab_msgids.h"
#include "to_lab_msgids.h"
#include "to_lab_tbl.h"

#define FROM(mid, most) { CFE_SB_MSGID_WRAP_VALUE(mid), { 0, 0 }, most }

TO_LAB_Subs_t Subscriptions = { .Subs = {
    FROM(CFE_EVS_LONG_EVENT_MSG_MID, 32),
    FROM(CFE_ES_HK_TLM_MID, 4),
    FROM(CFE_EVS_HK_TLM_MID, 4),
    FROM(CI_LAB_HK_TLM_MID, 4),
    FROM(TO_LAB_HK_TLM_MID, 4),
    FROM(SAMPLE_APP_HK_TLM_MID, 4),
    /* Everything from the PUS apps: 0x0800 and their APID. */
    FROM(0x0900, 32),
    FROM(0x0901, 32),
    FROM(0x0902, 32),
    FROM(0x0903, 32),
    FROM(0x0904, 32),
    FROM(0x0905, 32),
    FROM(0x0911, 32),
    FROM(0x0912, 32),
    FROM(0x0913, 32),
    FROM(0x0920, 32),
    FROM(0x0921, 32),
    FROM(0x09F0, 32),
    { CFE_SB_MSGID_RESERVED, { 0, 0 }, 0 },
} };

CFE_TBL_FILEDEF(Subscriptions, TO_LAB.Subscriptions, TO Lab Sub Tbl, to_lab_sub.tbl)
