// The PUS layer of an app: takes commands apart, reports what becomes of them,
// and sends telemetry. The services themselves are AcubeSAT's.
#include "app.hpp"
#include <chrono>
#include <iomanip>
#include <optional>
#include <sstream>
#include "Helpers/TimeGetter.hpp"
#include "MessageParser.hpp"

namespace {
PusHost host = {};
bool hasFailed = false;
bool damagesNext = false;
// Why the function that was just called refuses. 0 if it does not.
uint16_t refusal = 0;
uint64_t lastTick = 0;

// A function that takes longer.
struct Running {
	Message request;
	uint8_t step = 0;
	uint8_t steps = 0;
	bool fails = false;
	uint64_t due = 0;
};
std::optional<Running> running;
std::optional<Running> wanted;

constexpr uint64_t TicksPerSecond = 10;

// Tenths of a second since the epoch of the library, 2020.
uint64_t now() {
	using namespace std::chrono;
	const auto sinceUnix = duration_cast<milliseconds>(system_clock::now().time_since_epoch()).count();
	return static_cast<uint64_t>(sinceUnix / 100) - Time::EpochSecondsFromUnix * TicksPerSecond;
}

bool isOffered(const Message& request) {
	switch (request.serviceType) {
		case HousekeepingService::ServiceType: {
			const auto type = request.messageType;
			return type == 1 || type == 3 || type == 5 || type == 6 || type == 9 || type == 27 || type == 29 ||
			       type == 31 || type == 33;
		}
		case EventReportService::ServiceType:
			return request.messageType >= 5 && request.messageType <= 7;
		case FunctionManagementService::ServiceType:
			return request.messageType == 1;
		case TestService::ServiceType:
			return request.messageType == 1 || request.messageType == 3;
		default:
			return false;
	}
}

// The values as they are sent, for the log.
std::string values() {
	std::ostringstream line;
	line << std::fixed << std::setprecision(3);
	for (const Shown& shown : appReport()) {
		line << ' ' << shown.name << '=' << shown.parameter.getValueAsDouble() * shown.scale;
	}
	return line.str();
}

void start(const PusHost* given) {
	host = *given;
	lastTick = now();
	appStart();
}

void receive(const uint8_t* packet, size_t length) {
	Message request = MessageParser::parse(etl::span<const uint8_t>(packet, length));
	if (request.packetType != Message::TC || request.serviceType == 0) {
		logLine("a packet that is no command was dropped");
		return;
	}
	auto& reports = Services.requestVerification;
	if (request.applicationId != ApplicationId || !isOffered(request)) {
		ErrorHandler::reportError(request, ErrorHandler::UnacceptableMessage);
		return;
	}
	reports.successAcceptanceVerification(request);
	hasFailed = false;
	refusal = 0;
	wanted.reset();
	MessageParser::execute(request);
	if (refusal != 0) {
		ErrorHandler::reportError(request, static_cast<ErrorHandler::ExecutionStartErrorType>(refusal));
	}
	if (hasFailed) {
		return; // The library has reported it.
	}
	reports.successStartExecutionVerification(request);
	if (wanted) {
		running = wanted;
		running->request = request;
		running->due = now() + TicksPerSecond;
	} else {
		reports.successCompletionExecutionVerification(request);
	}
}

void goOn() {
	if (!running || now() < running->due) {
		return;
	}
	auto& reports = Services.requestVerification;
	running->step++;
	running->due += TicksPerSecond;
	reports.successProgressExecutionVerification(running->request, running->step);
	if (running->step < running->steps) {
		return;
	}
	if (running->fails) {
		reports.failCompletionExecutionVerification(running->request,
		                                            static_cast<ErrorHandler::ExecutionCompletionErrorType>(GaveUp));
	} else {
		reports.successCompletionExecutionVerification(running->request);
	}
	running.reset();
}

void tick() {
	const uint64_t current = now();
	// Every tenth of a second is looked at once, also if this comes late.
	lastTick = std::max(lastTick, current > 20 ? current - 20 : 0);
	while (lastTick < current) {
		lastTick++;
		const Time::DefaultCUC at(std::chrono::duration<uint32_t, Time::DefaultCUC::Ratio>(static_cast<uint32_t>(lastTick)));
		appTick();
		Services.housekeeping.reportPendingStructures(at, at, Time::DefaultCUC(0));
	}
	goOn();
}
} // namespace

