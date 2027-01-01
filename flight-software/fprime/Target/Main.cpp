// Usage: Target [<address> <telemetry port> <command port>]
#include <Os/Os.hpp>
#include <csignal>
#include <cstdio>
#include <cstdlib>
#include "Target/Top/TargetTopology.hpp"

static void stop(int) {
    Target::stopRateGroups();
}

int main(int argc, char* argv[]) {
    // The log can be read at once, also through a pipe.
    (void)setvbuf(stdout, nullptr, _IOLBF, 0);
    Os::init();
    Target::TopologyState state;
    state.address = argc > 1 ? argv[1] : "127.0.0.1";
    state.tmPort = static_cast<U16>(argc > 2 ? std::atoi(argv[2]) : 2245);
    state.tcPort = static_cast<U16>(argc > 3 ? std::atoi(argv[3]) : 1245);
    (void)signal(SIGINT, stop);
    (void)signal(SIGTERM, stop);
    Target::setupTopology(state);
    Target::startRateGroups();
    Target::teardownTopology(state);
    return 0;
}
