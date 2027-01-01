// All PUS apps in one program, on ports of its choice and without any flight
// software. Several can run side by side, so scripts can be tried quickly.
#include <arpa/inet.h>
#include <cstdio>
#include <cstdlib>
#include <sys/socket.h>
#include <unistd.h>
#include "pus_app.h"

namespace {
int channel = -1;
sockaddr_in ground = {};

void send(void*, const uint8_t* packet, size_t length) {
	(void)sendto(channel, packet, length, 0, reinterpret_cast<const sockaddr*>(&ground), sizeof ground);
}

void log(void* app, const char* line) {
	(void)std::printf("%s: %s\n", static_cast<const PusApp*>(app)->name, line);
}

sockaddr_in local(const char* port) {
	sockaddr_in address = {};
	address.sin_family = AF_INET;
	address.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
	address.sin_port = htons(static_cast<uint16_t>(std::atoi(port)));
	return address;
}
} // namespace

int main(int count, char* words[]) {
	if (count != 3) {
		(void)std::fprintf(stderr, "Usage: pus_alone <telemetry port> <command port>\n");
		return 2;
	}
	ground = local(words[1]);
	const sockaddr_in own = local(words[2]);
	channel = socket(AF_INET, SOCK_DGRAM, 0);
	const timeval patience = {0, 50'000};
	(void)setsockopt(channel, SOL_SOCKET, SO_RCVTIMEO, &patience, sizeof patience);
	if (bind(channel, reinterpret_cast<const sockaddr*>(&own), sizeof own) != 0) {
		std::perror("pus_alone");
		return 1;
	}
	const PusApp* const apps[] = {pus_obc(),     pus_eps(),   pus_xband(),    pus_wheels(), pus_thermal(), pus_camera(),
	                              pus_battery(), pus_sband(), pus_attitude(), pus_store(),  pus_lines(),   pus_checkout()};
	for (const PusApp* app : apps) {
		const PusHost host = {const_cast<PusApp*>(app), send, log};
		app->start(&host);
	}
	uint8_t packet[2048];
	while (true) {
		const ssize_t length = recv(channel, packet, sizeof packet, 0);
		const uint16_t apid = length < 6 ? 0 : static_cast<uint16_t>((packet[0] & 7U) << 8U | packet[1]);
		for (const PusApp* app : apps) {
			if (app->apid == apid) {
				app->receive(packet, static_cast<size_t>(length));
			}
			app->tick();
		}
	}
}
