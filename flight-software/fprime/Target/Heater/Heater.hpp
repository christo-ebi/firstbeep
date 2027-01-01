#ifndef Target_Heater_HPP
#define Target_Heater_HPP

#include "Target/Heater/HeaterComponentAc.hpp"

namespace Target {

class Heater final : public HeaterComponentBase {
  public:
    explicit Heater(const char* const compName) : HeaterComponentBase(compName) {}

  private:
    void schedIn_handler(FwIndexType portNum, U32 context) override;
    void SET_HEATER_cmdHandler(FwOpcodeType opCode, U32 cmdSeq, const Target::Switch& state) override;
    void SET_LIMIT_cmdHandler(FwOpcodeType opCode, U32 cmdSeq, F32 limit) override;
    void SAY_cmdHandler(FwOpcodeType opCode, U32 cmdSeq, const Fw::CmdStringArg& text) override;
    void SEND_EVENT_cmdHandler(FwOpcodeType opCode, U32 cmdSeq, bool serious, I16 number) override;

    Switch m_state = Switch::OFF;
    F32 m_limit = 2.5F;
    F64 m_temperature = 19.5;
    U32 m_seconds = 0;
    U32 m_said = 0;
    bool m_isOver = false;
};

}  // namespace Target

#endif
