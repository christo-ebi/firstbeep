# Sun, battery and temperatures.

def test_eclipse():
    "EPS-REQ-0301: the battery takes over in eclipse, and is charged in the light"
    send("SIM.SET_SUN", sun="ECLIPSE")
    expect("EPS.SUN", equals="ECLIPSE")
    expect("EPS.ARRAY_I", below=0.01)
    expect("EPS.BAT_I", below=-0.5)
    before = tm("EPS.SOC")
    expect("EPS.SOC", below=before - 0.5, within=20)
    send("SIM.SET_SUN", sun="LIGHT")
    event("Sunlight begins", subsystem="EPS")
    expect("EPS.BAT_I", above=0.5)

def test_thermostat():
    "THM-REQ-0010: the thermostat switches the battery heater"
    send("THM.SET_THERMOSTAT", state="ON", temperature=28)
    event("Heater on", subsystem="EPS")
    expect("EPS.HEATER", equals="ON")
    before = tm("THM.BAY_TEMP")
    expect("THM.BAY_TEMP", above=before + 0.5, within=20)
    send("THM.SET_THERMOSTAT", state="ON", temperature=5)
    event("Heater off", subsystem="EPS")

def test_array_string_lost():
    "Fault: with half of the array lost, a transmission empties the battery even in the light"
    send("SIM.SET_SUN", sun="LIGHT")
    expect("EPS.BAT_I", above=0)
    send("SIM.BREAK", fault="ARRAY_LOST")
    expect("EPS.ARRAY_I", below=2)
    send("COM.TRANSMIT", state="ON")
    expect("EPS.BAT_I", below=-0.5)

def test_heater_stuck():
    "Fault: a heater that is stuck on draws power although it reports OFF"
    before = tm("EPS.BUS_I")
    send("SIM.BREAK", fault="HEATER_STUCK")
    expect("EPS.BUS_I", above=before + 0.6)
    expect("EPS.HEATER", equals="OFF")
    event("Battery is too warm", subsystem="THM", within=60)

def after():
    send("SIM.REPAIR_ALL")
    if tm("COM.XBT") == "ON":
        send("COM.TRANSMIT", state="OFF")
    send("THM.SET_THERMOSTAT", state="OFF", temperature=15)
    send("SIM.SET_BATTERY", charge=80)
    send("SIM.SET_SUN", sun="ORBIT")
