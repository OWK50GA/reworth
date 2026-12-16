import { Pressable, Text, View } from "react-native";
import { useRouter, type Href } from "expo-router";
import {
  ApiError,
  formatOfferExpiry,
  formatShannons,
  getApiConfigurationError,
  isOfferId,
} from "../data/api";
import { useNow } from "../hooks/use-marketplace";
import { useOffer, useOffers } from "../hooks/use-offers";
import { useTheme } from "../theme";
import { Button, Skeleton, StatePanel } from "./ui";
import { Page } from "./screens";
import { useSessionStore } from "../state/session";

export function LiveMarketplace({ explore = false }: { explore?: boolean }) {
  const { colors, ui } = useTheme();
  const router = useRouter();
  const offers = useOffers();
  const items = offers.data?.pages.flatMap((page) => page.items) ?? [];
  const moreError = offers.isFetchNextPageError
    ? offers.error instanceof Error
      ? offers.error.message
      : "Could not load more Offers."
    : "";

  return (
    <Page
      title={explore ? "Explore Offers" : "Available Offers"}
      showNotifications={false}
    >
      <Text style={ui.muted}>
        Browse transferable services priced in CKB.
      </Text>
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
      ) : (
        <View style={{ gap: 14 }}>
          {items.map((offer) => (
            <Pressable
              key={offer.id}
              accessibilityRole="button"
              accessibilityLabel={`Open Offer ${offer.id}, ${formatShannons(
                offer.amount_shannons,
              )}`}
              onPress={() => router.push(`/offers/${offer.id}` as Href)}
              style={({ pressed }) => [
                ui.panel,
                { opacity: pressed ? 0.8 : 1 },
              ]}
            >
              <Text style={ui.eyebrow}>
                OFFER · {offer.id.slice(0, 8).toUpperCase()}
              </Text>
              <Text style={[ui.heading, { color: colors.teal }]}>
                {formatShannons(offer.amount_shannons)}
              </Text>
              <Text style={ui.muted}>
                Available until {formatOfferExpiry(offer.expires_at)} WAT
              </Text>
            </Pressable>
          ))}
          {moreError ? (
            <Text accessibilityLiveRegion="polite" style={ui.muted}>
              {moreError}
            </Text>
          ) : null}
          {offers.hasNextPage ? (
            <Button
              label={
                offers.isFetchingNextPage
                  ? "Loading Offers…"
                  : moreError
                    ? "Retry loading more"
                    : "Load more Offers"
              }
              onPress={() => void offers.fetchNextPage()}
              disabled={offers.isFetchingNextPage}
              secondary
            />
          ) : null}
        </View>
      )}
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
      ) : offer ? (
        <>
          <View style={ui.panel}>
            <Text style={ui.eyebrow}>OFFER · {offer.id.slice(0, 8).toUpperCase()}</Text>
            <Text style={[ui.title, { color: colors.teal }]}>{formatShannons(offer.amount_shannons)}</Text>
            <Text style={ui.body}>Available until {formatOfferExpiry(offer.expires_at)} WAT</Text>
          </View>
          {offer.seller_id === session?.user.id ? <StatePanel title="This is your Offer" message="You can’t buy an Offer from your own account." />
            : sessionStatus === "restoring" ? <StatePanel title="Checking sign-in" message="One moment." />
              : <Button label={session ? "Buy Offer" : "Sign in to buy"} onPress={() => session
                ? router.push({ pathname: "/checkout/[id]", params: { id: offer.id } })
                : router.push("/sign-in")} />}
        </>
      ) : null}
    </Page>
  );
}
