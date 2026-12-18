import { ActivityIndicator, Image, Pressable, ScrollView, Text, TextInput, View } from "react-native";
import { useState } from "react";
import { SvgUri } from "react-native-svg";
import { useRouter, type Href } from "expo-router";
import {
  ApiError,
  formatOfferExpiry,
  shannonsFromCkb,
  formatShannons,
  getApiConfigurationError,
  isOfferId,
  type Offer,
  type OfferMedia,
} from "../data/api";
import { useNow } from "../hooks/use-marketplace";
import { useNotifications } from "../hooks/use-notifications";
import { useOffer, useOffers } from "../hooks/use-offers";
import { useTheme } from "../theme";
import { Button, Icon, Skeleton, StatePanel } from "./ui";
import { Field, Page } from "./screens";
import { useSessionStore } from "../state/session";
import { Reveal } from "./motion";
import { filterOffers, type OfferSort } from "../data/offer-filters";

function OfferCover({ media, height }: { media?: OfferMedia; height: number }) {
  const { colors, ui } = useTheme();
  const [imageState, setImageState] = useState<{ url: string; status: "loading" | "loaded" | "failed" }>({ url: media?.url ?? "", status: "loading" });
  const status = media && imageState.url === media.url ? imageState.status : "loading";
  if (!media || status === "failed") {
    return (
      <View style={{ height, backgroundColor: colors.pale, alignItems: "center", justifyContent: "center" }}>
        <Icon name="image" size={32} />
        <Text style={ui.muted}>{media ? "Image unavailable" : "No image available"}</Text>
      </View>
    );
  }
  const onLoad = () => setImageState({ url: media.url, status: "loaded" });
  const onError = () => setImageState({ url: media.url, status: "failed" });
  return (
    <View style={{ width: "100%", height, backgroundColor: colors.pale }}>
      {media.media_type === "image/svg+xml" ? (
        <SvgUri uri={media.url} width="100%" height={height} preserveAspectRatio="xMidYMid slice" accessibilityLabel={media.alt_text ?? "Offer image"} onLoad={onLoad} onError={onError} />
      ) : (
        <Image
          source={{ uri: media.url }}
          style={{ width: "100%", height }}
          resizeMode="cover"
          accessible={Boolean(media.alt_text)}
          accessibilityLabel={media.alt_text ?? undefined}
          onLoad={onLoad}
          onError={onError}
        />
      )}
      {status === "loading" ? <View accessibilityLabel="Loading Offer image" accessibilityRole="progressbar" style={{ position: "absolute", top: 0, right: 0, bottom: 0, left: 0, alignItems: "center", justifyContent: "center", backgroundColor: colors.pale }}>
        <ActivityIndicator color={colors.teal} />
      </View> : null}
    </View>
  );
}

function offerTitle(offer: Offer) {
  return offer.metadata?.title || (offer.metadata?.city ? `Pass in ${offer.metadata.city}` : "Transferable Pass");
}

function offerMerchantLine(offer: Offer) {
  const merchant = offer.metadata?.merchant;
  return [merchant?.name, merchant?.location || offer.metadata?.city].filter(Boolean).join(" · ");
}

function passSummary(offer: Offer) {
  if (!offer.pass) return null;
  if (offer.pass.type === "unit_based" && offer.pass.remaining !== null && offer.pass.unit) {
    return `${offer.pass.remaining} ${offer.pass.unit} remaining`;
  }
  return offer.pass.type.replace(/_/g, " ");
}

