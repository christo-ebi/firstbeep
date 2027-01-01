# What this cFS consists of: NASA's lab apps, sample app and sample library, and
# twelve apps that speak ECSS PUS.
SET(MISSION_NAME "FirstBeep")
SET(SPACECRAFT_ID 0x42)
list(APPEND MISSION_GLOBAL_APPLIST sample_app sample_lib ci_lab to_lab sch_lab pus_app)
SET(MISSION_CPUNAMES cpu1)
SET(cpu1_PROCESSORID 1)
SET(cpu1_FILELIST cfe_es_startup.scr)
