# SAFE mode and the way back. Changing the mode is critical, so a person has to agree.

def test_safe_mode():
    "OBC-REQ-0040: SAFE lowers the load, and NOMINAL comes back"
    send("OBC.SET_MODE", mode="SAFE", critical=True)
    event("Mode is SAFE")
    expect("OBC.LOAD", below=20)
    send("OBC.SET_MODE", mode="NOMINAL", critical=True)
    expect("OBC.LOAD", above=20)

def test_empty_battery():
    "Fault: an empty battery cuts the loads and brings SAFE, and a person brings all back"
    send("COM.TRANSMIT", state="ON")
    send("SIM.SET_BATTERY", charge=12)
    event("Mode is SAFE", subsystem="OBC")
    expect("OBC.MODE", equals="SAFE")
    expect("EPS.XBT_LINE", equals="OFF")
    expect("COM.XBT", equals="OFF")
    send("OBC.SET_MODE", mode="NOMINAL", critical=True, refused=True)
    send("SIM.SET_BATTERY", charge=80)
    send("OBC.SET_MODE", mode="NOMINAL", critical=True)
    for line in ["XBT", "WHEELS", "CAMERA"]:
        send("EPS.SET_LINE", line=line, state="ON")
    expect("COM.XBT", equals="STANDBY")

def test_safe_stops_transmitter():
    "OBC-REQ-0042: SAFE switches the transmitter off and keeps it off"
    send("COM.TRANSMIT", state="ON")
    expect("COM.XBT", equals="ON")
    send("OBC.SET_MODE", mode="SAFE", critical=True)
    event("Transmitter off in SAFE", subsystem="COM")
    send("COM.TRANSMIT", state="ON", refused=True)

def after():
    send("SIM.SET_BATTERY", charge=80)
    if tm("OBC.MODE") == "SAFE":
        send("OBC.SET_MODE", mode="NOMINAL", critical=True)
    for state, line in [("XBT_LINE", "XBT"), ("WHEEL_LINE", "WHEELS"), ("CAM_LINE", "CAMERA")]:
        if tm("EPS." + state) != "ON":
            send("EPS.SET_LINE", line=line, state="ON")
    if tm("COM.XBT") == "ON":
        send("COM.TRANSMIT", state="OFF")
