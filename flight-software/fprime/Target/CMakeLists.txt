add_fprime_subdirectory("${CMAKE_CURRENT_LIST_DIR}/Heater/")
add_fprime_subdirectory("${CMAKE_CURRENT_LIST_DIR}/PusRouter/")
add_fprime_subdirectory("${CMAKE_CURRENT_LIST_DIR}/PusApp/")
add_fprime_subdirectory("${CMAKE_CURRENT_LIST_DIR}/Top/")

register_fprime_deployment(
  SOURCES
    "${CMAKE_CURRENT_LIST_DIR}/Main.cpp"
  DEPENDS
    ${PROJECT_NAME}_Top
)
# The PUS apps are libraries of their own, see ../pus.
target_link_libraries(${PROJECT_NAME} PUBLIC "$ENV{FIRSTBEEP_BUILD}/pus/libpus_eps.so" "$ENV{FIRSTBEEP_BUILD}/pus/libpus_obc.so")
set_target_properties(${PROJECT_NAME} PROPERTIES INSTALL_RPATH "$ENV{FIRSTBEEP_BUILD}/pus" BUILD_RPATH "$ENV{FIRSTBEEP_BUILD}/pus")
