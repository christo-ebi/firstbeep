# An F´ deployment for FirstBeep: a component with native commands, events and
# telemetry, and two apps that speak ECSS PUS.
cmake_minimum_required(VERSION 3.26)
project(Target VERSION 1.0.0 LANGUAGES C CXX)
set(FPRIME_INCLUDE_FRAMEWORK_CODE OFF)
set(FPRIME ${CMAKE_CURRENT_LIST_DIR}/fprime)
find_package(FPrime REQUIRED PATHS "${FPRIME}")
add_subdirectory("${FPRIME}" "F-Prime")
add_fprime_subdirectory("${CMAKE_CURRENT_LIST_DIR}/Target/")
