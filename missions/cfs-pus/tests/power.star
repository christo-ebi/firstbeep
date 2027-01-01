# Who draws how much, and what protects the power bus.

def quiet():
    "Everything that draws much is off"
    if tm("SIM.FAULTS") > 0:
        send("SIM.REPAIR_ALL")
    if tm("ADC.ATT_MODE") != "IDLE":
        send("ADC.SET_MODE", mode="IDLE")
    if tm("COM.XBT") == "ON":
        send("COM.TRANSMIT", state="OFF")
    for state, line in [("XBT_LINE", "XBT"), ("WHEEL_LINE", "WHEELS"), ("CAM_LINE", "CAMERA")]:
        if tm("EPS." + state) != "ON":
            send("EPS.SET_LINE", line=line, state="ON")
    if abs(tm("ADC.WHEEL1")) > 5:
        send("ADC.SPIN", speed=0)
        expect("ADC.WHEEL1", above=-5, below=5, within=30)

def test_xband_draws_power():
    "EPS-REQ-0201: the X-band transmitter draws power while it sends"
    quiet()
    before = tm("EPS.BUS_I")
    send("COM.TRANSMIT", state="ON")
    expect("COM.XBT", equals="ON")
    expect("EPS.BUS_I", above=before + 0.9)
    expect("EPS.XBT_I", above=1.0, below=1.4)
    send("COM.TRANSMIT", state="OFF")
    expect("EPS.BUS_I", below=before + 0.2)

def test_more_power_draws_more():
    "EPS-REQ-0202: more radiated power draws more current"
    quiet()
    send("COM.SET_POWER", power=1)
    send("COM.TRANSMIT", state="ON")
    expect("COM.XBT", equals="ON")
    low = tm("EPS.XBT_I")
    send("COM.SET_POWER", power=4)
    expect("EPS.XBT_I", above=low + 0.9)

def test_wheels_draw_power():
    "EPS-REQ-0210: wheels draw much while they speed up, and little after"
    quiet()
    before = tm("EPS.BUS_I")
    send("ADC.SPIN", speed=3000)
    expect("EPS.BUS_I", above=before + 1.2)
    event("at their speed", subsystem="ADC", within=20)
    expect("EPS.BUS_I", below=before + 0.5)
    expect("ADC.WHEEL1", above=2990, below=3010)

def test_heater_xband_and_wheels():
    "EPS-REQ-0220: all large loads together stay within the bus voltage"
    quiet()
    send("SIM.SET_SUN", sun="LIGHT")
    send("EPS.SET_HEATER", state="ON")
    send("COM.TRANSMIT", state="ON")
    send("ADC.SPIN", speed=2000)
    expect("EPS.BUS_I", above=3.5)
    expect("EPS.BUS_V", above=24.5)

def test_too_much_at_once():
    "Fault: full transmit power while the wheels speed up exceeds the current limit"
    quiet()
    send("COM.SET_POWER", power=4)
    send("COM.TRANSMIT", state="ON")
    expect("COM.XBT", equals="ON")
    send("ADC.SPIN", speed=4000)
    event("current above its limit", subsystem="EPS")

def test_short_circuit():
    "Fault: a short circuit in the transmitter is cut off, and the rest goes on"
    quiet()
    send("SIM.BREAK", fault="XBT_SHORT")
    send("COM.TRANSMIT", state="ON")
    event("drew too much", subsystem="EPS")
    expect("EPS.XBT_LINE", equals="TRIPPED")
    expect("COM.XBT", equals="OFF")
    expect("EPS.WHEEL_LINE", equals="ON")
    expect("EPS.BUS_I", below=2)
    send("COM.TRANSMIT", state="ON", refused=True)
    log("Repaired, and switched on again")
    send("SIM.REPAIR_ALL")
    send("EPS.SET_LINE", line="XBT", state="ON")
    expect("COM.XBT", equals="STANDBY")

def test_low_battery():
    "Fault: with a low battery the large loads are cut, and stay off until it is charged"
    quiet()
    send("COM.TRANSMIT", state="ON")
    send("SIM.SET_BATTERY", charge=18)
    event("Loads cut", subsystem="EPS")
    expect("EPS.XBT_LINE", equals="OFF")
    expect("EPS.WHEEL_LINE", equals="OFF")
    expect("EPS.BUS_I", below=1.2)
    send("EPS.SET_LINE", line="XBT", state="ON", refused=True)
    send("SIM.SET_BATTERY", charge=80)
    send("EPS.SET_LINE", line="XBT", state="ON")

def after():
    send("SIM.SET_BATTERY", charge=80)
    quiet()
    send("COM.SET_POWER", power=2)
    send("SIM.SET_SUN", sun="ORBIT")
    if tm("EPS.HEATER") == "ON":
        send("EPS.SET_HEATER", state="OFF")
