module Target {

  @ Sits between the UDP driver and the F´ stack. Commands for the APIDs of the
  @ PUS apps go to them, everything else goes on to F´. It changes no byte
  passive component PusRouter {

    @ What the driver received
    sync input port drvReceiveIn: Drv.ByteStreamData

    @ To the F´ stack
    output port drvReceiveOut: Drv.ByteStreamData

    @ To the PUS apps: 0 is APID 0x100, 1 is APID 0x101
    output port appOut: [2] Fw.BufferSend

  }

}
