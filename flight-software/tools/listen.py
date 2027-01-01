#!/usr/bin/env python3
"""Shows what a target really sends, without FirstBeep: starts the telemetry of
cFS, sends a no-op and a function that does not exist, and prints packets."""
import socket
import sys
import time

TM = ("127.0.0.1", 2234)
TC = ("127.0.0.1", 1234)


def command(mid, function, data=b""):
    packet = bytearray(mid.to_bytes(2, "big") + b"\xC0\0" + (len(data) + 1).to_bytes(2, "big") + bytes([function, 0]) + data)
    check = 0xFF
    for byte in packet:
        check ^= byte
    packet[7] = check
    link.sendto(packet, TC)
    print("sent", packet.hex(" "))


link = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
link.bind(TM)
link.settimeout(0.5)
command(0x1880, 6, b"127.0.0.1".ljust(16, b"\0"))
time.sleep(0.3)
command(0x1882, 0)
command(0x1882, 9)
end = time.time() + float(sys.argv[1] if len(sys.argv) > 1 else 3)
while time.time() < end:
    try:
        packet = link.recv(65535)
        print(len(packet), packet.hex())
    except TimeoutError:
        pass
