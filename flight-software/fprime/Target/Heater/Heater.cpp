#include "Target/Heater/Heater.hpp"
#include <cmath>
#include <cstdio>

namespace Target {

void Heater::schedIn_handler(FwIndexType, U32) {
    const bool isOn = this->m_state == Switch::ON;
    this->m_seconds++;
    this->m_temperature += ((isOn ? 32.0 : 19.5) - this->m_temperature) * 0.02;
    const F32 heater = isOn ? 0.8F : 0.0F;
    const F32 bus = 1.2F + 0.015F * std::sin(static_cast<F32>(this->m_seconds) / 7.0F) + heater;
    const bool isOver = bus > this->m_limit;
    if (isOver && !this->m_isOver) {
        this->log_WARNING_HI_OverCurrent(bus, this->m_limit);
    }
    this->m_isOver = isOver;
    this->tlmWrite_Amps(Currents(bus, heater));
    this->tlmWrite_Temperature(this->m_temperature);
    this->tlmWrite_HeaterState(this->m_state);
    this->tlmWrite_Limit(this->m_limit);
    this->tlmWrite_Seconds(this->m_seconds);
    this->tlmWrite_IsWarm(this->m_temperature > 25.0);
    // To compare with what FirstBeep shows.
    (void)std::printf("HEATER: bus=%.4f heater=%.1f temperature=%.4f state=%d limit=%.2f seconds=%u\n",
                      static_cast<F64>(bus), static_cast<F64>(heater), this->m_temperature, this->m_state.e,
                      static_cast<F64>(this->m_limit), this->m_seconds);
}

void Heater::SET_HEATER_cmdHandler(FwOpcodeType opCode, U32 cmdSeq, const Switch& state) {
    if (state == this->m_state) {
        this->cmdResponse_out(opCode, cmdSeq, Fw::CmdResponse::EXECUTION_ERROR);
        return;
    }
    this->m_state = state;
    this->log_ACTIVITY_HI_HeaterSwitched(state);
    this->cmdResponse_out(opCode, cmdSeq, Fw::CmdResponse::OK);
}

void Heater::SET_LIMIT_cmdHandler(FwOpcodeType opCode, U32 cmdSeq, F32 limit) {
    if (!(limit >= 0.5F && limit <= 5.0F)) {
        this->log_WARNING_LO_LimitRefused(limit);
        this->cmdResponse_out(opCode, cmdSeq, Fw::CmdResponse::VALIDATION_ERROR);
        return;
    }
    this->m_limit = limit;
    this->cmdResponse_out(opCode, cmdSeq, Fw::CmdResponse::OK);
}

void Heater::SAY_cmdHandler(FwOpcodeType opCode, U32 cmdSeq, const Fw::CmdStringArg& text) {
    this->m_said++;
    this->log_ACTIVITY_LO_Said(Fw::LogStringArg(text.toChar()), this->m_said);
    this->tlmWrite_LastText(Fw::TlmString(text.toChar()));
    this->cmdResponse_out(opCode, cmdSeq, Fw::CmdResponse::OK);
}

void Heater::SEND_EVENT_cmdHandler(FwOpcodeType opCode, U32 cmdSeq, bool serious, I16 number) {
    if (serious) {
        this->log_WARNING_HI_AskedSerious(number, static_cast<U16>(number));
    } else {
        this->log_ACTIVITY_HI_Asked(number);
    }
    this->cmdResponse_out(opCode, cmdSeq, Fw::CmdResponse::OK);
}

}  // namespace Target
