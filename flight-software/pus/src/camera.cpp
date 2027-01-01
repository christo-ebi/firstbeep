// Camera: takes images of the ground and puts them into the mass memory.
#include "app.hpp"

namespace {
enum State : uint8_t { Off, Ready, Imaging };
Parameter<uint8_t> state(Ready);
Parameter<uint16_t> images(0);

enum Event : uint16_t { Started = 1, Taken, Failed };
constexpr double ImageSize = 40; // MB
constexpr double Accurate = 5;   // °
uint8_t left = 0;
uint8_t ticks = 0;
bool isBroken = false;

void takeImages(Arguments arguments) {
	const uint8_t wanted = byteAt(arguments, 0);
	if (wanted < 1 || wanted > 10) {
		return refuse(OutOfRange);
	}
	Bench bench;
	if (left > 0) {
		return refuse(Busy);
	}
	if (!bench->isPowered(CameraLine)) {
		return refuse(NoPower);
	}
	if (bench->isSafe) {
		return refuse(InSafe);
	}
	if (bench->pointing != Pointing::Nadir || bench->error > Accurate) {
		return refuse(NotPointing);
	}
	if (bench->stored + wanted * ImageSize > StoreSize) {
		return refuse(StoreFull);
	}
	isBroken = bench->has(CameraBroken);
	bench->takesImage = true;
	left = wanted;
	ticks = 0;
	continueFor(wanted, isBroken);
}
} // namespace

void appStart() {
	raiseEvent(Severity::Informative, Started, "Camera ready");
}

void appTick() {
	bool isDone = false;
	World w;
	{
		Bench bench;
		// An image a second.
		if (left > 0 && ++ticks >= 10) {
			ticks = 0;
			left--;
			isDone = left == 0;
			if (!isBroken) {
				bench->stored = std::min(bench->stored + ImageSize, StoreSize);
				images.setValue(images.getValue() + 1);
			}
		}
		bench->takesImage = left > 0;
		w = *bench;
	}
	state.setValue(!w.isPowered(CameraLine) ? Off : left > 0 ? Imaging : Ready);
	if (isDone) {
		raiseEvent(isBroken ? Severity::Medium : Severity::Informative, isBroken ? Failed : Taken,
		           isBroken ? "The shutter did not open" : "Images stored");
	}
}

std::vector<Shown> appReport() {
	return {{"CAMERA", state, 1}, {"IMAGES", images, 1}};
}

std::vector<Function> appFunctions() {
	return {{1, takeImages}};
}

PUS_APP(pus_camera, "PUS_CAMERA")
