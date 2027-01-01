// S-band transceiver: commands and housekeeping. It cannot be switched off.
#include "app.hpp"

namespace {
Parameter<int16_t> received(-710); // tenths of a dBm
Parameter<uint8_t> lock(1);
Parameter<int16_t> radiated(270);  // tenths of a dBm

enum Event : uint16_t { Started = 1, LockChanged };
constexpr double Weakest = -108; // dBm

void setPower(Arguments arguments) {
	const int16_t wanted = halfwordAt(arguments, 0);
	if (wanted < 200 || wanted > 330) {
		return refuse(OutOfRange);
	}
	Bench()->lowRatePower = wanted / 10.0;
}
} // namespace

void appStart() {
	raiseEvent(Severity::Informative, Started, "Transceiver started");
}

void appTick() {
	const World w = *Bench();
	received.setValue(scaled<int16_t>(w.received, 10));
	radiated.setValue(scaled<int16_t>(w.lowRatePower, 10));
	const bool isLocked = w.received > (lock.getValue() == 1 ? Weakest : Weakest + 4);
	if (isLocked != (lock.getValue() == 1)) {
		lock.setValue(isLocked ? 1 : 0);
		raiseEvent(isLocked ? Severity::Informative : Severity::Medium, LockChanged,
		           isLocked ? "Carrier found again" : "Carrier lost");
	}
}

std::vector<Shown> appReport() {
	return {{"RSSI", received, 0.1}, {"LOCK", lock, 1}, {"TX_POWER", radiated, 0.1}};
}

std::vector<Function> appFunctions() {
	return {{1, setPower}};
}

PUS_APP(pus_sband, "PUS_SBAND")
