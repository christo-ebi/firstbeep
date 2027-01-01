#ifndef Target_TargetTopologyDefs_HPP
#define Target_TargetTopologyDefs_HPP

// Used by the code that F´ writes for the buffer manager.
#include <cstring>
#include "Svc/Subtopologies/CdhCore/PingEntries.hpp"
#include "Svc/Subtopologies/CdhCore/SubtopologyTopologyDefs.hpp"
#include "Svc/Subtopologies/ComCcsds/PingEntries.hpp"
#include "Svc/Subtopologies/ComCcsds/SubtopologyTopologyDefs.hpp"
#include "Target/Top/FppConstantsAc.hpp"

namespace PingEntries {
namespace Target_rateGroup10Hz {
enum { WARN = 3, FATAL = 5 };
}
namespace Target_rateGroup1Hz {
enum { WARN = 3, FATAL = 5 };
}
}  // namespace PingEntries

namespace Target {

struct TopologyState {
    const char* address;  //!< Where telemetry goes
    U16 tmPort;
    U16 tcPort;  //!< Where commands arrive
    CdhCore::SubtopologyState cdhCore;
    ComCcsds::SubtopologyState comCcsds;
};

namespace PingEntries = ::PingEntries;
}  // namespace Target

#endif
