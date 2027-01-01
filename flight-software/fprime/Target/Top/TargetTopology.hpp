#ifndef Target_TargetTopology_HPP
#define Target_TargetTopology_HPP

#include "Target/Top/TargetTopologyAc.hpp"

namespace Target {
void setupTopology(const TopologyState& state);
//! Goes on until stopRateGroups() is called.
void startRateGroups();
void stopRateGroups();
void teardownTopology(const TopologyState& state);
}  // namespace Target

#endif
