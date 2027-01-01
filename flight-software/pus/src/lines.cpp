// Power distribution: a switch for each unit that draws much. A line that draws
// too much is cut, and all are cut before the battery is empty.
#include "app.hpp"

namespace {
Parameter<uint8_t> xbtLine(1);
Parameter<uint16_t> xbtCurrent(0); // mA
Parameter<uint8_t> wheelLine(1);
Parameter<uint16_t> wheelCurrent(0);
Parameter<uint8_t> cameraLine(1);
Parameter<uint16_t> cameraCurrent(0);

enum Event : uint16_t { Started = 1, Switched, LineTripped, LoadsShed };
const char* const Names[LineCount] = {"X-band transmitter", "Reaction wheels", "Camera"};
constexpr double Most[LineCount] = {3.0, 3.0, 1.5}; // A
constexpr double Enough = 20;                       // percent
constexpr uint8_t Patience = 3;                     // tenths of a second
uint8_t tooMuch[LineCount] = {};
Watch empty;

void setLine(Arguments arguments) {
	const uint8_t line = byteAt(arguments, 0);
	const uint8_t wanted = byteAt(arguments, 1);
	if (line >= LineCount || wanted > 1) {
		return refuse(OutOfRange);
	}
	{
		Bench bench;
		if (wanted == 1 && bench->charge < Enough) {
			return refuse(BatteryLow);
		}
		const LineState state = wanted == 1 ? LineState::On : LineState::Off;
		if (bench->line[line] == state) {
			return refuse(AlreadySo);
		}
		bench->line[line] = state;
	}
	raiseEvent(Severity::Informative, Switched, std::string(Names[line]) + (wanted == 1 ? " powered" : " not powered"));
}
} // namespace

void appStart() {
	raiseEvent(Severity::Informative, Started, "Power distribution started");
}

void appTick() {
	World w;
	bool trips[LineCount] = {};
	bool sheds = false;
	{
		Bench bench;
		for (int i = 0; i < LineCount; i++) {
			tooMuch[i] = bench->lineCurrent[i] > Most[i] ? tooMuch[i] + 1 : 0;
			trips[i] = tooMuch[i] >= Patience;
			if (trips[i]) {
				tooMuch[i] = 0;
				bench->line[i] = LineState::Tripped;
			}
		}
		sheds = empty.begins(bench->charge < Enough, bench->charge > 40);
		for (LineState& line : bench->line) {
			line = sheds ? LineState::Off : line;
		}
		w = *bench;
	}
	for (int i = 0; i < LineCount; i++) {
		if (trips[i]) {
			raiseEvent(Severity::High, LineTripped, std::string(Names[i]) + " drew too much, line cut");
		}
	}
	if (sheds) {
		raiseEvent(Severity::High, LoadsShed, "Loads cut to save the battery");
	}
	xbtLine.setValue(static_cast<uint8_t>(w.line[XbtLine]));
	wheelLine.setValue(static_cast<uint8_t>(w.line[WheelLine]));
	cameraLine.setValue(static_cast<uint8_t>(w.line[CameraLine]));
	xbtCurrent.setValue(scaled<uint16_t>(w.lineCurrent[XbtLine], 1000));
	wheelCurrent.setValue(scaled<uint16_t>(w.lineCurrent[WheelLine], 1000));
	cameraCurrent.setValue(scaled<uint16_t>(w.lineCurrent[CameraLine], 1000));
}

std::vector<Shown> appReport() {
	return {{"XBT_LINE", xbtLine, 1},     {"XBT_I", xbtCurrent, 0.001}, {"WHEEL_LINE", wheelLine, 1},
	        {"WHEEL_I", wheelCurrent, 0.001}, {"CAM_LINE", cameraLine, 1},  {"CAM_I", cameraCurrent, 0.001}};
}

std::vector<Function> appFunctions() {
	return {{1, setLine}};
}

PUS_APP(pus_lines, "PUS_LINES")
