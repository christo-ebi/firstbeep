// On-board computer: the mode of the spacecraft, and a self-test that takes some
// seconds. It goes to SAFE by itself when the battery is nearly empty.
#include "app.hpp"

namespace {
Parameter<uint8_t> mode(1);               // 0 safe, 1 nominal
Parameter<uint8_t> load(30);              // percent
Parameter<int16_t> coreTemperature(4400); // hundredths of a degree
Parameter<uint32_t> uptime(0);            // seconds
Parameter<uint16_t> testsDone(0);

enum Event : uint16_t { Started = 1, ModeChanged, TestEvent };
constexpr double Critical = 15; // percent of the battery
double seconds = 0;
Watch critical;

void changeMode(bool toSafe, const std::string& text) {
	Bench()->isSafe = toSafe;
	mode.setValue(toSafe ? 0 : 1);
	raiseEvent(toSafe ? Severity::Medium : Severity::Informative, ModeChanged, text);
}

void setMode(Arguments arguments) {
	const uint8_t wanted = byteAt(arguments, 0);
	if (wanted > 1) {
		return refuse(OutOfRange);
	}
	if (wanted == mode.getValue()) {
		return refuse(AlreadySo);
	}
	if (wanted == 1 && Bench()->charge < Critical) {
		return refuse(BatteryLow);
	}
	changeMode(wanted == 0, wanted == 0 ? "Mode is SAFE" : "Mode is NOMINAL");
}

void selfTest(Arguments arguments) {
	const uint8_t steps = byteAt(arguments, 0);
	if (steps < 1 || steps > 20) {
		return refuse(OutOfRange);
	}
	continueFor(steps, byteAt(arguments, 1) == 1);
	testsDone.setValue(testsDone.getValue() + 1);
}

void sendEvent(Arguments arguments) {
	const uint8_t severity = byteAt(arguments, 0);
	if (severity < 1 || severity > 4) {
		return refuse(OutOfRange);
	}
	raiseEvent(static_cast<Severity>(severity), TestEvent, "Event asked for by the ground");
}

void sendDamaged(Arguments) {
	damageNext();
}
} // namespace

void appStart() {
	raiseEvent(Severity::Informative, Started, "Computer started");
}

void appTick() {
	seconds += 0.1;
	const World w = *Bench();
	uptime.setValue(static_cast<uint32_t>(seconds));
	const double work = mode.getValue() == 0 ? 12 : 30 + (w.takesImage ? 35 : 0) + (w.transmits ? 10 : 0);
	load.setValue(static_cast<uint8_t>(work + 4 * std::sin(seconds / 5)));
	coreTemperature.setValue(static_cast<int16_t>(std::lround(4400 + 60 * std::sin(seconds / 11))));
	if (critical.begins(w.charge < Critical, w.charge > 40) && mode.getValue() == 1) {
		changeMode(true, "Mode is SAFE, the battery is nearly empty");
	}
}

std::vector<Shown> appReport() {
	return {{"MODE", mode, 1}, {"LOAD", load, 1}, {"CORE_TEMP", coreTemperature, 0.01}, {"UPTIME", uptime, 1}, {"TESTS", testsDone, 1}};
}

std::vector<Function> appFunctions() {
	return {{1, setMode}, {2, selfTest}, {3, sendEvent}, {4, sendDamaged}};
}

PUS_APP(pus_obc, "PUS_OBC")
