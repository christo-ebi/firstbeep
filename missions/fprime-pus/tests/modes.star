# SAFE mode and the way back. Changing the mode is critical, so a person has to agree.

def test_safe_mode():
    "OBC-REQ-0040: SAFE lowers the load, and NOMINAL comes back"
    send("OBC.SET_MODE", mode="SAFE", critical=True)
    event("Mode is SAFE")
    expect("OBC.LOAD", below=20)
    send("OBC.SET_MODE", mode="NOMINAL", critical=True)
    expect("OBC.LOAD", above=20)

def after():
    if tm("OBC.MODE") == "SAFE":
        send("OBC.SET_MODE", mode="NOMINAL", critical=True)