export function LiveMarketplace({ explore = false }: { explore?: boolean }) {
  const { colors, ui } = useTheme();
  const router = useRouter();
  const offers = useOffers();
  const notifications = useNotifications();
  const items = offers.data?.pages.flatMap((page) => page.items) ?? [];
  const now = useNow();
  const [search, setSearch] = useState("");
  const [category, setCategory] = useState("");
  const [city, setCity] = useState("");
  const [maximumPrice, setMaximumPrice] = useState("");
  const [minimumValidity, setMinimumValidity] = useState("");
  const [sort, setSort] = useState<OfferSort>("newest");
  const [filtersOpen, setFiltersOpen] = useState(false);
  const maximumShannons = maximumPrice.trim() ? shannonsFromCkb(maximumPrice) : "";
  const validityHours = minimumValidity.trim() ? Number(minimumValidity) : undefined;
  const invalidMaximum = Boolean(maximumPrice.trim() && (maximumShannons === null || maximumShannons === ""));
  const invalidValidity = Boolean(minimumValidity.trim() && (!/^\d+(?:\.\d+)?$/.test(minimumValidity.trim()) || !Number.isFinite(validityHours)));
  const categories = [...new Set(items.flatMap((offer) => offer.metadata?.categories ?? []))].sort((a, b) => a.localeCompare(b));
  const visibleItems = explore ? filterOffers(items, {
    search,
    category,
    city,
    maximumPriceShannons: !invalidMaximum && maximumShannons ? maximumShannons : undefined,
    minimumValidityHours: !invalidValidity ? validityHours : undefined,
    sort,
  }, now) : items;
  const activeFilterCount = [search.trim(), category, city.trim(), maximumPrice.trim(), minimumValidity.trim(), sort !== "newest" ? sort : ""].filter(Boolean).length;
  function resetFilters() {
    setSearch(""); setCategory(""); setCity(""); setMaximumPrice(""); setMinimumValidity(""); setSort("newest");
  }
  const moreError = offers.isFetchNextPageError
    ? offers.error instanceof Error
      ? offers.error.message
      : "Could not load more Offers."
    : "";

  return (
    <Page
      title={explore ? "Explore Offers" : "Available Offers"}
      notificationCount={notifications.unreadCount}
    >
      <Text style={ui.muted}>
        Browse transferable services priced in CKB.
      </Text>
      {explore ? <>
        <View style={{ flexDirection: "row", alignItems: "center", gap: 8 }}>
          <View style={{ flex: 1, minWidth: 0, flexDirection: "row", alignItems: "center", gap: 10, minHeight: 52, paddingHorizontal: 14, borderWidth: 1, borderColor: colors.line, borderRadius: 14, backgroundColor: colors.surface }}>
            <Icon name="search" color={colors.muted} />
            <TextInput
              accessibilityLabel="Search loaded Offers"
              placeholder="Try a title, merchant, or city"
              placeholderTextColor={colors.muted}
              value={search}
              onChangeText={setSearch}
              returnKeyType="search"
              style={{ flex: 1, minWidth: 0, minHeight: 50, color: colors.ink, fontSize: 14 }}
            />
          </View>
          <Pressable
            accessibilityRole="button"
            accessibilityLabel={activeFilterCount ? `Filters, ${activeFilterCount} active` : "Filters"}
            aria-expanded={filtersOpen}
            onPress={() => setFiltersOpen((open) => !open)}
            style={({ pressed }) => ({ width: 52, height: 52, alignItems: "center", justifyContent: "center", borderRadius: 14, borderWidth: 1, borderColor: colors.line, backgroundColor: filtersOpen ? colors.teal : colors.surface, opacity: pressed ? 0.75 : 1 })}
          >
            <Icon name="sliders" color={filtersOpen ? colors.onPrimary : colors.ink} />
          </Pressable>
        </View>
        <ScrollView horizontal showsHorizontalScrollIndicator={false} contentContainerStyle={{ gap: 8, paddingVertical: 2 }}>
          {["", ...categories].map((value) => {
            const selected = category === value;
            const label = value ? `${value[0]?.toUpperCase()}${value.slice(1)}` : "All";
            return <Pressable key={value || "all"} accessibilityRole="button" accessibilityState={{ selected }} aria-pressed={selected} onPress={() => setCategory(value)} style={({ pressed }) => ({ minHeight: 42, justifyContent: "center", paddingHorizontal: 18, borderRadius: 24, borderWidth: 1, borderColor: selected ? colors.teal : colors.line, backgroundColor: selected ? colors.teal : colors.surface, opacity: pressed ? 0.75 : 1 })}>
              <Text style={{ color: selected ? colors.onPrimary : colors.ink, fontSize: 13, fontWeight: "600" }}>{label}</Text>
            </Pressable>;
          })}
        </ScrollView>
        <Reveal open={filtersOpen}>
          <View style={[ui.panel, { gap: 12 }]}>
            <Text style={ui.heading}>Filter loaded Offers</Text>
            <Field label="City" value={city} onChange={setCity} />
            <Field label="Maximum price (CKB)" value={maximumPrice} onChange={setMaximumPrice} keyboardType="decimal-pad" autoCapitalize="none" autoCorrect={false} />
            {invalidMaximum ? <Text style={ui.muted}>Enter a valid CKB amount with up to 8 decimal places.</Text> : null}
            <Field label="Minimum time to expiry (hours)" value={minimumValidity} onChange={setMinimumValidity} keyboardType="decimal-pad" autoCapitalize="none" autoCorrect={false} />
            {invalidValidity ? <Text style={ui.muted}>Enter a non-negative number of hours.</Text> : null}
            <Text style={ui.muted}>Sort Offers</Text>
            <ScrollView horizontal showsHorizontalScrollIndicator={false} contentContainerStyle={{ gap: 8 }}>
              {(["newest", "lowest_price", "nearest_expiry"] as const).map((value) => {
                const selected = sort === value;
                const label = value === "newest" ? "Newest" : value === "lowest_price" ? "Lowest price" : "Nearest expiry";
                return <Pressable key={value} accessibilityRole="radio" accessibilityState={{ selected }} aria-checked={selected} onPress={() => setSort(value)} style={{ minHeight: 42, justifyContent: "center", paddingHorizontal: 14, borderRadius: 22, borderWidth: 1, borderColor: selected ? colors.teal : colors.line, backgroundColor: selected ? colors.pale : colors.surface }}>
                  <Text style={ui.body}>{label}</Text>
                </Pressable>;
              })}
            </ScrollView>
            <Button secondary label="Reset filters" onPress={resetFilters} />
          </View>
        </Reveal>
      </> : null}
      {getApiConfigurationError() ? (
        <StatePanel
          title="API URL needs attention"
          message={getApiConfigurationError()}
        />
      ) : offers.isPending ? (
        <Skeleton />
      ) : offers.isError && !offers.data ? (
        <StatePanel
          title="Offers couldn’t be loaded"
          message={offers.error.message}
          action="Retry"
          onAction={() => void offers.refetch()}
        />
      ) : items.length === 0 ? (
        <StatePanel
          title="No Offers available"
          message="Offers will appear here when sellers list their Passes."
          action="Refresh"
          onAction={() => void offers.refetch()}
        />
      ) : explore && visibleItems.length === 0 ? (
        <StatePanel
          title="No matching loaded Offers"
          message={offers.hasNextPage ? "Clear filters or load another page to search more Offers." : "Try changing or clearing your filters."}
          action="Clear filters"
          onAction={resetFilters}
        />
      ) : (
        <View style={{ gap: 14 }}>
          {visibleItems.map((offer) => (
            <Pressable
              key={offer.id}
              accessibilityRole="button"
              accessibilityLabel={`Open ${offerTitle(offer)}, ${formatShannons(offer.amount_shannons)}`}
              onPress={() => router.push(`/offers/${offer.id}` as Href)}
              style={({ pressed }) => [ui.panel, { gap: 12, opacity: pressed ? 0.8 : 1 }]}
            >
              <OfferCover media={offer.metadata?.media[0]} height={170} />
              <View style={{ gap: 6 }}>
                <Text style={ui.eyebrow}>{offer.metadata?.categories.join(" · ").toUpperCase() || "PASS"}</Text>
                <Text style={ui.heading}>{offerTitle(offer)}</Text>
                {offerMerchantLine(offer) ? <Text style={ui.muted}>{offerMerchantLine(offer)}</Text> : null}
                {passSummary(offer) ? <Text style={ui.body}>{passSummary(offer)}</Text> : null}
                <Text style={[ui.heading, { color: colors.teal }]}>{formatShannons(offer.amount_shannons)}</Text>
                <Text style={ui.muted}>Available until {formatOfferExpiry(offer.expires_at)} WAT</Text>
              </View>
            </Pressable>
          ))}
          {moreError ? (
            <Text accessibilityLiveRegion="polite" style={ui.muted}>
              {moreError}
            </Text>
          ) : null}
        </View>
      )}
      {items.length > 0 && offers.hasNextPage ? <Button label={offers.isFetchingNextPage ? "Loading Offers…" : moreError ? "Retry loading more" : "Load more Offers"} onPress={() => void offers.fetchNextPage()} disabled={offers.isFetchingNextPage} secondary /> : null}
    </Page>
  );
}

