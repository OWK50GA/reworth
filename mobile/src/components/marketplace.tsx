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
import {
  Badge,
  Icon,
  IconButton,
  ListingCard,
  Skeleton,
  StatePanel,
} from "./ui";
import { colors, ui } from "../theme";

export default function Marketplace({
  explore = false,
}: {
  explore?: boolean;
}) {
  const router = useRouter();
  const params = useLocalSearchParams<{ demo?: string }>();
  const demo: DemoState =
    params.demo === "error" || params.demo === "empty" ? params.demo : "normal";
  const { listings, loading, error, retry } = useMarketplace(demo);
  const [query, setQuery] = useState("");
  const [category, setCategory] = useState<Category>("All");
  const now = useNow();
  const visible = filterListings(listings, query, category);
  const filtered = query.trim().length > 0 || category !== "All" || explore;
  const open = (listing: Listing) =>
    router.push({ pathname: "/listing/[id]", params: { id: listing.id } });
  const soon = [...listings]
    .filter((l) => l.expiresAt > now && l.expiresAt - now <= 48 * 3_600_000)
    .sort((a, b) => a.expiresAt - b.expiresAt);
  return (
    <SafeAreaView style={ui.page} edges={["top"]}>
      <ScrollView
        keyboardShouldPersistTaps="handled"
        contentContainerStyle={ui.content}
      >
        <View style={ui.between}>
          <View style={{ flex: 1 }}>
            <Text style={ui.eyebrow}>REWORTH</Text>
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
            {explore ? "Find your next good thing." : "More life.\nLess spend."}
          </Text>
          <Text style={ui.muted}>
            Good things deserve to be used. Find yours for less.
          </Text>
        </View>
        <View style={styles.search}>
          <Icon name="search" color={colors.muted} />
          <TextInput
            accessibilityLabel="Search products or merchants"
            placeholder="Try gym, workspace or a merchant"
            placeholderTextColor={colors.muted}
            value={query}
            onChangeText={setQuery}
            returnKeyType="search"
            style={{ flex: 1, minHeight: 50, color: colors.ink, fontSize: 14 }}
          />
          {query.length > 0 && (
            <IconButton
              name="x"
              label="Clear search"
              onPress={() => setQuery("")}
            />
          )}
        </View>
        <ScrollView
          horizontal
          showsHorizontalScrollIndicator={false}
          contentContainerStyle={{ gap: 8, paddingVertical: 2 }}
        >
          {categories.map((c) => (
            <Pressable
              key={c}
              accessibilityRole="button"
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
                  color: category === c ? "#FFF" : colors.ink,
                  fontSize: 13,
                  fontWeight: "600",
                }}
              >
                {c}
              </Text>
            </Pressable>
          ))}
        </ScrollView>
        {!filtered && (
          <View style={styles.hero}>
            <View style={{ gap: 12, flex: 1 }}>
              <Text style={[ui.eyebrow, { color: "#C9E4CF" }]}>
                VALUE, PASSED ON
              </Text>
              <Text
                style={[
                  ui.heading,
                  { color: "#FFF", fontSize: 25, lineHeight: 31 },
                ]}
              >
                Someone’s unused.{"\n"}Your next favourite.
              </Text>
              <Text style={{ fontSize: 13, lineHeight: 21, color: "#E0EDE6" }}>
                Discover passes, sessions and experiences with more to give.
              </Text>
            </View>
            <View style={styles.heroMark}>
              <Icon name="repeat" size={36} color="#E1EFCA" />
            </View>
          </View>
        )}
        <View style={ui.row}>
          <Badge>Demo marketplace</Badge>
          <Text style={[ui.muted, { flex: 1, fontSize: 11 }]}>
            Sample offers · no real payments
          </Text>
        </View>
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
                <Text style={[ui.muted, { marginTop: -10 }]}>
                  Real expiry dates. Worth a look.
                </Text>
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
            {[...visible]
              .sort((a, b) => b.listedAt - a.listedAt)
              .map((l) => (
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
const styles = StyleSheet.create({
  search: {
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
  hero: {
    backgroundColor: "#104F45",
    padding: 24,
    borderRadius: 22,
    flexDirection: "row",
    alignItems: "center",
    gap: 8,
  },
  heroMark: {
    width: 64,
    height: 90,
    borderRadius: 18,
    backgroundColor: "#2D6B57",
    alignItems: "center",
    justifyContent: "center",
    transform: [{ rotate: "12deg" }],
  },
});
