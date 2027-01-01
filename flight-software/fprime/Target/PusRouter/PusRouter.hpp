#ifndef Target_PusRouter_HPP
#define Target_PusRouter_HPP

#include "Target/PusRouter/PusRouterComponentAc.hpp"

namespace Target {

class PusRouter final : public PusRouterComponentBase {
  public:
    explicit PusRouter(const char* const compName) : PusRouterComponentBase(compName) {}

  private:
    void drvReceiveIn_handler(FwIndexType portNum, Fw::Buffer& buffer, const Drv::ByteStreamStatus& status) override;
};

}  // namespace Target

#endif
