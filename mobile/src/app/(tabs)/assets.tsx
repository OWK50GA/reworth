import { apiConfigured } from "../../data/api";
import { LivePasses } from "../../components/live-passes";
import { Assets as DemoAssets } from "../../components/screens";
export default function AssetsRoute() { return apiConfigured ? <LivePasses /> : <DemoAssets />; }
