// What an app shares with the PUS layer around it.
#pragma once
#include <string>
#include <vector>
#include "Helpers/Parameter.hpp"
#include "ServicePool.hpp"
#include "pus_app.h"
#include "world.hpp"

using Severity = EventReportService::EventReportSeverity;
using Arguments = String<ECSSFunctionMaxArgLength>;

// ---- what each app provides

// A value of the housekeeping report. For the log it is multiplied by `scale`,
// so that the log can be compared with what the ground shows.
struct Shown {
	const char* name;
	ParameterBase& parameter;
	double scale;
};
// The housekeeping report, in the order in which it is sent.
std::vector<Shown> appReport();

struct Function {
	uint8_t number;
	void (*carryOut)(Arguments);
};
std::vector<Function> appFunctions();

// Changes the values of the app. Called ten times a second.
void appTick();
// Called once, before anything else.
void appStart();

// ---- what the PUS layer offers to it

void logLine(const std::string& line);
void raiseEvent(Severity severity, uint16_t id, const std::string& text);
// Refuses the function that is being carried out.
void refuse(uint16_t code);
// Lets the function go on for some steps, one a second. Reports each of them.
void continueFor(uint8_t steps, bool fails);
// One bit of the next housekeeping report will be wrong.
void damageNext();

inline uint8_t byteAt(const Arguments& arguments, size_t at) {
	return static_cast<uint8_t>(arguments[at]);
}
inline int16_t halfwordAt(const Arguments& arguments, size_t at) {
	return static_cast<int16_t>((byteAt(arguments, at) << 8U) | byteAt(arguments, at + 1));
}

// Reasons to refuse or fail, beside those of the library.
enum Reason : uint16_t {
	Busy = 101,
	OutOfRange,
	AlreadySo,
	GaveUp,
	NoPower,
	InSafe,
	TooHot,
	TurnsTooFast,
	WheelsInUse,
	StoreFull,
	NotPointing,
	BatteryLow,
};

// A number as it is sent: rounded, in the unit of the last digit.
template <typename Number>
Number scaled(double value, double digits) {
	return static_cast<Number>(std::lround(value * digits));
}

// Says when something begins, and not again before it was over.
class Watch {
public:
	bool begins(bool isSo, bool isOver) {
		const bool isNew = isSo && !was;
		was = isSo || (was && !isOver);
		return isNew;
	}

	bool isSo() const { return was; }

private:
	bool was = false;
};

// The function that the flight software finds an app by.
const PusApp* describeApp(const char* name);
#define PUS_APP(function, name) \
	extern "C" __attribute__((visibility("default"))) const PusApp* function(void) { return describeApp(name); }
