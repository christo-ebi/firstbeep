# Interfaces

Where telemetry comes in and commands go out. What works today, and the plan for UART, CAN, and several
interfaces at once.

## Today

One UDP link. The recorder listens on one port, on all networks of the computer, and takes datagrams only from
the address of the spacecraft. The mission file says which:

```kdl
link "udp" ip="192.168.1.10" tm-port=1235 tc-port=1234
```

The **Interfaces** page shows what is really in use, not what the mission file says: the recorder reports its
settings, and the server adds the networks of the computer and which one leads to the spacecraft. If the mission
file has changed since the recorder started, the page says so.

Everything from there on is a list already: `Notice::Welcome.links` from the recorder, `ToScreen::Interfaces` to
the screens (`link/src/interface.rs`), and the page, which has a section for each kind.

## The plan

Several links, of several kinds, at the same time:

```kdl
link "udp"  name="Umbilical" ip="192.168.1.10" tm-port=1235 tc-port=1234
link "udp"  name="EGSE"      ip="10.0.0.5"     tm-port=1236 tc-port=1237 on="eth1"
link "uart" name="EPS debug" device="/dev/serial/by-id/usb-FTDI-1" baud=115200 framing="kiss"
link "can"  name="Bus A"     device="can0"

subsystem "EPS" via="Bus A" { … }
```

| Question | Answer |
|---|---|
| Who listens? | The recorder. Each link has a thread and a queue of its own, so that a slow or broken one holds up no other. One thread still stores everything, so the order stays clear |
| Where did a packet come from? | Each record gets the number of its link. Older recordings have only the first |
| Where does a command go? | To the link that its subsystem names with `via`, or else to the first one. Never to two |
| The same packet on two links? | It is shown once and the other is listed as "received again", as for doubled datagrams today |
| A cable is pulled out? | Only that link is "Gone". It is opened again by itself, and the recording notes the gap |
| Only one network? | `on="eth1"` listens there and nowhere else |
| What is held during a restart? | For UDP, the system goes on holding each port. It cannot do that for UART and CAN, so there the gap is noted |

### What each kind needs

| | UDP | UART | CAN |
|---|---|---|---|
| Opened as | Address and port | `/dev/serial/by-id/…`, which stays the same after plugging in again | SocketCAN, such as `can0` |
| Where a packet ends | The datagram | Needs framing: KISS, SLIP or COBS | Needs a protocol that puts frames of 8 bytes together: CSP, ISO-TP or your own |
| Shown on the page | Networks, addresses, ports | Device, speed, framing, framing errors | Device, bit rate, bus load, error state |
| Rights on Linux | None | Group `dialout` | The bit rate is set once by an administrator |
| Tried without hardware with | `firstbeep-sim` | A pair of pseudo terminals | `vcan0` |

### Steps

Each ends with everything working and checked.

1. **Several UDP links.** Names, `via`, the link number in each record, and counts for each link. This is the
   step that changes the recording and the recorder, so it comes first and alone.
2. **UART,** with the first framing.
3. **CAN,** with the first protocol.
4. **Filters by link** on the Packets and Traffic pages.

### To decide before step 2 and 3

- Which framing do the subsystems use on UART?
- Which protocol runs on CAN, and are packets CCSDS there as well?
- Does a subsystem answer on the same link that a command came from?
