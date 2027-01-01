// Battery and solar array: how full the battery is, and what fills it.
#include "app.hpp"

namespace {
Parameter<uint16_t> charge(800);  // tenths of a percent
Parameter<int16_t> current(0);    // mA, negative while it empties
Parameter<uint16_t> array(0);     // mA
Parameter<uint8_t> sun(1);

enum Event : uint16_t { Started = 1, SunChanged, Low, NearlyEmpty };
Watch low;
Watch nearlyEmpty;
} // namespace

void appStart() {
	raiseEvent(Severity::Informative, Started, "Battery manager started");
}

void appTick() {
	const World w = *Bench();
	charge.setValue(scaled<uint16_t>(w.charge, 10));
	current.setValue(scaled<int16_t>(w.batteryCurrent, 1000));
	array.setValue(scaled<uint16_t>(w.arrayCurrent, 1000));
	if (sun.getValue() != (w.isLit ? 1 : 0)) {
		sun.setValue(w.isLit ? 1 : 0);
		raiseEvent(Severity::Informative, SunChanged, w.isLit ? "Sunlight begins" : "Eclipse begins");
	}
	if (low.begins(w.charge < 35, w.charge > 40)) {
		raiseEvent(Severity::Medium, Low, "Battery is low");
	}
	if (nearlyEmpty.begins(w.charge < 20, w.charge > 40)) {
		raiseEvent(Severity::High, NearlyEmpty, "Battery is nearly empty");
	}
}

std::vector<Shown> appReport() {
	return {{"SOC", charge, 0.1}, {"BAT_I", current, 0.001}, {"ARRAY_I", array, 0.001}, {"SUN", sun, 1}};
}

std::vector<Function> appFunctions() {
	return {};
}

PUS_APP(pus_battery, "PUS_BATTERY")
