import { apiConfigured } from "../../data/api";
import { LiveCheckout } from "../../components/live-checkout";
import { Checkout as DemoCheckout } from "../../components/screens";
export default function CheckoutRoute() { return apiConfigured ? <LiveCheckout /> : <DemoCheckout />; }
