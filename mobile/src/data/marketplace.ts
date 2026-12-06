export const categories = [
  "All",
  "Fitness",
  "Workspace",
  "Events",
  "Subscriptions",
] as const;
export type Category = (typeof categories)[number];
export type Merchant = {
  id: string;
  name: string;
  location: string;
  verified: boolean;
};
export type Entitlement =
  | { type: "single-use"; eventAt: number }
  | { type: "unit-based"; remaining: number; unit: string }
  | { type: "time-based"; startsAt: number };
export type Listing = {
  id: string;
  sellerAssetId?: string;
  title: string;
  category: Exclude<Category, "All">;
  merchant: Merchant;
  photo: "gym" | "workspace" | "event";
  description: string;
  entitlement: Entitlement;
  priceKobo: number;
  originalKobo: number;
  expiresAt: number;
  listedAt: number;
  status: "available" | "sold";
  redemption: string;
  restrictions: string;
};
export type DemoState = "normal" | "empty" | "error";
const hour = 3_600_000;
export function createDemoListings(now = Date.now()): Listing[] {
  // shortcut: sample validity is relative to first installation; replace with server timestamps when APIs arrive.
  const common = { listedAt: now, status: "available" as const };
  return [
    {
      ...common,
      id: "studio-seven",
      title: "Your next seven good workouts",
      category: "Fitness",
      photo: "gym",
      merchant: {
        id: "form",
        name: "Form Studio",
        location: "Lekki Phase 1, Lagos",
        verified: true,
      },
      description:
        "A little more movement, for a little less. Seven remaining gym sessions with access to the studio floor and strength equipment.",
      entitlement: { type: "unit-based", remaining: 7, unit: "sessions" },
      priceKobo: 2100000,
      originalKobo: 3500000,
      expiresAt: now + 12 * 24 * hour,
      redemption:
        "Present your Reworth pass at reception. One session is deducted per visit.",
      restrictions:
        "Sessions may be purchased separately. Valid at the Lekki studio only. Classes and personal training are excluded.",
    },
    {
      ...common,
      id: "desk-days",
      title: "Make room for your best work",
      category: "Workspace",
      photo: "workspace",
      merchant: {
        id: "nook",
        name: "Nook House",
        location: "Yaba, Lagos",
        verified: true,
      },
      description:
        "Three productive days in a bright shared workspace. Includes a hot desk, reliable Wi-Fi and access to the coffee station.",
      entitlement: { type: "unit-based", remaining: 3, unit: "day passes" },
      priceKobo: 1800000,
      originalKobo: 3000000,
      expiresAt: now + 42 * hour,
      redemption:
        "Show your pass to the host on arrival. Each check-in uses one full day pass.",
      restrictions:
        "Weekdays, 9am–6pm. Passes may be purchased separately. Meeting rooms are not included.",
    },
    {
      ...common,
      id: "rooftop-sounds",
      title: "A night above the city",
      category: "Events",
      photo: "event",
      merchant: {
        id: "afterhours",
        name: "Afterhours Collective",
        location: "Victoria Island, Lagos",
        verified: false,
      },
      description:
        "One general admission ticket to an evening of live music on the rooftop. Discover a new sound with the city as your backdrop.",
      entitlement: { type: "single-use", eventAt: now + 30 * hour },
      priceKobo: 1200000,
      originalKobo: 2000000,
      expiresAt: now + 30 * hour,
      redemption:
        "Present your digital ticket at the venue entrance. The ticket can be scanned once.",
      restrictions:
        "One admission only. No re-entry. Check venue requirements before arrival.",
    },
    {
      ...common,
      id: "focus-month",
      title: "A quieter place to focus",
      category: "Subscriptions",
      photo: "workspace",
      merchant: {
        id: "quiet",
        name: "Quiet Club",
        location: "Ikeja, Lagos",
        verified: true,
      },
      description:
        "Take over the remaining duration of a lounge membership, with weekday access to quiet desks and shared reading spaces.",
      entitlement: { type: "time-based", startsAt: now },
      priceKobo: 2800000,
      originalKobo: 4000000,
      expiresAt: now + 21 * 24 * hour,
      redemption:
        "Activate your pass with the lounge host, then present it at each visit.",
      restrictions:
        "Membership expires on the displayed date, regardless of activation. One named member. Weekday access only.",
    },
  ];
}
export const money = (kobo: number) =>
  new Intl.NumberFormat("en-NG", {
    style: "currency",
    currency: "NGN",
    maximumFractionDigits: 0,
  }).format(kobo / 100);
export function savings(listing: Listing) {
  const amount = Math.max(0, listing.originalKobo - listing.priceKobo);
  return {
    amount,
    percent:
      listing.originalKobo > 0
        ? Math.round((amount / listing.originalKobo) * 100)
        : 0,
  };
}
export const canPurchase = (listing: Listing, now: number) =>
  listing.status === "available" && listing.expiresAt > now;
export function expiryLabel(expiresAt: number, now: number) {
  const left = expiresAt - now;
  if (left <= 0) return "Expired";
  if (left < hour) return `${Math.ceil(left / 60_000)} min left`;
  if (left < 48 * hour) return `${Math.ceil(left / hour)} hours left`;
  return `${Math.ceil(left / (24 * hour))} days left`;
}
export function entitlementLabel(listing: Listing, now: number) {
  const e = listing.entitlement;
  if (e.type === "unit-based") return `${e.remaining} ${e.unit}`;
  if (e.type === "single-use") return "1 admission";
  return `${Math.max(0, Math.ceil((listing.expiresAt - now) / (24 * hour)))} days of access`;
}
export function filterListings(
  listings: Listing[],
  query: string,
  category: Category,
) {
  const needle = query.trim().toLocaleLowerCase();
  return listings.filter(
    (l) =>
      (category === "All" || l.category === category) &&
      `${l.title} ${l.merchant.name} ${l.category} ${l.merchant.location}`
        .toLocaleLowerCase()
        .includes(needle),
  );
}
const listings = createDemoListings();
export async function getListings(
  state: DemoState = "normal",
): Promise<Listing[]> {
  await new Promise((resolve) => setTimeout(resolve, 350));
  if (state === "error")
    throw new Error("The marketplace could not be loaded. Please try again.");
  return state === "empty" ? [] : listings;
}
export async function getListing(id: string) {
  return (await getListings()).find((l) => l.id === id);
}
