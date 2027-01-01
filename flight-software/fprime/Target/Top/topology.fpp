module Target {

  enum Ports_RateGroups { fast, slow }

  deployment topology Target {

    instance CdhCore.Subtopology
    instance ComCcsds.SpacePacket

    instance rateGroup10Hz
    instance rateGroup1Hz
    instance heater
    instance pusObc
    instance pusEps
    instance posixTime
    instance rateGroupDriver
    instance systemResources
    instance linuxTimer
    instance comDriver
    instance pusRouter

    command connections instance CdhCore.cmdDisp
    event connections instance CdhCore.events
    telemetry connections instance CdhCore.tlmSend
    text event connections instance CdhCore.textLogger
    health connections instance CdhCore.$health
    time connections instance posixTime

    connections RateGroups {
      linuxTimer.CycleOut -> rateGroupDriver.CycleIn

      rateGroupDriver.CycleOut[Ports_RateGroups.fast] -> rateGroup10Hz.CycleIn
      rateGroup10Hz.RateGroupMemberOut[0] -> pusObc.schedIn
      rateGroup10Hz.RateGroupMemberOut[1] -> pusEps.schedIn
      # Sends what has gathered, so that nothing waits longer than this.
      rateGroup10Hz.RateGroupMemberOut[2] -> ComCcsds.SpacePacket.aggregatorTimeout

      rateGroupDriver.CycleOut[Ports_RateGroups.slow] -> rateGroup1Hz.CycleIn
      rateGroup1Hz.RateGroupMemberOut[0] -> heater.schedIn
      rateGroup1Hz.RateGroupMemberOut[1] -> systemResources.run
      rateGroup1Hz.RateGroupMemberOut[2] -> CdhCore.Subtopology.tlmSendRun
      rateGroup1Hz.RateGroupMemberOut[3] -> CdhCore.Subtopology.cmdDispRun
      rateGroup1Hz.RateGroupMemberOut[4] -> CdhCore.Subtopology.healthRun
      rateGroup1Hz.RateGroupMemberOut[5] -> CdhCore.Subtopology.eventsRun
      rateGroup1Hz.RateGroupMemberOut[6] -> ComCcsds.SpacePacket.comQueueRun
      rateGroup1Hz.RateGroupMemberOut[7] -> ComCcsds.SpacePacket.bufferManagerSchedIn
    }

    connections Link {
      comDriver.allocate   -> ComCcsds.SpacePacket.commsBufferGetCallee
      comDriver.deallocate -> ComCcsds.SpacePacket.commsBufferSendIn
      comDriver.ready      -> ComCcsds.SpacePacket.drvConnected

      # Commands: the router looks at the APID.
      comDriver.$recv         -> pusRouter.drvReceiveIn
      pusRouter.drvReceiveOut -> ComCcsds.SpacePacket.drvReceiveIn
      ComCcsds.SpacePacket.drvReceiveReturnOut -> comDriver.recvReturnIn

      # Telemetry of F´
      ComCcsds.SpacePacket.drvSendOut -> comDriver.$send
    }

    connections Pus {
      pusRouter.appOut[0] -> pusObc.commandIn
      pusRouter.appOut[1] -> pusEps.commandIn
      pusObc.commandReturnOut -> comDriver.recvReturnIn
      pusEps.commandReturnOut -> comDriver.recvReturnIn
      pusObc.packetOut -> comDriver.$send
      pusEps.packetOut -> comDriver.$send
    }

    connections Core {
      CdhCore.Subtopology.eventsPktSend  -> ComCcsds.SpacePacket.comPacketQueueIn[ComCcsds.Ports_ComPacketQueue.EVENTS]
      CdhCore.Subtopology.tlmSendPktSend -> ComCcsds.SpacePacket.comPacketQueueIn[ComCcsds.Ports_ComPacketQueue.TELEMETRY]
      ComCcsds.SpacePacket.commandOut    -> CdhCore.Subtopology.seqCmdBuff
      CdhCore.Subtopology.seqCmdStatus   -> ComCcsds.SpacePacket.cmdResponseIn
    }

  }

}
