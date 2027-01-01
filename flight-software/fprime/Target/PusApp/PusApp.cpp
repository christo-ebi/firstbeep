#include "Target/PusApp/PusApp.hpp"
#include <cstdio>

namespace Target {

void PusApp::preamble() {
    const PusHost host = {this, PusApp::send, PusApp::log};
    this->m_app->start(&host);
}

void PusApp::commandIn_handler(FwIndexType, Fw::Buffer& fwBuffer) {
    this->m_app->receive(fwBuffer.getData(), fwBuffer.getSize());
    this->commandReturnOut_out(0, fwBuffer);
}

void PusApp::schedIn_handler(FwIndexType, U32) {
    this->m_app->tick();
}

void PusApp::send(void* context, const uint8_t* packet, size_t length) {
    // The driver sends it before it returns, and changes nothing.
    Fw::Buffer buffer(const_cast<U8*>(packet), static_cast<Fw::Buffer::SizeType>(length));
    (void)static_cast<PusApp*>(context)->packetOut_out(0, buffer);
}

void PusApp::log(void* context, const char* line) {
    (void)std::printf("%s: %s\n", static_cast<PusApp*>(context)->m_app->name, line);
}

}  // namespace Target
