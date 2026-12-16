import { apiConfigured } from "../../data/api";
import { LiveCreateOffer } from "../../components/live-passes";
import { Sell as DemoSell } from "../../components/screens";
export default function SellRoute() { return apiConfigured ? <LiveCreateOffer /> : <DemoSell />; }
