// Attitude control: points the spacecraft with the wheels, and stops it with
// magnetic coils if it turns too fast.
#include "app.hpp"

namespace {
Parameter<uint8_t> mode(0);
Parameter<uint16_t> turning(50); // thousandths of a degree a second
Parameter<uint16_t> error(1200); // hundredths of a degree

enum Event : uint16_t { Started = 1, ModeChanged, Tumbling, OnTarget, PointingLost };
constexpr double Fast = 2;      // °/s
constexpr double SlowEnough = 1;
Watch tumbling;
Watch onTarget;
Watch pointingLost;

bool points(Pointing pointing) {
	return pointing == Pointing::SunPointing || pointing == Pointing::Nadir;
}

void setMode(Arguments arguments) {
	const uint8_t wanted = byteAt(arguments, 0);
	if (wanted > 3) {
		return refuse(OutOfRange);
	}
	const Pointing pointing = static_cast<Pointing>(wanted);
	{
		Bench bench;
		if (bench->pointing == pointing) {
			return refuse(AlreadySo);
		}
		if (points(pointing)) {
			if (!bench->isPowered(WheelLine) || !bench->wheelsOn) {
				return refuse(NoPower);
			}
			if (bench->turning > SlowEnough) {
				return refuse(TurnsTooFast);
			}
			const double speed = pointing == Pointing::Nadir ? 2400 : 1500;
			const double shares[] = {1, -0.8, 0.6};
			for (int i = 0; i < 3; i++) {
				bench->wheelTarget[i] = speed * shares[i];
			}
			// The other way is not where it looks now.
			bench->error = std::max(bench->error, 30.0);
		}
		bench->pointing = pointing;
	}
	const char* const texts[] = {"Attitude control is idle", "Stopping the rotation", "Turning to the sun", "Turning to the ground"};
	raiseEvent(Severity::Informative, ModeChanged, texts[wanted]);
}
} // namespace

void appStart() {
	raiseEvent(Severity::Informative, Started, "Attitude control started");
}

void appTick() {
	World w;
	bool tumbles = false;
	{
		Bench bench;
		tumbles = tumbling.begins(bench->turning > Fast, bench->turning < SlowEnough);
		if (tumbles) {
			bench->pointing = Pointing::Detumble;
		}
		w = *bench;
	}
	mode.setValue(static_cast<uint8_t>(w.pointing));
	turning.setValue(scaled<uint16_t>(w.turning, 1000));
	error.setValue(scaled<uint16_t>(w.error, 100));
	if (tumbles) {
		raiseEvent(Severity::High, Tumbling, "Turning too fast, stopping the rotation");
	}
	const bool isPointing = points(w.pointing);
	// Lost only if it was there before.
	const bool wasThere = onTarget.isSo();
	if (onTarget.begins(isPointing && w.error < 1, !isPointing || w.error > 5)) {
		raiseEvent(Severity::Informative, OnTarget, "Pointing reached");
	}
	if (pointingLost.begins(isPointing && wasThere && w.error > 5, w.error < 1 || !isPointing)) {
		raiseEvent(Severity::High, PointingLost, "Pointing lost");
	}
}

std::vector<Shown> appReport() {
	return {{"ATT_MODE", mode, 1}, {"TURN_RATE", turning, 0.001}, {"POINT_ERR", error, 0.01}};
}

std::vector<Function> appFunctions() {
	return {{1, setMode}};
}

PUS_APP(pus_attitude, "PUS_ATTITUDE")
