module Target {

  module Default {
    constant QUEUE_SIZE = 20
    constant STACK_SIZE = 256 * 1024
  }

  instance rateGroup10Hz: Svc.ActiveRateGroup base id 0x10001000 \
    queue size Default.QUEUE_SIZE stack size Default.STACK_SIZE priority 43
  instance rateGroup1Hz: Svc.ActiveRateGroup base id 0x10002000 \
    queue size Default.QUEUE_SIZE stack size Default.STACK_SIZE priority 42

  instance heater: Target.Heater base id 0x10003000 \
    queue size Default.QUEUE_SIZE stack size Default.STACK_SIZE priority 30
  instance pusObc: Target.PusApp base id 0x10004000 \
    queue size Default.QUEUE_SIZE stack size Default.STACK_SIZE priority 31
  instance pusEps: Target.PusApp base id 0x10005000 \
    queue size Default.QUEUE_SIZE stack size Default.STACK_SIZE priority 31

  instance posixTime: Svc.PosixTime base id 0x10020000
  instance rateGroupDriver: Svc.RateGroupDriver base id 0x10021000
  instance systemResources: Svc.SystemResources base id 0x10023000
  instance linuxTimer: Svc.LinuxTimer base id 0x10024000
  instance comDriver: Drv.Udp base id 0x10025000
  instance pusRouter: Target.PusRouter base id 0x10026000

}
