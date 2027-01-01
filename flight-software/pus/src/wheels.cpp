// Reaction wheels. Speeding them up draws far more than keeping their speed.
#include "app.hpp"

namespace {
Parameter<uint8_t> drive(1);
Parameter<int16_t> speed1(0); // rpm
Parameter<int16_t> speed2(0);
Parameter<int16_t> speed3(0);
Parameter<int16_t> temperature(2400); // hundredths of a degree

enum Event : uint16_t { Started = 1, Switched, AtSpeed, TooSlow, PowerLost };
constexpr double Tolerance = 5;     // rpm
constexpr uint8_t Patience = 30;    // tenths of a second
Watch atSpeed;
Watch tooSlow;
Watch powerLost;
double before = 0;
uint8_t stuckFor = 0;

void setDrive(Arguments arguments) {
	const uint8_t wanted = byteAt(arguments, 0);
	if (wanted > 1) {
		return refuse(OutOfRange);
	}
	{
		Bench bench;
		if (bench->wheelsOn == (wanted == 1)) {
			return refuse(AlreadySo);
		}
		bench->wheelsOn = wanted == 1;
		for (double& target : bench->wheelTarget) {
			target = wanted == 1 ? target : 0;
		}
	}
	raiseEvent(Severity::Informative, Switched, wanted == 1 ? "Wheel drive on" : "Wheel drive off");
}

void spin(Arguments arguments) {
	const int16_t wanted = halfwordAt(arguments, 0);
	if (wanted < -5000 || wanted > 5000) {
		return refuse(OutOfRange);
	}
	Bench bench;
	if (!bench->isPowered(WheelLine) || !bench->wheelsOn) {
		return refuse(NoPower);
	}
	if (bench->pointing != Pointing::Idle) {
		return refuse(WheelsInUse);
	}
	for (double& target : bench->wheelTarget) {
		target = wanted;
	}
}
} // namespace

void appStart() {
	raiseEvent(Severity::Informative, Started, "Wheels ready");
}

void appTick() {
	const World w = *Bench();
	speed1.setValue(scaled<int16_t>(w.wheel[0], 1));
	speed2.setValue(scaled<int16_t>(w.wheel[1], 1));
	speed3.setValue(scaled<int16_t>(w.wheel[2], 1));
	temperature.setValue(scaled<int16_t>(w.wheels, 100));
	const bool isPowered = w.isPowered(WheelLine);
	drive.setValue(isPowered && w.wheelsOn ? 1 : 0);
	double missing = 0;
	for (int i = 0; i < 3; i++) {
		missing = std::max(missing, std::abs(w.wheelTarget[i] - w.wheel[i]));
	}
	const bool wants = w.wheelTarget[0] != 0 && isPowered && w.wheelsOn;
	if (atSpeed.begins(wants && missing < Tolerance, missing > 100)) {
		raiseEvent(Severity::Informative, AtSpeed, "Wheels are at their speed");
	}
	// Not yet there, and getting no nearer.
	stuckFor = wants && missing > 100 && std::abs(missing - before) < 1 ? std::min(stuckFor + 1, 200) : 0;
	before = missing;
	if (tooSlow.begins(stuckFor > Patience, stuckFor == 0)) {
		raiseEvent(Severity::Medium, TooSlow, "Wheel 2 does not reach its speed");
	}
	if (powerLost.begins(!isPowered && std::abs(w.wheel[0]) > 100, isPowered)) {
		raiseEvent(Severity::Medium, PowerLost, "Wheels lost their power");
	}
}

std::vector<Shown> appReport() {
	return {{"DRIVE", drive, 1}, {"WHEEL1", speed1, 1}, {"WHEEL2", speed2, 1}, {"WHEEL3", speed3, 1}, {"WHEEL_TEMP", temperature, 0.01}};
}

std::vector<Function> appFunctions() {
	return {{1, setDrive}, {2, spin}};
}

PUS_APP(pus_wheels, "PUS_WHEELS")
