# The native commands, events and channels of F´.

def test_no_operation():
    "The command dispatcher answers"
    send("CdhCore.CMD_NO_OP")
    event("Received a NO-OP command")

def test_heater_draws_current():
    "The heater draws current and warms the battery"
    before = tm("Target.Amps_bus")
    send("Target.SET_HEATER", state="ON")
    event("Heater is ON", subsystem="Target")
    expect("Target.HeaterState", equals="ON")
    expect("Target.Amps_bus", above=before + 0.5)
    expect("Target.Amps_heater", equals=0.8)
    expect("Target.Temperature", above=20)

def test_refusals():
    "What makes no sense is refused, with a reason"
    send("Target.SET_LIMIT", limit=9, fails=True)
    event("9 A is not from 0.5 to 5 A")
    expect("Target.Limit", equals=2.5)

def test_texts_and_numbers():
    "Texts and negative numbers arrive as they were sent"
    send("Target.SAY", text="hello")
    event("'hello', text number")
    send("Target.SEND_EVENT", serious="TRUE", number=-2)
    event("Asked for serious event -2 (0xfffe)")

def test_over_current():
    "Too much current raises a warning"
    send("Target.SET_LIMIT", limit=1.5)
    send("Target.SET_HEATER", state="ON")
    event("is above the limit of 1.500 A")

def after():
    send("Target.SET_LIMIT", limit=2.5)
    if tm("Target.HeaterState") == "ON":
        send("Target.SET_HEATER", state="OFF")