export function LiveOfferDetails({ id }: { id?: string }) {
  const { ui, colors } = useTheme();
  const now = useNow();
  const router = useRouter();
  const sessionStatus = useSessionStore((state) => state.status);
  const session = useSessionStore((state) => state.session);
  const validId = Boolean(id && isOfferId(id));
  const query = useOffer(validId ? id : undefined);
  const offer = query.data;
  const notFound = !validId || (query.error instanceof ApiError && query.error.status === 404);

  const expired = Boolean(offer && Date.parse(offer.expires_at) <= now);

  return (
    <Page title="Offer" back>
      {getApiConfigurationError() ? (
        <StatePanel
          title="API URL needs attention"
          message={getApiConfigurationError()}
        />
      ) : notFound ? (
        <StatePanel
          title="Offer unavailable"
          message="This Offer may have expired or is no longer available."
        />
      ) : query.isPending ? (
        <Skeleton />
      ) : query.isError ? (
        <StatePanel
          title="Offer couldn’t be loaded"
          message={query.error.message}
          action="Retry"
          onAction={() => void query.refetch()}
        />
      ) : expired ? (
        <StatePanel
          title="Offer expired"
          message="This Offer is no longer available."
        />
      ) : offer && offer.status !== "available" ? (
        <StatePanel title="Offer unavailable" message={`This Offer is ${offer.status.replace(/_/g, " ")} and can’t be purchased.`} />
      ) : offer ? (
        <>
          <View style={[ui.panel, { gap: 12 }]}>
            <OfferCover media={offer.metadata?.media[0]} height={220} />
            <Text style={ui.eyebrow}>{offer.metadata?.categories.join(" · ").toUpperCase() || "PASS"}</Text>
            <Text style={ui.title}>{offerTitle(offer)}</Text>
            {offerMerchantLine(offer) ? <Text style={ui.body}>{offerMerchantLine(offer)}</Text> : null}
            <Text style={[ui.title, { color: colors.teal }]}>{formatShannons(offer.amount_shannons)}</Text>
            {passSummary(offer) ? <Text style={ui.body}>{passSummary(offer)}</Text> : null}
            {offer.metadata?.description ? <Text style={ui.body}>{offer.metadata.description}</Text> : null}
            <Text style={ui.muted}>Available until {formatOfferExpiry(offer.expires_at)} WAT</Text>
            {offer.metadata?.redemption_start_at || offer.metadata?.redemption_end_at ? (
              <Text style={ui.muted}>
                Pass valid {offer.metadata.redemption_start_at ? `from ${formatOfferExpiry(offer.metadata.redemption_start_at)}` : ""}
                {offer.metadata.redemption_start_at && offer.metadata.redemption_end_at ? " to " : ""}
                {offer.metadata.redemption_end_at ? formatOfferExpiry(offer.metadata.redemption_end_at) : ""} WAT
              </Text>
            ) : null}
            {offer.metadata?.redemption ? <Text style={ui.body}>How to redeem: {offer.metadata.redemption}</Text> : null}
            {offer.metadata?.restrictions ? <Text style={ui.muted}>Restrictions: {offer.metadata.restrictions}</Text> : null}
          </View>
          {offer.seller_id === session?.user.id ? <StatePanel title="This is your Offer" message="You can’t buy an Offer from your own account." />
            : sessionStatus === "restoring" ? <StatePanel title="Checking sign-in" message="One moment." />
              : <Button label={session ? "Buy Offer" : "Buy as guest"} onPress={() =>
                router.push({ pathname: "/checkout/[id]", params: { id: offer.id } })
              } />}
        </>
      ) : null}
    </Page>
  );
}
