#!/usr/bin/env python3
"""Loads two PUS apps into one program, and checks by hand-made packets that
they answer as the standard says and share nothing. Needs no flight software."""
import ctypes
import sys
import time

SEND = ctypes.CFUNCTYPE(None, ctypes.c_void_p, ctypes.POINTER(ctypes.c_uint8), ctypes.c_size_t)
LOG = ctypes.CFUNCTYPE(None, ctypes.c_void_p, ctypes.c_char_p)


class Host(ctypes.Structure):
    _fields_ = [("context", ctypes.c_void_p), ("send", SEND), ("log", LOG)]


class App(ctypes.Structure):
    _fields_ = [
        ("name", ctypes.c_char_p),
        ("apid", ctypes.c_uint16),
        ("start", ctypes.CFUNCTYPE(None, ctypes.POINTER(Host))),
        ("receive", ctypes.CFUNCTYPE(None, ctypes.c_char_p, ctypes.c_size_t)),
        ("tick", ctypes.CFUNCTYPE(None)),
    ]


def crc(data):
    value = 0xFFFF
    for byte in data:
        value ^= byte << 8
        for _ in range(8):
            value = (value << 1 ^ 0x1021 if value & 0x8000 else value << 1) & 0xFFFF
    return value


class Ground:
    def __init__(self, folder, name):
        library = ctypes.CDLL(f"{folder}/libpus_{name}.so")
        describe = getattr(library, f"pus_{name}")
        describe.restype = ctypes.POINTER(App)
        self.app = describe().contents
        self.packets, self.log, self.count = [], [], 0
        self.host = Host(None, SEND(lambda _, p, n: self.packets.append(bytes(p[:n]))),
                         LOG(lambda _, line: self.log.append(line.decode())))
        self.app.start(ctypes.byref(self.host))

    def command(self, service, subtype, data=b"", ack=0xF):
        """Sends a command, and returns the types of all packets that follow."""
        body = bytes([0x20 | ack, service, subtype, 0, 1]) + data
        packet = (0x1800 | self.app.apid).to_bytes(2, "big") + (0xC000 | self.count).to_bytes(2, "big")
        packet += (len(body) + 1).to_bytes(2, "big") + body
        self.count += 1
        del self.packets[:]
        self.app.receive(packet + crc(packet).to_bytes(2, "big"), len(packet) + 2)
        return self.types()

    def types(self):
        return [(p[7], p[8]) for p in self.packets]

    def run(self, seconds):
        end = time.time() + seconds
        while time.time() < end:
            self.app.tick()
            time.sleep(0.02)


def check(name, found, expected):
    print("ok  " if found == expected else "BAD ", name, "" if found == expected else f"{found}, not {expected}")
    return found == expected


eps, obc = (Ground(sys.argv[1], name) for name in ("eps", "obc"))
done = [(1, 1), (1, 3), (1, 7)]
results = [
    check("each app has its own number", (eps.app.apid, obc.app.apid), (0x101, 0x100)),
    check("each sends its own start event", (eps.packets[0][:2], obc.packets[0][:2]), (b"\x09\x01", b"\x09\x00")),
    check("ping", eps.command(17, 1), [(1, 1), (17, 2), (1, 3), (1, 7)]),
    check("ping without reports", eps.command(17, 1, ack=0), [(17, 2)]),
    check("the other app has heard nothing", len(obc.packets), 1),
    # Its event follows with the next tenth of a second.
    check("heater on", eps.command(8, 1, b"\x01\x01"), [(1, 1), (1, 3), (1, 7)]),
    check("heater on again is refused", eps.command(8, 1, b"\x01\x01"), [(1, 1), (1, 4)]),
    check("with its reason", eps.packets[-1][21:23], (103).to_bytes(2, "big")),
    check("unknown function", eps.command(8, 1, b"\x09"), [(1, 1), (1, 4)]),
    check("unknown service", eps.command(6, 5), [(1, 2)]),
    check("one report now", eps.command(3, 27, b"\x01\x01"), [(1, 1), (3, 25), (1, 3), (1, 7)]),
    check("unknown report", eps.command(3, 27, b"\x01\x09"), [(1, 1), (1, 4)]),
    check("self-test starts", obc.command(8, 1, b"\x02\x02\x01"), [(1, 1), (1, 3)]),
]
del obc.packets[:]
obc.run(2.5)
found = [t for t in obc.types() if t != (3, 25)]
results.append(check("goes on and fails as asked", found, [(1, 5), (1, 5), (1, 8)]))
results.append(check("housekeeping each second", obc.types().count((3, 25)) in (2, 3), True))
results.append(check("all checksums are right", all(crc(p) == 0 for p in eps.packets + obc.packets), True))
eps.command(8, 1, b"\x03")
eps.command(3, 27, b"\x01\x01")
wrong = [(p[7], p[8]) for p in eps.packets if crc(p) != 0]
results.append(check("one report is damaged when asked", wrong, [(3, 25)]))
sys.exit(0 if all(results) else 1)
