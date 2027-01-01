# Pointing the spacecraft, and what can go wrong with it.

def test_point_at_ground():
    "ADC-REQ-0101: it turns to the ground, and holds within one degree"
    send("ADC.SET_MODE", mode="NADIR")
    event("Pointing reached", subsystem="ADC", within=30)
    expect("ADC.POINT_ERR", below=1)
    expect("ADC.WHEEL1", above=2300, within=20)

def test_wheels_belong_to_control():
    "ADC-REQ-0110: nobody else turns the wheels while they point the spacecraft"
    send("ADC.SET_MODE", mode="SUN")
    send("ADC.SPIN", speed=1000, refused=True)
    send("ADC.SET_MODE", mode="IDLE")
    send("ADC.SPIN", speed=1000)

def test_tumbling():
    "Fault: a spacecraft that turns too fast stops itself, without the wheels"
    send("SIM.PUSH", rate=6)
    event("Turning too fast", subsystem="ADC")
    expect("ADC.ATT_MODE", equals="DETUMBLE")
    send("ADC.SET_MODE", mode="NADIR", refused=True)
    expect("ADC.TURN_RATE", below=0.5, within=30)
    send("ADC.SET_MODE", mode="NADIR")
    event("Pointing reached", subsystem="ADC", within=30)

def test_wheel_friction():
    "Fault: a wheel with a worn bearing draws more, turns too slowly, and pointing is lost"
    send("ADC.SET_MODE", mode="NADIR")
    event("Pointing reached", subsystem="ADC", within=30)
    event("at their speed", subsystem="ADC", within=20)
    before = tm("EPS.WHEEL_I")
    send("SIM.BREAK", fault="WHEEL_FRICTION")
    event("does not reach its speed", subsystem="ADC", within=20)
    expect("EPS.WHEEL_I", above=before + 0.5)
    event("Pointing lost", subsystem="ADC", within=20)

def test_wheels_lose_power():
    "Fault: without power for the wheels, pointing is lost and cannot be started"
    send("ADC.SET_MODE", mode="NADIR")
    event("Pointing reached", subsystem="ADC", within=30)
    send("EPS.SET_LINE", line="WHEELS", state="OFF")
    event("Wheels lost their power", subsystem="ADC")
    event("Pointing lost", subsystem="ADC", within=20)
    send("ADC.SET_MODE", mode="IDLE")
    send("ADC.SET_MODE", mode="NADIR", refused=True)

def after():
    send("SIM.REPAIR_ALL")
    if tm("EPS.WHEEL_LINE") != "ON":
        send("EPS.SET_LINE", line="WHEELS", state="ON")
    expect("ADC.TURN_RATE", below=0.9, within=30)
    if tm("ADC.ATT_MODE") != "IDLE":
        send("ADC.SET_MODE", mode="IDLE")
    send("ADC.SPIN", speed=0)
    expect("ADC.WHEEL1", above=-5, below=5, within=30)
