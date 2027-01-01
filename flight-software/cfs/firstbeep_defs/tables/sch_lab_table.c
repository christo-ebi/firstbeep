/* Which housekeeping SCH_LAB asks for, and how often: 100 ticks are a second. */
#include "cfe.h"
#include "cfe_msgids.h"
#include "cfe_tbl_filedef.h"
#include "sample_app_msgids.h"
#include "ci_lab_msgids.h"
#include "to_lab_msgids.h"
#include "sch_lab_tbl.h"

SCH_LAB_ScheduleTable_t Schedule = {
    .TickRate = 100,
    .Config   = {
        { CFE_SB_MSGID_WRAP_VALUE(SAMPLE_APP_SEND_HK_MID), 100, 0 },
        { CFE_SB_MSGID_WRAP_VALUE(CI_LAB_SEND_HK_MID), 100, 0 },
        { CFE_SB_MSGID_WRAP_VALUE(TO_LAB_SEND_HK_MID), 100, 0 },
        { CFE_SB_MSGID_WRAP_VALUE(CFE_ES_SEND_HK_MID), 100, 0 },
        { CFE_SB_MSGID_WRAP_VALUE(CFE_EVS_SEND_HK_MID), 100, 0 },
    },
};

CFE_TBL_FILEDEF(Schedule, SCH_LAB.Schedule, Schedule Lab MsgID Table, sch_lab_table.tbl)
