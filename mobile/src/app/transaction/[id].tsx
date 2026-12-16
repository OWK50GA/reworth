import { apiConfigured } from "../../data/api";
import { LiveTransaction } from "../../components/live-checkout";
import { Transaction as DemoTransaction } from "../../components/screens";
export default function TransactionRoute() { return apiConfigured ? <LiveTransaction /> : <DemoTransaction />; }
