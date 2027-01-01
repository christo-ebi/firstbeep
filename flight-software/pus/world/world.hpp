// The simulated hardware and its surroundings: power lines, battery, sun,
// temperatures, wheels and data. All apps share it, as real units share the
// wires between them. That is how a wheel that spins up shows on the bus.
//
// It is made for a test bench: the battery is small and things warm up fast, so
// that everything can be seen within seconds or minutes.
#pragma once
#include <cstdint>
#include <mutex>

enum Line : uint8_t { XbtLine, WheelLine, CameraLine, LineCount };
enum class LineState : uint8_t { Off, On, Tripped };
enum class Sun : uint8_t { Orbit, Light, Eclipse };
enum class Pointing : uint8_t { Idle, Detumble, SunPointing, Nadir };
// What can be broken on purpose. The numbers are those of the ground.
enum Fault : uint8_t { XbtShort = 1, HotAmplifier, WheelFriction, HeaterStuck, ArrayLost, SignalLost, CameraBroken, FaultCount };

struct World {
	// Power. Currents in A, charge in percent.
	LineState line[LineCount] = {LineState::On, LineState::On, LineState::On};
	double lineCurrent[LineCount] = {};
	bool heater = false;
	bool thermostat = false;
	double setpoint = 15;
	double busCurrent = 1.25;
	double busVoltage = 28.0;
	double charge = 80;
	double arrayCurrent = 0;
	double batteryCurrent = 0;

	// Surroundings
	Sun sun = Sun::Orbit;
	bool isLit = true;
	double orbit = 0; // 0 to 1. The last part is in the shadow.

	// Temperatures, °C
	double battery = 19.5;
	double amplifier = 25;
	double wheels = 24;
	double panel = 40;
	double board = 31;

	// Radio
	bool warmsUp = false;
	bool transmits = false;
	double radiated = 2.0; // W
	double rate = 100; // Mbit/s
	double sent = 0; // MB
	double lowRatePower = 27; // dBm, S-band
	double received = -71; // dBm

	// Attitude
	bool wheelsOn = true;
	double wheel[3] = {}; // rpm
	double wheelTarget[3] = {};
	Pointing pointing = Pointing::Idle;
	double turning = 0.05; // °/s
	double error = 12; // °

	// Payload and data
	bool takesImage = false;
	double stored = 120; // MB

	bool isSafe = false;
	uint32_t faults = 0;

	bool has(Fault fault) const { return (faults & (1U << fault)) != 0; }
	bool isPowered(Line of) const { return line[of] == LineState::On; }
};

// Holds the world for a moment. Nobody else changes it meanwhile.
class Bench {
public:
	// Lets time pass first, if a tenth of a second is over. Whoever comes first
	// does it, so it does not matter which apps there are.
	__attribute__((visibility("default"))) Bench();
	World* operator->() { return world; }
	World& operator*() { return *world; }

private:
	std::unique_lock<std::mutex> lock;
	World* world;
};

constexpr double StoreSize = 1000; // MB
