// Thermal control: temperatures from across the spacecraft, and a thermostat for
// the battery.
#include "app.hpp"

namespace {
Parameter<int16_t> panel(4000); // hundredths of a degree
Parameter<int16_t> board(3100);
Parameter<int16_t> battery(1950);
Parameter<uint8_t> thermostat(0);
Parameter<int16_t> setpoint(1500);

enum Event : uint16_t { Started = 1, Switched, BatteryHot };
constexpr double Hysteresis = 1;
constexpr double Hot = 35;
Watch hot;

void setThermostat(Arguments arguments) {
	const uint8_t wanted = byteAt(arguments, 0);
	const int16_t temperature = halfwordAt(arguments, 1);
	if (wanted > 1 || temperature < 0 || temperature > 3000) {
		return refuse(OutOfRange);
	}
	{
		Bench bench;
		bench->thermostat = wanted == 1;
		bench->setpoint = temperature / 100.0;
		bench->heater = bench->heater && wanted == 1;
	}
	raiseEvent(Severity::Informative, Switched, wanted == 1 ? "Thermostat on" : "Thermostat off");
}
} // namespace

void appStart() {
	raiseEvent(Severity::Informative, Started, "Thermal control started");
}

void appTick() {
	World w;
	{
		Bench bench;
		if (bench->thermostat && bench->battery < bench->setpoint - Hysteresis) {
			bench->heater = true;
		} else if (bench->thermostat && bench->battery > bench->setpoint + Hysteresis) {
			bench->heater = false;
		}
		w = *bench;
	}
	panel.setValue(scaled<int16_t>(w.panel, 100));
	board.setValue(scaled<int16_t>(w.board, 100));
	battery.setValue(scaled<int16_t>(w.battery, 100));
	thermostat.setValue(w.thermostat ? 1 : 0);
	setpoint.setValue(scaled<int16_t>(w.setpoint, 100));
	if (hot.begins(w.battery > Hot, w.battery < Hot - 3)) {
		raiseEvent(Severity::High, BatteryHot, "Battery is too warm");
	}
}

std::vector<Shown> appReport() {
	return {{"PANEL_TEMP", panel, 0.01}, {"BOARD_TEMP", board, 0.01}, {"BAY_TEMP", battery, 0.01}, {"THERMOSTAT", thermostat, 1}, {"SETPOINT", setpoint, 0.01}};
}

std::vector<Function> appFunctions() {
	return {{1, setThermostat}};
}

PUS_APP(pus_thermal, "PUS_THERMAL")
