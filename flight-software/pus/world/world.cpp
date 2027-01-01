#include "world.hpp"
#include <algorithm>
#include <chrono>
#include <cmath>

namespace {
constexpr double Step = 0.1; // seconds
constexpr double OrbitSeconds = 300;
constexpr double LitPart = 0.6;
constexpr double PercentPerAmpSecond = 100.0 / 1800; // half an amp hour

double seconds = 0;

// Moves a value towards another. After `slowness` seconds a third of the way is left.
void follow(double& value, double target, double slowness) {
	value += (target - value) * (1 - std::exp(-Step / slowness));
}

void moveSun(World& w) {
	w.orbit = std::fmod(w.orbit + Step / OrbitSeconds, 1.0);
	w.isLit = w.sun == Sun::Orbit ? w.orbit < LitPart : w.sun == Sun::Light;
}

double transmitterCurrent(const World& w) {
	if (!w.isPowered(XbtLine)) {
		return 0;
	}
	if (w.transmits) {
		return w.has(XbtShort) ? 6.0 : 0.45 + 0.35 * w.radiated;
	}
	return w.warmsUp ? 0.4 : 0.1;
}

// Turns the wheels, and returns what they draw. Speeding up costs far more than
// keeping a speed.
double turnWheels(World& w) {
	const bool isDriven = w.isPowered(WheelLine) && w.wheelsOn;
	double current = isDriven ? 0.15 : 0;
	for (int i = 0; i < 3; i++) {
		const bool isStiff = i == 1 && w.has(WheelFriction);
		if (!isDriven) {
			follow(w.wheel[i], 0, isStiff ? 2 : 20);
			continue;
		}
		const double most = isStiff ? 600 : 6000;
		const double missing = std::clamp(w.wheelTarget[i], -most, most) - w.wheel[i];
		const double change = std::clamp(missing, -400 * Step, 400 * Step);
		w.wheel[i] += change;
		current += std::abs(change) / (400 * Step) * 0.5 + std::abs(w.wheel[i]) * 2e-5;
		if (isStiff && w.wheelTarget[i] != 0) {
			current += 0.7;
		}
	}
	return current;
}

void useEnergy(World& w) {
	w.lineCurrent[XbtLine] = transmitterCurrent(w);
	w.lineCurrent[WheelLine] = turnWheels(w);
	w.lineCurrent[CameraLine] = w.isPowered(CameraLine) ? (w.takesImage ? 0.9 : 0.2) : 0;
	const bool heats = w.heater || w.has(HeaterStuck);
	const double lowRate = 0.25 * std::pow(10, (w.lowRatePower - 27) / 10);
	w.busCurrent = 0.55 + lowRate + (heats ? 0.8 : 0) + 0.015 * std::sin(seconds / 7);
	for (const double current : w.lineCurrent) {
		w.busCurrent += current;
	}
	const double available = !w.isLit ? 0 : w.has(ArrayLost) ? 1.5 : 4.0;
	// A full battery takes no more, and the array gives only what is used.
	const bool isFull = w.charge >= 95;
	w.arrayCurrent = isFull ? std::min(available, w.busCurrent) : available;
	w.batteryCurrent = w.arrayCurrent - w.busCurrent;
	w.charge = std::clamp(w.charge + w.batteryCurrent * PercentPerAmpSecond * Step, 0.0, 100.0);
	w.busVoltage = 22.5 + 0.07 * w.charge - 0.05 * w.busCurrent + 0.008 * std::sin(seconds / 3);
}

void warmUp(World& w) {
	const bool heats = w.heater || w.has(HeaterStuck);
	follow(w.battery, (w.isLit ? 19.5 : 8.0) + (heats ? (w.has(HeaterStuck) ? 40 : 12.5) : 0), 50);
	follow(w.amplifier, 25 + (w.transmits ? 6 + 8 * w.radiated + (w.has(HotAmplifier) ? 60 : 0) : 0), 10);
	follow(w.wheels, 24 + 10 * w.lineCurrent[WheelLine], 30);
	follow(w.panel, w.isLit ? 45 : -20, 40);
	follow(w.board, w.isSafe ? 27 : 31, 40);
}

void turn(World& w) {
	const bool holds = w.isPowered(WheelLine) && w.wheelsOn && !w.has(WheelFriction);
	const bool points = w.pointing == Pointing::SunPointing || w.pointing == Pointing::Nadir;
	if (w.pointing == Pointing::Detumble) {
		follow(w.turning, 0.05, 4); // Magnetic coils need no wheels.
	}
	if (points && holds && w.turning < 1) {
		follow(w.turning, 0.02, 4);
		follow(w.error, 0.1, 3);
	} else {
		w.error = std::min(w.error + std::max(w.turning, points ? 1.0 : 0.05) * Step, 180.0);
	}
}

void sendData(World& w) {
	if (w.transmits && w.stored > 0) {
		const double piece = std::min(w.stored, w.rate / 8 * Step);
		w.stored -= piece;
		w.sent += piece;
	}
	follow(w.received, (w.has(SignalLost) ? -118 : -71) + 1.5 * std::sin(seconds / 9), 2);
}

void letTimePass(World& w) {
	seconds += Step;
	moveSun(w);
	useEnergy(w);
	warmUp(w);
	turn(w);
	sendData(w);
}

std::mutex gate;
World present;
std::chrono::steady_clock::time_point last = std::chrono::steady_clock::now();
} // namespace

Bench::Bench() : lock(gate), world(&present) {
	using namespace std::chrono;
	const auto now = steady_clock::now();
	const auto step = milliseconds(100);
	// After a long pause only the last part is made up for.
	last = std::max(last, now - std::chrono::seconds(10));
	while (last + step <= now) {
		last += step;
		letTimePass(present);
	}
}
