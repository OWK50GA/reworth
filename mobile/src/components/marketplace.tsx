import { useState } from "react";
import {
  Pressable,
  ScrollView,
  StyleSheet,
  Text,
  TextInput,
  View,
} from "react-native";
import { useLocalSearchParams, useRouter } from "expo-router";
import { SafeAreaView } from "react-native-safe-area-context";
import {
  categories,
  filterListings,
  type Category,
  type DemoState,
  type Listing,
} from "../data/marketplace";
import { useMarketplace, useNow } from "../hooks/use-marketplace";
import { Icon, IconButton, ListingCard, Skeleton, StatePanel } from "./ui";
import { useTheme } from "../theme";
import { useDemo } from "../state";
import { Logo } from "./logo";
import { Reveal } from "./motion";
import { Field } from "./screens";
import { apiConfigured } from "../data/api";
import { LiveMarketplace } from "./live-marketplace";

function DemoMarketplace({
  explore = false,
}: {
  explore?: boolean;
}) {
  const { colors, ui } = useTheme();
  const styles = makeStyles(colors);
  const { state } = useDemo();
  const router = useRouter();
  const params = useLocalSearchParams<{ demo?: string }>();
  const demo: DemoState =
    params.demo === "error" || params.demo === "empty" ? params.demo : "normal";
  const { loading, error, retry } = useMarketplace(demo);
  const listings = demo === "empty" ? [] : state.listings;
  const [query, setQuery] = useState("");
  const [category, setCategory] = useState<Category>("All");
  const now = useNow();
  const [maxPrice, setMaxPrice] = useState("");
  const [minDiscount, setMinDiscount] = useState("");
  const [location, setLocation] = useState("");
  const [validity, setValidity] = useState("");
  const [sort, setSort] = useState("Newest");
  const [filtersOpen, setFiltersOpen] = useState(false);
  const activeFilters = [
    maxPrice,
    minDiscount,
    location,
    validity,
    sort !== "Newest",
  ].filter(Boolean).length;
  function resetFilters() {
    setMaxPrice("");
    setMinDiscount("");
    setLocation("");
    setValidity("");
    setSort("Newest");
  }
  const visible = filterListings(listings, query, category)
    .filter(
      (l) =>
        l.status === "available" &&
        l.expiresAt > now &&
        (!maxPrice || l.priceKobo <= Number(maxPrice) * 100) &&
        (!minDiscount ||
          ((l.originalKobo - l.priceKobo) / l.originalKobo) * 100 >=
            Number(minDiscount)) &&
        l.merchant.location.toLowerCase().includes(location.toLowerCase()) &&
        (!validity || l.expiresAt - now >= Number(validity) * 3600000),
    )
    .sort((a, b) =>
      sort === "Lowest price"
        ? a.priceKobo - b.priceKobo
        : sort === "Nearest expiry"
          ? a.expiresAt - b.expiresAt
          : sort === "Highest discount"
            ? 1 -
              b.priceKobo / b.originalKobo -
              (1 - a.priceKobo / a.originalKobo)
            : b.listedAt - a.listedAt,
    );
  const filtered = query.trim().length > 0 || category !== "All" || explore;
  const open = (listing: Listing) =>
    router.push({ pathname: "/listing/[id]", params: { id: listing.id } });
  const soon = [...listings]
    .filter(
      (l) =>
        l.status === "available" &&
        l.expiresAt > now &&
        l.expiresAt - now <= 48 * 3_600_000,
    )
    .sort((a, b) => a.expiresAt - b.expiresAt);
  return (
    <SafeAreaView style={ui.page} edges={["top"]}>
      <ScrollView
        keyboardShouldPersistTaps="handled"
        contentContainerStyle={ui.content}
      >
        <View style={ui.between}>
          <View style={{ flex: 1 }}>
            <Logo size={30} />
            <View style={ui.row}>
              <Icon name="map-pin" size={14} color={colors.teal} />
              <Text style={ui.muted}>Lagos, Nigeria</Text>
            </View>
          </View>
          <IconButton
            name="bell"
            label="Notifications"
            onPress={() => router.push("/notifications")}
          />
        </View>
        <View style={{ gap: 8 }}>
          <Text style={ui.title}>
            {explore ? "Find your next good thing." : "Curated in Lagos"}
          </Text>
          <Text style={ui.muted}>
            Good things deserve to be used. Find yours for less.
          </Text>
        </View>
        <View style={ui.row}>
          <View style={styles.search}>
            <Icon name="search" color={colors.muted} />
            <TextInput
              accessibilityLabel="Search products or merchants"
              placeholder="Try gym, workspace or a merchant"
              placeholderTextColor={colors.muted}
              value={query}
              onChangeText={setQuery}
              returnKeyType="search"
              style={{
                flex: 1,
                minWidth: 0,
                minHeight: 50,
                color: colors.ink,
                fontSize: 14,
              }}
            />
            {query.length > 0 && (
              <IconButton
                name="x"
                label="Clear search"
                onPress={() => setQuery("")}
              />
            )}
          </View>
          {explore && (
            <Pressable
              accessibilityRole="button"
              accessibilityLabel={
                activeFilters ? `Filters, ${activeFilters} active` : "Filters"
              }
              aria-expanded={filtersOpen}
              onPress={() => setFiltersOpen((v) => !v)}
              style={({ pressed }) => [
                styles.filterButton,
                {
                  backgroundColor: filtersOpen ? colors.teal : colors.surface,
                  opacity: pressed ? 0.75 : 1,
                },
              ]}
            >
              <Icon
                name="sliders"
                color={filtersOpen ? colors.onPrimary : colors.ink}
              />
              {activeFilters > 0 && (
                <View
                  style={{
                    position: "absolute",
                    right: 5,
                    top: 5,
                    width: 9,
                    height: 9,
                    borderRadius: 5,
                    backgroundColor: colors.accent,
                  }}
                />
              )}
            </Pressable>
          )}
        </View>
        {explore && (
          <Reveal open={filtersOpen}>
            <View style={ui.panel}>
              <Text style={ui.heading}>Find your fit</Text>
              <Field
                label="Maximum price (₦)"
                value={maxPrice}
                onChange={setMaxPrice}
                keyboardType="numeric"
              />
              <Field
                label="Minimum discount (%)"
                value={minDiscount}
                onChange={setMinDiscount}
                keyboardType="numeric"
              />
              <Field label="Location" value={location} onChange={setLocation} />
              <Field
                label="Minimum validity (hours)"
                value={validity}
                onChange={setValidity}
                keyboardType="numeric"
              />
              <Text style={ui.muted}>Sort offers</Text>
              <ScrollView
                accessibilityRole="radiogroup"
                accessibilityLabel="Sort offers"
                horizontal
                contentContainerStyle={{ gap: 8 }}
              >
                {[
                  "Newest",
                  "Lowest price",
                  "Highest discount",
                  "Nearest expiry",
                ].map((x) => (
                  <Pressable
                    key={x}
                    accessibilityRole="radio"
                    aria-checked={sort === x}
                    onPress={() => setSort(x)}
                    style={[
                      styles.chip,
                      sort === x && { borderColor: colors.teal },
                    ]}
                  >
                    <Text style={ui.body}>{x}</Text>
                  </Pressable>
                ))}
              </ScrollView>
              <Pressable
                accessibilityRole="button"
                onPress={resetFilters}
                style={{ minHeight: 48, justifyContent: "center" }}
              >
                <Text style={ui.body}>Reset filters</Text>
              </Pressable>
            </View>
          </Reveal>
        )}
        <ScrollView
          horizontal
          showsHorizontalScrollIndicator={false}
          contentContainerStyle={{ gap: 8, paddingVertical: 2 }}
        >
          {categories.map((c) => (
            <Pressable
              key={c}
              accessibilityRole="button"
              aria-pressed={category === c}
              accessibilityState={{ selected: category === c }}
              onPress={() => setCategory(c)}
              style={[
                styles.chip,
                category === c && {
                  backgroundColor: colors.teal,
                  borderColor: colors.teal,
                },
              ]}
            >
              <Text
                style={{
                  color: category === c ? colors.onPrimary : colors.ink,
                  fontSize: 13,
                  fontWeight: "600",
                }}
              >
                {c}
              </Text>
            </Pressable>
          ))}
        </ScrollView>
        {loading ? (
          <Skeleton />
        ) : error ? (
          <StatePanel
            title="Let’s try that again"
            message={error}
            action="Retry"
            onAction={retry}
          />
        ) : visible.length === 0 ? (
          <StatePanel
            title="No offers here just yet"
            message={
              listings.length
                ? "Try another search or category to find something good."
                : "New offers will appear here when they are available."
            }
            action={listings.length ? "Clear filters" : "Refresh"}
            onAction={
              listings.length
                ? () => {
                    setQuery("");
                    setCategory("All");
                    resetFilters();
                  }
                : retry
            }
          />
        ) : (
          <>
            {!filtered && soon.length > 0 && (
              <View style={{ gap: 14 }}>
                <View style={ui.between}>
                  <Text style={ui.heading}>A little time left</Text>
                  <Icon name="clock" color={colors.amber} size={18} />
                </View>

                <ScrollView
                  horizontal
                  showsHorizontalScrollIndicator={false}
                  contentContainerStyle={{ gap: 14, paddingBottom: 2 }}
                >
                  {soon.map((l) => (
                    <ListingCard
                      key={l.id}
                      listing={l}
                      onPress={() => open(l)}
                      compact
                    />
                  ))}
                </ScrollView>
              </View>
            )}
            <View style={ui.between}>
              <Text style={ui.heading}>
                {filtered
                  ? `${visible.length} ${visible.length === 1 ? "offer" : "offers"} to explore`
                  : "Fresh finds"}
              </Text>
              {!filtered && (
                <Pressable
                  accessibilityRole="button"
                  onPress={() => router.navigate("/explore")}
                  style={{ minHeight: 48, justifyContent: "center" }}
                >
                  <Text style={{ color: colors.teal, fontWeight: "600" }}>
                    See all →
                  </Text>
                </Pressable>
              )}
            </View>
            {visible.map((l) => (
              <ListingCard key={l.id} listing={l} onPress={() => open(l)} />
            ))}
          </>
        )}
        <Text style={[ui.muted, { textAlign: "center", fontSize: 11 }]}>
          A second chance for good value.
        </Text>
      </ScrollView>
    </SafeAreaView>
  );
}

export default function Marketplace({ explore = false }: { explore?: boolean }) {
  return apiConfigured ? (
    <LiveMarketplace explore={explore} />
  ) : (
    <DemoMarketplace explore={explore} />
  );
}

const makeStyles = (colors: ReturnType<typeof useTheme>["colors"]) =>
  StyleSheet.create({
    filterButton: {
      width: 50,
      height: 50,
      borderRadius: 14,
      borderWidth: 1,
      borderColor: colors.line,
      alignItems: "center",
      justifyContent: "center",
    },
    search: {
      flex: 1,
      minWidth: 0,
      flexDirection: "row",
      alignItems: "center",
      gap: 10,
      backgroundColor: colors.surface,
      borderWidth: 1,
      borderColor: colors.line,
      borderRadius: 14,
      paddingHorizontal: 14,
    },
    chip: {
      minHeight: 44,
      justifyContent: "center",
      paddingHorizontal: 18,
      borderRadius: 24,
      borderWidth: 1,
      borderColor: colors.line,
      backgroundColor: colors.surface,
    },
  });
