#ifndef Target_PusApp_HPP
#define Target_PusApp_HPP

#include "Target/PusApp/PusAppComponentAc.hpp"
#include "pus_app.h"

namespace Target {

class PusApp final : public PusAppComponentBase {
  public:
    explicit PusApp(const char* const compName) : PusAppComponentBase(compName) {}

    //! Chooses the app. Call it before the tasks start.
    void configure(const ::PusApp* app) { this->m_app = app; }

  private:
    void commandIn_handler(FwIndexType portNum, Fw::Buffer& fwBuffer) override;
    void schedIn_handler(FwIndexType portNum, U32 context) override;
    // Starts the app on the task of this component, which it stays on.
    void preamble() override;

    static void send(void* context, const uint8_t* packet, size_t length);
    static void log(void* context, const char* line);

    const ::PusApp* m_app = nullptr;
};

}  // namespace Target

#endif
