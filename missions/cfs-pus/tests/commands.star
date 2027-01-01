# What the PUS apps report about commands.

APPS = [
    "EPS.PCU", "EPS.BAT", "EPS.PDU", "OBC.CORE", "OBC.STORE", "COM.XBT", "COM.TRX",
    "ADC.CTL", "ADC.RW", "THM.HUB", "PLD.CAM", "SIM.EGSE",
]

def test_ping():
    "Every app answers the connection test"
    for app in APPS:
        send(app + ".PING")

def test_refusals():
    "The app refuses what makes no sense, and says why"
    send("EPS.SET_LIMIT", limit=20, refused=True)
    send("EPS.NOTHING", refused=True)
    send("EPS.REPORT_NOW", reports=1, report=9, refused=True)
    # Nothing has changed.
    expect("EPS.LIMIT", equals=4)

def test_self_test():
    "A self-test reports its progress and its result"
    before = tm("OBC.TESTS")
    send("OBC.SELF_TEST", steps=3, result="PASS")
    expect("OBC.TESTS", equals=before + 1)
    send("OBC.SELF_TEST", steps=1, result="FAIL", fails=True)

def test_events():
    "Events arrive with their severity"
    for severity in ["INFO", "LOW", "MEDIUM", "HIGH"]:
        send("OBC.SEND_EVENT", severity=severity)
        event("asked for by the ground", subsystem="OBC")

def test_over_current():
    "EPS-REQ-0130: too much current raises an event"
    send("EPS.SET_LIMIT", limit=1.6)
    send("EPS.SET_HEATER", state="ON")
    event("above its limit", subsystem="EPS")

def after():
    send("EPS.SET_LIMIT", limit=4)
    if tm("EPS.HEATER") == "ON":
        send("EPS.SET_HEATER", state="OFF")
