// Power control: the bus, the battery heater and a current limit.
#include "app.hpp"

namespace {
Parameter<uint16_t> busVoltage(28000);       // mV
Parameter<uint16_t> busCurrent(1250);        // mA
Parameter<int16_t> batteryTemperature(1950); // hundredths of a degree
Parameter<uint8_t> heater(0);
Parameter<int16_t> currentLimit(4000); // mA
Parameter<float> power(35.0F);         // W

enum Event : uint16_t { Started = 1, HeaterSwitched, OverCurrent };
Watch overCurrent;

void setHeater(Arguments arguments) {
	const uint8_t wanted = byteAt(arguments, 0);
	if (wanted > 1) {
		return refuse(OutOfRange);
	}
	Bench bench;
	if (wanted == (bench->heater ? 1 : 0)) {
		return refuse(AlreadySo);
	}
	bench->heater = wanted == 1;
}

void setLimit(Arguments arguments) {
	const int16_t limit = halfwordAt(arguments, 0);
	if (limit < 500 || limit > 8000) {
		return refuse(OutOfRange);
	}
	currentLimit.setValue(limit);
}

void sendDamaged(Arguments) {
	damageNext();
}
} // namespace

void appStart() {
	raiseEvent(Severity::Informative, Started, "Power control started");
}

void appTick() {
	const World w = *Bench();
	busCurrent.setValue(scaled<uint16_t>(w.busCurrent, 1000));
	busVoltage.setValue(scaled<uint16_t>(w.busVoltage, 1000));
	batteryTemperature.setValue(scaled<int16_t>(w.battery, 100));
	power.setValue(static_cast<float>(w.busVoltage * w.busCurrent));
	// The thermostat switches it too.
	if (heater.getValue() != (w.heater ? 1 : 0)) {
		heater.setValue(w.heater ? 1 : 0);
		raiseEvent(Severity::Informative, HeaterSwitched, w.heater ? "Heater on" : "Heater off");
	}
	const double limit = currentLimit.getValue() / 1000.0;
	if (overCurrent.begins(w.busCurrent > limit, w.busCurrent < limit - 0.1)) {
		raiseEvent(Severity::Medium, OverCurrent, "Bus current above its limit");
	}
}

std::vector<Shown> appReport() {
	return {{"BUS_V", busVoltage, 0.001}, {"BUS_I", busCurrent, 0.001},   {"BAT_TEMP", batteryTemperature, 0.01},
	        {"HEATER", heater, 1},        {"LIMIT", currentLimit, 0.001}, {"POWER", power, 1}};
}

std::vector<Function> appFunctions() {
	return {{1, setHeater}, {2, setLimit}, {3, sendDamaged}};
}

PUS_APP(pus_eps, "PUS_EPS")
