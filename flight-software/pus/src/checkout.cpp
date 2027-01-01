// Test equipment, which would not fly: it moves the sun, sets the battery, and
// breaks things on purpose.
#include "app.hpp"

namespace {
Parameter<uint8_t> sun(0);
Parameter<uint16_t> orbit(0); // tenths of a percent
Parameter<uint8_t> faults(0); // how many

enum Event : uint16_t { Started = 1, FaultChanged };

void setSun(Arguments arguments) {
	const uint8_t wanted = byteAt(arguments, 0);
	if (wanted > 2) {
		return refuse(OutOfRange);
	}
	Bench()->sun = static_cast<Sun>(wanted);
}

void setBattery(Arguments arguments) {
	const uint8_t wanted = byteAt(arguments, 0);
	if (wanted > 100) {
		return refuse(OutOfRange);
	}
	Bench()->charge = wanted;
}

void setMemory(Arguments arguments) {
	const int16_t wanted = halfwordAt(arguments, 0);
	if (wanted < 0 || wanted > StoreSize) {
		return refuse(OutOfRange);
	}
	Bench()->stored = wanted;
}

void breakPart(Arguments arguments) {
	const uint8_t fault = byteAt(arguments, 0);
	if (fault < 1 || fault >= FaultCount) {
		return refuse(OutOfRange);
	}
	Bench()->faults |= 1U << fault;
	raiseEvent(Severity::Informative, FaultChanged, "Test equipment: a fault was put in");
}

// Everything works again, but nothing is switched back on.
void repairAll(Arguments) {
	Bench()->faults = 0;
	raiseEvent(Severity::Informative, FaultChanged, "Test equipment: all faults removed");
}

void push(Arguments arguments) {
	const int16_t wanted = halfwordAt(arguments, 0);
	if (wanted < 0 || wanted > 1000) {
		return refuse(OutOfRange);
	}
	Bench()->turning = wanted / 100.0;
}
} // namespace

void appStart() {
	raiseEvent(Severity::Informative, Started, "Test equipment connected");
}

void appTick() {
	const World w = *Bench();
	sun.setValue(static_cast<uint8_t>(w.sun));
	orbit.setValue(scaled<uint16_t>(w.orbit * 100, 10));
	faults.setValue(static_cast<uint8_t>(__builtin_popcount(w.faults)));
}

std::vector<Shown> appReport() {
	return {{"SUN_MODE", sun, 1}, {"ORBIT", orbit, 0.1}, {"FAULTS", faults, 1}};
}

std::vector<Function> appFunctions() {
	return {{1, setSun}, {2, setBattery}, {3, setMemory}, {4, breakPart}, {5, repairAll}, {6, push}};
}

PUS_APP(pus_checkout, "PUS_CHECKOUT")
