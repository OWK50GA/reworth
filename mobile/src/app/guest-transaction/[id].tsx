import { apiConfigured } from "../../data/api";
import { LiveGuestTransaction } from "../../components/live-guest-transaction";
import { Transaction as DemoTransaction } from "../../components/screens";

export default function GuestTransactionRoute() {
  return apiConfigured ? <LiveGuestTransaction /> : <DemoTransaction />;
}
