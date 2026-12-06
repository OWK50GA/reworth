import { useEffect, useState } from "react";
import { Modal, ScrollView, Text, View } from "react-native";
import { useLocalSearchParams, useRouter } from "expo-router";
import { SafeAreaView } from "react-native-safe-area-context";
import {
  Button,
  Badge,
  Expiry,
  Icon,
  IconButton,
  ListingPhoto,
  Price,
  Skeleton,
  StatePanel,
} from "../../components/ui";
import {
  canPurchase,
  entitlementLabel,
  getListing,
  money,
  savings,
  type Listing,
} from "../../data/marketplace";
import { useNow } from "../../hooks/use-marketplace";
import { colors, ui } from "../../theme";

export default function ListingDetails() {
  const { id } = useLocalSearchParams<{ id: string }>();
  const router = useRouter();
  const [listing, setListing] = useState<Listing>();
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState(false);
  const [attempt, setAttempt] = useState(0);
  const [preview, setPreview] = useState(false);
  const now = useNow();
  useEffect(() => {
    let active = true;
    setLoading(true);
    setError(false);
    setListing(undefined);
    getListing(id)
      .then((l) => {
        if (active) setListing(l);
      })
      .catch(() => {
        if (active) setError(true);
      })
      .finally(() => {
        if (active) setLoading(false);
      });
    return () => {
      active = false;
    };
  }, [id, attempt]);
  const back = () => (router.canGoBack() ? router.back() : router.replace("/"));
  const date = (timestamp: number) =>
    new Intl.DateTimeFormat("en-NG", {
      dateStyle: "medium",
      timeStyle: "short",
      timeZone: "Africa/Lagos",
    }).format(timestamp);
  return (
    <SafeAreaView style={ui.page} edges={["top", "bottom"]}>
      <View style={[ui.between, { paddingHorizontal: 24, paddingVertical: 8 }]}>
        <IconButton
          name="arrow-left"
          label="Back to marketplace"
          onPress={back}
        />
        <Text style={ui.eyebrow}>THE GOOD DETAILS</Text>
        <View style={{ width: 48 }} />
      </View>
      <ScrollView contentContainerStyle={[ui.content, { paddingTop: 8 }]}>
        {loading ? (
          <Skeleton />
        ) : error ? (
          <StatePanel
            title="Couldn’t load this offer"
            message="Check your connection and try again."
            action="Retry"
            onAction={() => setAttempt((n) => n + 1)}
          />
        ) : !listing ? (
          <StatePanel
            title="Offer not found"
            message="This link doesn’t point to an available demo listing."
            action="Explore offers"
            onAction={back}
          />
        ) : (
          <>
            <View style={{ borderRadius: 22, overflow: "hidden" }}>
              <ListingPhoto photo={listing.photo} height={260} />
            </View>
            <View style={ui.between}>
              <Badge>{listing.category}</Badge>
              <Expiry listing={listing} />
            </View>
            <Text style={ui.title}>{listing.title}</Text>
            <View style={ui.row}>
              <Icon name="map-pin" size={16} />
              <Text style={[ui.muted, { flex: 1 }]}>
                {listing.merchant.location}
              </Text>
            </View>
            <View
              style={[
                ui.panel,
                { backgroundColor: colors.pale, borderColor: colors.pale },
              ]}
            >
              <Text style={ui.eyebrow}>WHAT BECOMES YOURS</Text>
              <Text style={ui.heading}>{entitlementLabel(listing, now)}</Text>
              <Text style={ui.body}>
                {listing.entitlement.type === "time-based"
                  ? "The remaining membership duration, ending on the date below."
                  : listing.entitlement.type === "unit-based"
                    ? "The entire remaining package at the displayed asking price."
                    : "One single-use ticket for the event below."}
              </Text>
              <Text style={ui.muted}>
                Valid until {date(listing.expiresAt)} WAT
              </Text>
              {listing.entitlement.type === "single-use" && (
                <Text style={ui.muted}>
                  Event: {date(listing.entitlement.eventAt)} WAT
                </Text>
              )}
            </View>
            <View style={{ gap: 10 }}>
              <Text style={ui.eyebrow}>ASKING PRICE</Text>
              <Price listing={listing} large />
              <Text style={[ui.body, { color: colors.teal }]}>
                Save {money(savings(listing).amount)} ·{" "}
                {savings(listing).percent}% below remaining value
              </Text>
              <Text style={ui.muted}>
                Original remaining value: {money(listing.originalKobo)}. Fees
                and final total will be shown when checkout is available.
              </Text>
            </View>
            <View style={{ gap: 10 }}>
              <Text style={ui.heading}>A little about this offer</Text>
              <Text style={ui.body}>{listing.description}</Text>
            </View>
            <View style={ui.panel}>
              <View style={ui.row}>
                <View
                  style={{
                    width: 44,
                    height: 44,
                    borderRadius: 14,
                    backgroundColor: colors.pale,
                    alignItems: "center",
                    justifyContent: "center",
                  }}
                >
                  <Icon name="briefcase" color={colors.teal} />
                </View>
                <View style={{ flex: 1 }}>
                  <Text style={[ui.body, { fontWeight: "700" }]}>
                    {listing.merchant.name}
                  </Text>
                  <Text style={ui.muted}>Fictional demo merchant</Text>
                </View>
              </View>
              <Badge amber={!listing.merchant.verified}>
                {listing.merchant.verified
                  ? "Verified · sample status"
                  : "Not verified"}
              </Badge>
            </View>
            <View style={{ gap: 10 }}>
              <Text style={ui.heading}>How to use it</Text>
              <Text style={ui.body}>{listing.redemption}</Text>
            </View>
            <View style={{ gap: 10 }}>
              <Text style={ui.heading}>Before you buy</Text>
              <Text style={ui.body}>{listing.restrictions}</Text>
            </View>
            {!canPurchase(listing, now) && (
              <StatePanel
                title={
                  listing.status === "sold"
                    ? "This offer is no longer available"
                    : "This offer has expired"
                }
                message="You can still view the details, but this offer cannot be purchased."
              />
            )}
            <Text style={ui.muted}>
              Demo listing. Prices, availability and verification are sample
              data.
            </Text>
          </>
        )}
      </ScrollView>
      {listing && !loading && (
        <View
          style={{
            paddingHorizontal: 24,
            paddingTop: 12,
            paddingBottom: 12,
            borderTopWidth: 1,
            borderColor: colors.line,
            backgroundColor: colors.surface,
          }}
        >
          <Button
            label={
              canPurchase(listing, now)
                ? "Continue to purchase"
                : listing.status === "sold"
                  ? "Offer unavailable"
                  : "Offer expired"
            }
            disabled={!canPurchase(listing, now)}
            onPress={() => {
              if (canPurchase(listing, Date.now())) setPreview(true);
            }}
          />
        </View>
      )}
      <Modal
        visible={preview}
        transparent
        animationType="fade"
        onRequestClose={() => setPreview(false)}
      >
        <View
          style={{
            flex: 1,
            backgroundColor: "#183B3780",
            justifyContent: "center",
            padding: 24,
          }}
        >
          <View
            accessibilityViewIsModal
            style={[
              ui.panel,
              {
                padding: 24,
                gap: 18,
                maxWidth: 480,
                width: "100%",
                alignSelf: "center",
              },
            ]}
          >
            <Badge>Foundation preview</Badge>
            <Text accessibilityRole="header" style={ui.heading}>
              A good find. Checkout comes next.
            </Text>
            <Text style={ui.body}>
              This is a sample marketplace. Purchasing is not available yet, and
              no payment will be taken.
            </Text>
            <Button label="Keep exploring" onPress={() => setPreview(false)} />
          </View>
        </View>
      </Modal>
    </SafeAreaView>
  );
}