const PusApp* describeApp(const char* name) {
	static const PusApp app = {name, ApplicationId, start, receive, tick};
	return &app;
}

// ---- what the app asks for

void logLine(const std::string& line) {
	if (host.log != nullptr) {
		host.log(host.context, line.c_str());
	}
}

void raiseEvent(Severity severity, uint16_t id, const std::string& text) {
	const auto event = static_cast<EventReportService::Event>(id);
	const String<ECSSEventDataAuxiliaryMaxSize> data(text.substr(0, ECSSEventDataAuxiliaryMaxSize).c_str());
	auto& events = Services.eventReport;
	logLine("EVENT " + std::to_string(id) + " " + text);
	switch (severity) {
		case Severity::Informative: return events.informativeEventReport(event, data);
		case Severity::Low: return events.lowSeverityAnomalyReport(event, data);
		case Severity::Medium: return events.mediumSeverityAnomalyReport(event, data);
		case Severity::High: return events.highSeverityAnomalyReport(event, data);
	}
}

void refuse(uint16_t code) {
	refusal = code;
}

void continueFor(uint8_t steps, bool fails) {
	if (running) {
		return refuse(Busy);
	}
	wanted.emplace();
	wanted->steps = steps;
	wanted->fails = fails;
}

void damageNext() {
	damagesNext = true;
}

// ---- what the library asks for

void ParameterService::initializeParameterMap() {
	uint16_t number = 0;
	for (const Shown& shown : appReport()) {
		parameters.insert({number++, std::ref(shown.parameter)});
	}
}

void HousekeepingService::initializeHousekeepingStructures() {
	HousekeepingStructure structure;
	structure.structureId = 1;
	structure.periodicGenerationActionStatus = true;
	structure.collectionInterval = 1000;
	for (uint16_t number = 0; number < appReport().size(); number++) {
		structure.simplyCommutatedParameterIds.push_back(number);
	}
	housekeepingStructures.insert({structure.structureId, structure});
}

void FunctionManagementService::initializeFunctionMap() {
	for (const Function& function : appFunctions()) {
		const char name[] = {static_cast<char>(function.number), 0};
		include(String<ECSSFunctionNameLength>(name), function.carryOut);
	}
}

void Service::releaseMessage(Message& message) {
	auto packet = MessageParser::compose(message);
	if (message.serviceType == HousekeepingService::ServiceType &&
	    message.messageType == HousekeepingService::HousekeepingParametersReport) {
		if (damagesNext) {
			damagesNext = false;
			packet[packet.size() - 3] ^= 0x10;
			logLine("HK " + std::to_string(message.packetSequenceCount) + " is damaged");
		} else {
			logLine("HK " + std::to_string(message.packetSequenceCount) + values());
		}
	}
	if (host.send != nullptr) {
		host.send(host.context, reinterpret_cast<const uint8_t*>(packet.data()), packet.size());
	}
}

void Service::platformSpecificHandleMessage(Message&) {}

UTCTimestamp TimeGetter::getCurrentTimeUTC() {
	return getCurrentTimeDefaultCUC().toUTCtimestamp();
}

Time::DefaultCUC TimeGetter::getCurrentTimeDefaultCUC() {
	return Time::DefaultCUC(std::chrono::duration<uint32_t, Time::DefaultCUC::Ratio>(static_cast<uint32_t>(now())));
}

template <typename ErrorType>
void ErrorHandler::logError(const Message& message, ErrorType errorType) {
	hasFailed = true;
	logLine("TC " + std::to_string(message.packetSequenceCount) + " failed, code " + std::to_string(errorType));
}

template <typename ErrorType>
void ErrorHandler::logError(ErrorType errorType) {
	logLine("internal error " + std::to_string(errorType));
}

template void ErrorHandler::logError(const Message&, ErrorHandler::AcceptanceErrorType);
template void ErrorHandler::logError(const Message&, ErrorHandler::ExecutionStartErrorType);
template void ErrorHandler::logError(const Message&, ErrorHandler::ExecutionProgressErrorType);
template void ErrorHandler::logError(const Message&, ErrorHandler::ExecutionCompletionErrorType);
template void ErrorHandler::logError(const Message&, ErrorHandler::RoutingErrorType);
template void ErrorHandler::logError(ErrorHandler::InternalErrorType);
