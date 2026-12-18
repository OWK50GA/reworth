import { apiConfigured } from "../../data/api";
import { LiveRedeemPass } from "../../components/live-passes";
import { Redeem as DemoRedeem } from "../../components/screens";

export default function RedeemRoute() {
  return apiConfigured ? <LiveRedeemPass /> : <DemoRedeem />;
}
