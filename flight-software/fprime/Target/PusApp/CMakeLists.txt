register_fprime_module(
  AUTOCODER_INPUTS
    "${CMAKE_CURRENT_LIST_DIR}/PusApp.fpp"
  SOURCES
    "${CMAKE_CURRENT_LIST_DIR}/PusApp.cpp"
  HEADERS
    "${CMAKE_CURRENT_LIST_DIR}/PusApp.hpp"
)
target_include_directories(${FPRIME_CURRENT_MODULE} PUBLIC "$ENV{FIRSTBEEP_TARGETS}/pus/include")
