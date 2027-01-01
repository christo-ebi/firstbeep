// Mass memory: holds images until the X-band transmitter has sent them.
#include "app.hpp"

namespace {
Parameter<uint16_t> stored(0); // tenths of a MB
Parameter<uint16_t> used(0);   // tenths of a percent

enum Event : uint16_t { Started = 1, Deleted, NearlyFull, Empty };
Watch nearlyFull;
Watch hasData;

void deleteAll(Arguments) {
	{
		Bench bench;
		if (bench->transmits) {
			return refuse(Busy);
		}
		bench->stored = 0;
	}
	raiseEvent(Severity::Informative, Deleted, "Memory emptied");
}
} // namespace

void appStart() {
	raiseEvent(Severity::Informative, Started, "Mass memory started");
}

void appTick() {
	const World w = *Bench();
	stored.setValue(scaled<uint16_t>(w.stored, 10));
	used.setValue(scaled<uint16_t>(w.stored / StoreSize * 100, 10));
	if (nearlyFull.begins(w.stored > 0.9 * StoreSize, w.stored < 0.8 * StoreSize)) {
		raiseEvent(Severity::Medium, NearlyFull, "Memory is nearly full");
	}
	if (hasData.begins(w.stored <= 0 && w.transmits, w.stored > 0)) {
		raiseEvent(Severity::Informative, Empty, "Everything has been sent");
	}
}

std::vector<Shown> appReport() {
	return {{"STORED", stored, 0.1}, {"STORE_USED", used, 0.1}};
}

std::vector<Function> appFunctions() {
	return {{1, deleteAll}};
}

PUS_APP(pus_store, "PUS_STORE")
