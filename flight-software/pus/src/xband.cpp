// X-band transmitter: sends what is in the mass memory. It draws more than any
// other unit, and gets hot.
#include "app.hpp"

namespace {
enum State : uint8_t { Off, Standby, WarmingUp, On };
Parameter<uint8_t> state(Standby);
Parameter<uint16_t> radiated(0);       // mW
Parameter<uint16_t> rate(1000);        // tenths of a Mbit/s
Parameter<int16_t> temperature(2500);  // hundredths of a degree
Parameter<uint32_t> sent(0);           // kB

enum Event : uint16_t { Started = 1, Switched, Overheated, SwitchedOff };
constexpr double Hot = 75;
constexpr double Cool = 60;
constexpr uint8_t WarmUp = 20; // tenths of a second
uint8_t warmingFor = 0;

void transmit(Arguments arguments) {
	const uint8_t wanted = byteAt(arguments, 0);
	if (wanted > 1) {
		return refuse(OutOfRange);
	}
	Bench bench;
	const bool isBusy = bench->transmits || bench->warmsUp;
	if (isBusy == (wanted == 1)) {
		return refuse(AlreadySo);
	}
	if (wanted == 0) {
		bench->transmits = bench->warmsUp = false;
		return;
	}
	if (!bench->isPowered(XbtLine)) {
		return refuse(NoPower);
	}
	if (bench->isSafe) {
		return refuse(InSafe);
	}
	if (bench->amplifier > Cool) {
		return refuse(TooHot);
	}
	bench->warmsUp = true;
	warmingFor = 0;
	continueFor(WarmUp / 10, false);
}

void setPower(Arguments arguments) {
	const int16_t wanted = halfwordAt(arguments, 0);
	if (wanted < 500 || wanted > 4000) {
		return refuse(OutOfRange);
	}
	Bench()->radiated = wanted / 1000.0;
}

void setRate(Arguments arguments) {
	const int16_t wanted = halfwordAt(arguments, 0);
	if (wanted < 100 || wanted > 3000) {
		return refuse(OutOfRange);
	}
	Bench()->rate = wanted / 10.0;
}
} // namespace

void appStart() {
	raiseEvent(Severity::Informative, Started, "X-band transmitter ready");
}

void appTick() {
	World w;
	const char* stopped = nullptr;
	{
		Bench bench;
		if (bench->transmits || bench->warmsUp) {
			stopped = !bench->isPowered(XbtLine) ? "Transmitter lost its power" : bench->isSafe ? "Transmitter off in SAFE" : nullptr;
			if (bench->amplifier > Hot) {
				stopped = "Amplifier too hot, transmitter off";
			}
		}
		if (stopped != nullptr) {
			bench->transmits = bench->warmsUp = false;
		} else if (bench->warmsUp && ++warmingFor >= WarmUp) {
			bench->warmsUp = false;
			bench->transmits = true;
		}
		w = *bench;
	}
	const uint8_t before = state.getValue();
	state.setValue(!w.isPowered(XbtLine) ? Off : w.transmits ? On : w.warmsUp ? WarmingUp : Standby);
	radiated.setValue(w.transmits ? scaled<uint16_t>(w.radiated, 1000) : 0);
	rate.setValue(scaled<uint16_t>(w.rate, 10));
	temperature.setValue(scaled<int16_t>(w.amplifier, 100));
	sent.setValue(scaled<uint32_t>(w.sent, 1000));
	if (stopped != nullptr) {
		const bool isHot = w.amplifier > Hot;
		raiseEvent(isHot ? Severity::High : Severity::Medium, isHot ? Overheated : SwitchedOff, stopped);
	} else if ((before == On) != w.transmits) {
		raiseEvent(Severity::Informative, Switched, w.transmits ? "Transmitter on" : "Transmitter off");
	}
}

std::vector<Shown> appReport() {
	return {{"XBT", state, 1}, {"RF_POWER", radiated, 0.001}, {"RATE", rate, 0.1}, {"PA_TEMP", temperature, 0.01}, {"SENT", sent, 0.001}};
}

std::vector<Function> appFunctions() {
	return {{1, transmit}, {2, setPower}, {3, setRate}};
}

PUS_APP(pus_xband, "PUS_XBAND")
