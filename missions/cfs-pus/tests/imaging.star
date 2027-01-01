# From an image to the ground: camera, memory, pointing and transmitter together.

def point_at_ground():
    if tm("ADC.ATT_MODE") != "NADIR":
        send("ADC.SET_MODE", mode="NADIR")
    expect("ADC.POINT_ERR", below=1, within=30)

def test_image_and_downlink():
    "SYS-REQ-0001: images are taken, stored, and sent to the ground"
    send("SIM.SET_MEMORY", stored=0)
    point_at_ground()
    send("PLD.TAKE_IMAGES", count=3)
    event("Images stored", subsystem="PLD")
    expect("OBC.STORED", above=119, below=121)
    sent = tm("COM.SENT")
    send("COM.SET_RATE", rate=200)
    send("COM.TRANSMIT", state="ON")
    event("Everything has been sent", subsystem="OBC", within=20)
    expect("COM.SENT", above=sent + 119)
    expect("OBC.STORED", equals=0)

def test_camera_needs_pointing():
    "PLD-REQ-0012: no images unless the camera looks at the ground"
    send("ADC.SET_MODE", mode="SUN")
    send("PLD.TAKE_IMAGES", count=1, refused=True)

def test_shutter_stuck():
    "Fault: the shutter does not open, and the camera says so"
    point_at_ground()
    before = tm("PLD.IMAGES")
    send("SIM.BREAK", fault="CAMERA_BROKEN")
    send("PLD.TAKE_IMAGES", count=2, fails=True)
    event("shutter did not open", subsystem="PLD")
    expect("PLD.IMAGES", equals=before)

def test_memory_full():
    "Fault: a full memory refuses more images, and warns before"
    point_at_ground()
    send("SIM.SET_MEMORY", stored=960)
    event("nearly full", subsystem="OBC")
    send("PLD.TAKE_IMAGES", count=5, refused=True)
    send("PLD.TAKE_IMAGES", count=1)

def test_amplifier_overheats():
    "Fault: an amplifier without cooling switches itself off, and has to cool down"
    send("SIM.BREAK", fault="HOT_AMPLIFIER")
    send("COM.TRANSMIT", state="ON")
    event("too hot", subsystem="COM", within=40)
    expect("COM.XBT", equals="STANDBY")
    send("COM.TRANSMIT", state="ON", refused=True)
    send("SIM.REPAIR_ALL")
    expect("COM.PA_TEMP", below=58, within=30)
    send("COM.TRANSMIT", state="ON")

def test_signal_fades():
    "Fault: the carrier is lost while the signal is weak, and found again after"
    send("SIM.BREAK", fault="SIGNAL_LOST")
    event("Carrier lost", subsystem="COM", within=20)
    expect("COM.LOCK", equals="UNLOCKED")
    send("SIM.REPAIR_ALL")
    event("Carrier found again", subsystem="COM", within=20)

def after():
    send("SIM.REPAIR_ALL")
    if tm("COM.XBT") in ["ON", "WARMING_UP"]:
        send("COM.TRANSMIT", state="OFF")
    send("COM.SET_RATE", rate=100)
    send("SIM.SET_MEMORY", stored=120)
    if tm("ADC.ATT_MODE") != "IDLE":
        send("ADC.SET_MODE", mode="IDLE")
    send("ADC.SPIN", speed=0)
    expect("ADC.WHEEL1", above=-5, below=5, within=30)
