import type { Offer } from "./api";

export type OfferSort = "newest" | "lowest_price" | "nearest_expiry";
export type OfferFilters = {
  search: string;
  category: string;
  city: string;
  maximumPriceShannons?: string;
  minimumValidityHours?: number;
  sort: OfferSort;
};

export function filterOffers(items: Offer[], filters: OfferFilters, now: number) {
  const search = filters.search.trim().toLocaleLowerCase();
  const city = filters.city.trim().toLocaleLowerCase();
  const category = filters.category.toLocaleLowerCase();
  const filtered = items.filter((offer) => {
    if (offer.status !== "available" || Date.parse(offer.expires_at) <= now) return false;
    const metadata = offer.metadata;
    if (search && ![
      metadata?.title,
      metadata?.merchant?.name,
      metadata?.merchant?.location,
      metadata?.city,
      ...(metadata?.categories ?? []),
    ].some((value) => value?.toLocaleLowerCase().includes(search))) return false;
    if (category && !metadata?.categories.some((value) => value.toLocaleLowerCase() === category)) return false;
    if (city && ![metadata?.city, metadata?.merchant?.location].some((value) => value?.toLocaleLowerCase().includes(city))) return false;
    if (filters.maximumPriceShannons && BigInt(offer.amount_shannons) > BigInt(filters.maximumPriceShannons)) return false;
    if (filters.minimumValidityHours !== undefined && Date.parse(offer.expires_at) - now < filters.minimumValidityHours * 3_600_000) return false;
    return true;
  });

  return filtered.sort((a, b) => {
    if (filters.sort === "lowest_price") {
      const difference = BigInt(a.amount_shannons) - BigInt(b.amount_shannons);
      return difference < 0n ? -1 : difference > 0n ? 1 : a.id.localeCompare(b.id);
    }
    if (filters.sort === "nearest_expiry") {
      return Date.parse(a.expires_at) - Date.parse(b.expires_at) || a.id.localeCompare(b.id);
    }
    return (Date.parse(b.listed_at ?? "") || 0) - (Date.parse(a.listed_at ?? "") || 0) || a.id.localeCompare(b.id);
  });
}
