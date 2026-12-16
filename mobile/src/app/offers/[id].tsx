import { useLocalSearchParams } from "expo-router";
import { apiConfigured } from "../../data/api";
import { LiveOfferDetails } from "../../components/live-marketplace";
import { Details } from "../../components/screens";

export default function OfferRoute() {
  const { id } = useLocalSearchParams<{ id?: string | string[] }>();
  if (!apiConfigured) return <Details />;
  return <LiveOfferDetails id={typeof id === "string" ? id : undefined} />;
}
