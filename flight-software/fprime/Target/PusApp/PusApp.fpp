module Target {

  @ An F´ component around an app that speaks ECSS PUS. F´ only passes its
  @ packets on
  active component PusApp {

    @ Command packets as they came from the ground
    async input port commandIn: Fw.BufferSend

    @ Gives their buffers back
    output port commandReturnOut: Fw.BufferSend

    @ Called ten times a second
    async input port schedIn: Svc.Sched

    @ Telemetry packets, ready for the link
    output port packetOut: Drv.ByteStreamSend

  }

}
