# The same script runs against the simulator and against real flight software
# with the same names.

def test_heater_draws_current():
    "EPS-REQ-0121: the heater draws current"
    before = tm("EPS.BUS_I")
    send("EPS.SET_HEATER", state="ON")
    expect("EPS.HEATER", equals="ON")
    expect("EPS.BUS_I", above=before + 0.2, within=20)

def test_heater_goes_off():
    "EPS-REQ-0122: the heater can be switched off"
    send("EPS.SET_HEATER", state="ON")
    send("EPS.SET_HEATER", state="OFF")
    expect("EPS.HEATER", equals="OFF")

# Runs after every test, also after one that failed or was stopped.
def after():
    if tm("EPS.HEATER") == "ON":
        send("EPS.SET_HEATER", state="OFF")
