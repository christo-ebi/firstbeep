#include "Target/Top/TargetTopology.hpp"
#include "pus_app.h"

namespace Target {

constexpr FwTaskPriorityType RECEIVE_PRIORITY = 34;

void setupTopology(const TopologyState& state) {
    initComponents(state);
    setBaseIds();
    connectComponents();
    configComponents(state);

    // Ten times a second, and once a second.
    const Svc::RateGroupDriver::DividerSet dividers{{{1, 0}, {10, 0}, {0, 0}}};
    rateGroupDriver.configure(dividers);
    const Svc::ActiveRateGroup::ContextArray contexts(0);
    rateGroup10Hz.configure(contexts);
    rateGroup1Hz.configure(contexts);
    pusObc.configure(pus_obc());
    pusEps.configure(pus_eps());
    (void)comDriver.configureSend(state.address, state.tmPort);
    (void)comDriver.configureRecv("0.0.0.0", state.tcPort, 2048);

    regCommands();
    // First the link, so that nothing is said to nobody.
    const Os::TaskString name("ReceiveTask");
    comDriver.start(name, RECEIVE_PRIORITY, Default::STACK_SIZE);
    startTasks(state);
}

void startRateGroups() {
    linuxTimer.startTimer(Fw::TimeInterval(0, 100000));
}

void stopRateGroups() {
    linuxTimer.quit();
}

void teardownTopology(const TopologyState& state) {
    stopTasks(state);
    freeThreads(state);
    comDriver.stop();
    (void)comDriver.join();
    tearDownComponents(state);
    deinitComponents(state);
}

}  // namespace Target
