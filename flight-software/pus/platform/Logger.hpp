// Takes the place of AcubeSAT's logger, which is not public. Errors go to the
// log of the app; other messages go nowhere.
#pragma once
#include <sstream>
#include <string>
#include "etl/String.hpp"
#include "etl/to_string.h"
#include "Logger_Definitions.hpp"

void logLine(const std::string& line);

class LogEntry {
	std::ostringstream text;

public:
	~LogEntry() { logLine(text.str()); }
	template <typename T>
	LogEntry& operator<<(const T& value) {
		text << value;
		return *this;
	}
};

struct NoEntry {
	template <typename T>
	NoEntry& operator<<(const T&) { return *this; }
};

template <typename T>
void convertValueToString(String<LOGGER_MAX_MESSAGE_SIZE>& message, T value);

#define LOG_ERROR LogEntry()
#define LOG_DEBUG NoEntry()
