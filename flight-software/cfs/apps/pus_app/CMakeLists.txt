project(CFS_PUS_APP C)
include_directories($ENV{FIRSTBEEP_TARGETS}/pus/include)

# All cFS apps from one source.
foreach(app obc eps xband wheels thermal camera battery
            sband attitude store lines checkout)
  add_cfe_app(pus_${app}_app fsw/src/pus_cfs_app.c)
  target_compile_definitions(pus_${app}_app PRIVATE PUS_DESCRIBE=pus_${app})
  target_link_libraries(pus_${app}_app $ENV{FIRSTBEEP_BUILD}/pus/libpus_${app}.so)
  set_target_properties(pus_${app}_app PROPERTIES INSTALL_RPATH "$ENV{FIRSTBEEP_BUILD}/pus")
endforeach()
