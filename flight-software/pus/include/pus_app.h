/* An app that speaks ECSS PUS, for any flight software that can pass packets
 * on. Each app is a library of its own, so that nothing is shared between them.
 *
 * All functions of one app have to be called from the same thread. */
#ifndef PUS_APP_H
#define PUS_APP_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/* What the app needs from the flight software around it. */
typedef struct {
    void *context;
    /* Sends a telemetry packet to the ground. */
    void (*send)(void *context, const uint8_t *packet, size_t length);
    /* Writes a line to the log. */
    void (*log)(void *context, const char *line);
} PusHost;

typedef struct {
    const char *name;
    uint16_t apid;
    void (*start)(const PusHost *host);
    /* Takes a command packet as it came from the ground. */
    void (*receive)(const uint8_t *packet, size_t length);
    /* Does what is due. Call it ten times a second. */
    void (*tick)(void);
} PusApp;

/* The apps. CMakeLists.txt says which APID each has. */
const PusApp *pus_obc(void);
const PusApp *pus_eps(void);
const PusApp *pus_xband(void);
const PusApp *pus_wheels(void);
const PusApp *pus_thermal(void);
const PusApp *pus_camera(void);
const PusApp *pus_battery(void);
const PusApp *pus_sband(void);
const PusApp *pus_attitude(void);
const PusApp *pus_store(void);
const PusApp *pus_lines(void);
const PusApp *pus_checkout(void);

#ifdef __cplusplus
}
#endif
#endif
