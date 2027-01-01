# cFS reports a command only by its counters, so the events say more.

def test_no_operation():
    "Every app takes a no-op"
    for app in ["CFE.ES", "CFE.EVS", "LAB.CI", "LAB.TO", "LAB.SAMPLE"]:
        send(app + ".NOOP")

def test_values_arrive():
    "Numbers and texts arrive as they were sent"
    send("LAB.SAMPLE.SHOW_VALUES", number=70000, small=-5, text="hello")
    event("ValU32=70000, ValI16=-5, ValStr=hello", subsystem="LAB")

def test_refusal():
    "TO_LAB counts a function that it does not know as refused"
    send("LAB.TO.UNKNOWN", refused=True)
    event("Invalid Function Code", subsystem="LAB")
