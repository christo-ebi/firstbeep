#!/usr/bin/env python3
"""Shows what the F´ target really sends, without FirstBeep."""
import socket
import struct
import sys
import time

link = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
link.bind(("127.0.0.1", 2245))
link.settimeout(0.3)
count = 0


def command(opcode, data=b""):
    global count
    body = struct.pack(">HI", 0, opcode) + data
    link.sendto(struct.pack(">HHH", 0x1000, 0xC000 | count, len(body) - 1) + body, ("127.0.0.1", 1245))
    count += 1


def listen(seconds):
    end = time.time() + seconds
    while time.time() < end:
        try:
            datagram = link.recv(65535)
        except TimeoutError:
            continue
        sizes = []
        while len(datagram) >= 6:
            size = 7 + struct.unpack(">H", datagram[4:6])[0]
            packet, datagram = datagram[:size], datagram[size:]
            apid = struct.unpack(">H", packet[:2])[0] & 0x7FF
            sizes.append((hex(apid), len(packet)))
            if apid != 0x7FF:
                print(hex(apid), packet.hex())
        print("datagram", sizes, "left", len(datagram))


listen(float(sys.argv[1]) if len(sys.argv) > 1 else 1.5)
command(0x10003000, struct.pack(">i", 1))
command(0x10003001, struct.pack(">f", 9.0))
command(0x10003002, struct.pack(">H", 5) + b"hello")
command(0x10003003, b"\xff" + struct.pack(">h", -2))
command(0x12345678)
listen(1.5)
