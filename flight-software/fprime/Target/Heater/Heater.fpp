module Target {

  enum Switch { OFF = 0, ON = 1 }

  @ Two values that belong together
  struct Currents { bus: F32, heater: F32 }

  @ A simulated bus with a heater and a current limit. It uses most of the types
  @ that F´ knows, to try FirstBeep with
  active component Heater {

    @ Called once a second
    async input port schedIn: Svc.Sched

    command recv port cmdIn
    command reg port cmdRegOut
    command resp port cmdResponseOut
    event port logOut
    text event port logTextOut
    time get port timeCaller
    telemetry port tlmOut

    @ Switches the heater
    async command SET_HEATER($state: Switch) opcode 0

    @ Sets the highest current that is allowed
    async command SET_LIMIT(
      limit: F32 @< In ampere, from 0.5 to 5
    ) opcode 1

    @ Sends a text back as an event and as telemetry
    async command SAY($text: string size 40) opcode 2

    @ Sends an event
    async command SEND_EVENT(serious: bool, number: I16) opcode 3

    event HeaterSwitched($state: Switch) \
      severity activity high id 0 format "Heater is {}"

    event OverCurrent(current: F32, limit: F32) \
      severity warning high id 1 format "{.3f} A is above the limit of {.3f} A"

    event LimitRefused(limit: F32) \
      severity warning low id 2 format "{} A is not from 0.5 to 5 A"

    event Said($text: string size 40, count: U32) \
      severity activity low id 3 format "'{}', text number {}"

    event Asked(number: I16) \
      severity activity high id 4 format "Asked for event {}"

    event AskedSerious(number: I16, same: U16) \
      severity warning high id 5 format "Asked for serious event {} (0x{x})"

    @ Currents on the bus and in the heater, in ampere
    telemetry Amps: Currents id 0

    @ Battery temperature, in degrees Celsius
    telemetry Temperature: F64 id 1

    telemetry HeaterState: Switch id 2

    telemetry Limit: F32 id 3

    @ Counts seconds
    telemetry Seconds: U32 id 4

    telemetry IsWarm: bool id 5

    @ The last text of SAY
    telemetry LastText: string size 40 id 6

  }

}
