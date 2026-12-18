import { apiConfigured } from "../../data/api";
import { LivePassDetails } from "../../components/live-passes";
import { AssetDetails as DemoAssetDetails } from "../../components/screens";
export default function AssetRoute() { return apiConfigured ? <LivePassDetails /> : <DemoAssetDetails />; }
