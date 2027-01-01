/* A cFS app around an app that speaks ECSS PUS. cFS only passes its packets on:
 * CI_LAB puts commands on the software bus as they come, this app hands them to
 * the PUS layer, and TO_LAB sends its packets to the ground.
 *
 * It is built once for each PUS app, which PUS_DESCRIBE names. */
#include "cfe.h"
#include "pus_app.h"
#include <string.h>

/* A message ID is the first two bytes of a packet: 0x1800 for commands and
 * 0x0800 for telemetry, and the APID. */
#define COMMANDS_OF(apid) CFE_SB_ValueToMsgId(0x1800 | (apid))
#define PIPE_DEPTH        20
#define TICK_MS           100

static void Send(void *Context, const uint8_t *Packet, size_t Length)
{
    CFE_SB_Buffer_t *Buffer = CFE_SB_AllocateMessageBuffer(Length);

    (void)Context;
    if (Buffer != NULL)
    {
        memcpy(Buffer, Packet, Length);
        /* "false": this is a whole packet. cFE would otherwise write its own
         * sequence count into it, and the checksum would be wrong. */
        if (CFE_SB_TransmitBuffer(Buffer, false) != CFE_SUCCESS)
        {
            CFE_SB_ReleaseMessageBuffer(Buffer);
        }
    }
}

static void Log(void *Context, const char *Line)
{
    const PusApp *App = Context;
    OS_printf("%s: %s\n", App->name, Line);
}

void PUS_CFS_AppMain(void)
{
    const PusApp    *App       = PUS_DESCRIBE();
    PusHost          Host      = { (void *)App, Send, Log };
    uint32           RunStatus = CFE_ES_RunStatus_APP_RUN;
    CFE_SB_PipeId_t  Pipe      = CFE_SB_INVALID_PIPE;
    CFE_SB_Buffer_t *Command;
    CFE_MSG_Size_t   Size;
    CFE_Status_t     Status;

    Status = CFE_EVS_Register(NULL, 0, CFE_EVS_EventFilter_BINARY);
    if (Status == CFE_SUCCESS)
    {
        Status = CFE_SB_CreatePipe(&Pipe, PIPE_DEPTH, App->name);
    }
    if (Status == CFE_SUCCESS)
    {
        Status = CFE_SB_Subscribe(COMMANDS_OF(App->apid), Pipe);
    }
    if (Status != CFE_SUCCESS)
    {
        CFE_ES_WriteToSysLog("%s: cannot start, status 0x%08X\n", App->name, (unsigned int)Status);
        RunStatus = CFE_ES_RunStatus_APP_ERROR;
    }
    else
    {
        App->start(&Host);
    }

    while (CFE_ES_RunLoop(&RunStatus))
    {
        Status = CFE_SB_ReceiveBuffer(&Command, Pipe, TICK_MS);
        if (Status == CFE_SUCCESS && CFE_MSG_GetSize(&Command->Msg, &Size) == CFE_SUCCESS)
        {
            App->receive((const uint8_t *)Command, Size);
        }
        App->tick();
    }
    CFE_ES_ExitApp(RunStatus);
}
