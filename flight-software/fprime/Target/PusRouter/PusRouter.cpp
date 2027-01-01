#include "Target/PusRouter/PusRouter.hpp"

namespace Target {

constexpr U16 FIRST_APID = 0x100;

void PusRouter::drvReceiveIn_handler(FwIndexType, Fw::Buffer& buffer, const Drv::ByteStreamStatus& status) {
    if (status == Drv::ByteStreamStatus::OP_OK && buffer.getSize() >= 6) {
        const U8* const packet = buffer.getData();
        const U16 apid = static_cast<U16>(((packet[0] & 0x07U) << 8U) | packet[1]);
        const FwIndexType app = static_cast<FwIndexType>(apid) - static_cast<FwIndexType>(FIRST_APID);
        if (app >= 0 && app < this->getNum_appOut_OutputPorts()) {
            // The app gives the buffer back to the driver.
            this->appOut_out(app, buffer);
            return;
        }
    }
    this->drvReceiveOut_out(0, buffer, status);
}

}  // namespace Target
