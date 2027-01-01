# Apps that speak ECSS PUS, each a library of its own. Only the function that
# describes the app can be seen from outside: all contain the same PUS layer, and
# must not get hold of each other's. What they do share is the simulated hardware.
cmake_minimum_required(VERSION 3.18)
project(firstbeep_pus CXX)
set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_EXTENSIONS OFF)
set(CMAKE_CXX_VISIBILITY_PRESET hidden)
set(CMAKE_VISIBILITY_INLINES_HIDDEN ON)
set(CMAKE_POSITION_INDEPENDENT_CODE ON)

set(ECSS ${CMAKE_CURRENT_SOURCE_DIR}/ecss-services)
set(ETL ${CMAKE_CURRENT_SOURCE_DIR}/etl)

# The library's own settings, but for what differs per app.
file(READ ${ECSS}/inc/Platform/x86/ECSS_Definitions.hpp SETTINGS)
string(REPLACE "ApplicationId = 1;" "ApplicationId = PUS_APID;" SETTINGS "${SETTINGS}")
string(REPLACE "ECSSFunctionNameLength = 6;" "ECSSFunctionNameLength = 1;" SETTINGS "${SETTINGS}")
string(REPLACE "ECSSFunctionMapSize = 5;" "ECSSFunctionMapSize = 8;" SETTINGS "${SETTINGS}")
file(WRITE ${CMAKE_CURRENT_BINARY_DIR}/settings/ECSS_Definitions.hpp "${SETTINGS}")

set(PUS_LAYER
    src/app.cpp
    ${ECSS}/src/Service.cpp
    ${ECSS}/src/ServicePool.cpp
    ${ECSS}/src/ErrorHandler.cpp
    ${ECSS}/src/Message.cpp
    ${ECSS}/src/MessageParser.cpp
    ${ECSS}/src/Helpers/CRCHelper.cpp
    ${ECSS}/src/Time/UTCTimestamp.cpp
    ${ECSS}/src/Services/RequestVerificationService.cpp
    ${ECSS}/src/Services/HousekeepingService.cpp
    ${ECSS}/src/Services/EventReportService.cpp
    ${ECSS}/src/Services/FunctionManagementService.cpp
    ${ECSS}/src/Services/ParameterService.cpp
    ${ECSS}/src/Services/TestService.cpp)

add_library(pus_world SHARED world/world.cpp)
target_compile_options(pus_world PRIVATE -Wall -Wextra)
target_include_directories(pus_world PUBLIC world)
target_link_options(pus_world PRIVATE -static-libstdc++ -static-libgcc -Wl,--exclude-libs,ALL)

function(add_pus_app name apid source)
  add_library(${name} SHARED ${source} ${PUS_LAYER})
  target_compile_definitions(${name} PRIVATE PUS_APID=${apid} LOGLEVEL_ERROR)
  target_include_directories(${name} PUBLIC include)
  target_include_directories(${name} PRIVATE src platform ${CMAKE_CURRENT_BINARY_DIR}/settings)
  target_include_directories(${name} SYSTEM PRIVATE ${ECSS}/inc ${ETL}/include)
  set_source_files_properties(src/app.cpp ${source} PROPERTIES COMPILE_OPTIONS "-Wall;-Wextra")
  target_link_libraries(${name} PRIVATE pus_world)
  # C++ itself comes along, so that nothing depends on the host's.
  target_link_options(${name} PRIVATE -Wl,-Bsymbolic -Wl,--no-undefined -static-libstdc++ -static-libgcc
                      -Wl,--exclude-libs,ALL)
endfunction()

add_pus_app(pus_obc 0x100 src/obc.cpp)
add_pus_app(pus_eps 0x101 src/eps.cpp)
add_pus_app(pus_xband 0x102 src/xband.cpp)
add_pus_app(pus_wheels 0x103 src/wheels.cpp)
add_pus_app(pus_thermal 0x104 src/thermal.cpp)
add_pus_app(pus_camera 0x105 src/camera.cpp)
add_pus_app(pus_battery 0x111 src/battery.cpp)
add_pus_app(pus_sband 0x112 src/sband.cpp)
add_pus_app(pus_attitude 0x113 src/attitude.cpp)
add_pus_app(pus_store 0x120 src/store.cpp)
add_pus_app(pus_lines 0x121 src/lines.cpp)
add_pus_app(pus_checkout 0x1F0 src/checkout.cpp)

# All of them in one program, without any flight software: ./pus_alone <TM port> <TC port>
add_executable(pus_alone src/alone.cpp)
target_include_directories(pus_alone PRIVATE include)
target_link_libraries(pus_alone PRIVATE pus_obc pus_eps pus_xband pus_wheels pus_thermal pus_camera pus_battery
                      pus_sband pus_attitude pus_store pus_lines pus_checkout)
