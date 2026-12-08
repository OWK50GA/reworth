import { type ComponentProps, type ReactNode, useState } from "react";
import { Image, Pressable, StyleSheet, Text, View } from "react-native";
import { Feather } from "@expo/vector-icons";
import { useTheme } from "../theme";
import { expiryLabel, money, savings, type Listing } from "../data/marketplace";
import { useNow } from "../hooks/use-marketplace";

export function Icon({
  name,
  size = 20,
  color,
}: {
  name: ComponentProps<typeof Feather>["name"];
  size?: number;
  color?: ComponentProps<typeof Feather>["color"] | null;
}) {
  const { colors } = useTheme();
  return (
    <Feather
      name={name}
      size={size}
      color={color ?? colors.ink}
      accessible={false}
    />
  );
}
export function Button({
  label,
  onPress,
  disabled = false,
  secondary = false,
}: {
  label: string;
  onPress: () => void;
  disabled?: boolean;
  secondary?: boolean;
}) {
  const { colors } = useTheme();
  const styles = makeStyles(colors);
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityState={{ disabled }}
      disabled={disabled}
      onPress={onPress}
      style={({ pressed }) => [
        styles.button,
        {
          backgroundColor: disabled
            ? colors.disabled
            : secondary
              ? colors.pale
              : colors.teal,
          opacity: pressed ? 0.8 : 1,
        },
      ]}
    >
      <Text
        style={[
          styles.buttonText,
          { color: disabled || secondary ? colors.ink : colors.onPrimary },
        ]}
      >
        {label}
      </Text>
    </Pressable>
  );
}
export function IconButton({
  name,
  label,
  onPress,
}: {
  name: ComponentProps<typeof Feather>["name"];
  label: string;
  onPress: () => void;
}) {
  const { colors } = useTheme();
  const styles = makeStyles(colors);
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={label}
      onPress={onPress}
      style={({ pressed }) => [
        styles.iconButton,
        { opacity: pressed ? 0.6 : 1 },
      ]}
    >
      <Icon name={name} />
    </Pressable>
  );
}
export function Badge({
  children,
  amber = false,
}: {
  children: ReactNode;
  amber?: boolean;
}) {
  const { colors } = useTheme();
  const styles = makeStyles(colors);
  return (
    <View
      style={[
        styles.badge,
        { backgroundColor: amber ? colors.amberPale : colors.pale },
      ]}
    >
      <Text
        style={{
          fontSize: 11,
          lineHeight: 17,
          fontWeight: "700",
          color: amber ? colors.amber : colors.teal,
        }}
      >
        {children}
      </Text>
    </View>
  );
}
export function Expiry({ listing }: { listing: Listing }) {
  const now = useNow();
  return (
    <Badge amber={listing.expiresAt - now < 48 * 3_600_000}>
      {expiryLabel(listing.expiresAt, now)}
    </Badge>
  );
}
export function Price({
  listing,
  large = false,
}: {
  listing: Listing;
  large?: boolean;
}) {
  const { colors, ui } = useTheme();
  return (
    <View style={[ui.row, { flexWrap: "wrap" }]}>
      <Text
        style={{
          fontSize: large ? 28 : 20,
          color: colors.teal,
          fontWeight: "700",
          letterSpacing: -0.5,
        }}
      >
        {money(listing.priceKobo)}
      </Text>
      <Text style={[ui.muted, { textDecorationLine: "line-through" }]}>
        {money(listing.originalKobo)}
      </Text>
    </View>
  );
}
const photos = {
  gym: require("../../assets/photos/gym.jpg"),
  workspace: require("../../assets/photos/workspace.jpg"),
  event: require("../../assets/photos/event.jpg"),
};
export function ListingPhoto({
  photo,
  height = 180,
}: {
  photo: Listing["photo"];
  height?: number;
}) {
  const { colors, ui } = useTheme();
  const [failed, setFailed] = useState(false);
  return failed ? (
    <View
      style={{
        height,
        backgroundColor: colors.pale,
        alignItems: "center",
        justifyContent: "center",
      }}
    >
      <Icon name="image" size={32} />
      <Text style={ui.muted}>Service photo unavailable</Text>
    </View>
  ) : (
    <Image
      source={photos[photo]}
      style={{ height, width: "100%" }}
      resizeMode="cover"
      accessible={false}
      onError={() => setFailed(true)}
    />
  );
}
export function ListingCard({
  listing,
  onPress,
  compact = false,
}: {
  listing: Listing;
  onPress: () => void;
  compact?: boolean;
}) {
  const { colors, ui, reducedMotion } = useTheme();
  const styles = makeStyles(colors);
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={`View ${listing.title}, ${money(listing.priceKobo)}`}
      onPress={onPress}
      style={({ pressed }) => [
        styles.card,
        compact && { width: 270 },
        {
          opacity: pressed ? 0.85 : 1,
          transform: [{ scale: pressed && !reducedMotion ? 0.985 : 1 }],
        },
      ]}
    >
      <View>
        <ListingPhoto photo={listing.photo} />
        <View style={styles.discount}>
          <Badge>{savings(listing).percent}% less</Badge>
        </View>
      </View>
      <View style={{ padding: 16, gap: 8 }}>
        <View style={ui.between}>
          <Text style={ui.eyebrow}>{listing.category.toUpperCase()}</Text>
          <Expiry listing={listing} />
        </View>
        <Text style={[ui.heading, { fontSize: 19 }]}>{listing.title}</Text>
        <Text style={ui.muted}>
          {listing.merchant.name} · {listing.merchant.location.split(",")[0]}
        </Text>
        <Price listing={listing} />
        <Text style={ui.muted}>
          {listing.entitlement.type === "unit-based"
            ? `${listing.entitlement.remaining} ${listing.entitlement.unit} included`
            : listing.entitlement.type === "single-use"
              ? "1 general admission ticket"
              : "Remaining membership access"}
        </Text>
      </View>
    </Pressable>
  );
}
export function StatePanel({
  title,
  message,
  action,
  onAction,
}: {
  title: string;
  message: string;
  action?: string;
  onAction?: () => void;
}) {
  const { colors, ui } = useTheme();
  return (
    <View
      style={[ui.panel, { padding: 28, alignItems: "center", gap: 14 }]}
      accessibilityLiveRegion="polite"
    >
      <Icon name="compass" size={30} color={colors.teal} />
      <Text style={[ui.heading, { textAlign: "center" }]}>{title}</Text>
      <Text style={[ui.muted, { textAlign: "center" }]}>{message}</Text>
      {action && onAction && (
        <Button label={action} onPress={onAction} secondary />
      )}
    </View>
  );
}
export function Skeleton() {
  const { colors, ui } = useTheme();
  const styles = makeStyles(colors);
  return (
    <View
      accessibilityLabel="Loading offers"
      accessibilityRole="progressbar"
      style={{ gap: 20 }}
    >
      {[0, 1].map((n) => (
        <View key={n} style={[ui.panel, { padding: 0, overflow: "hidden" }]}>
          <View style={{ height: 180, backgroundColor: colors.line }} />
          <View style={{ padding: 20, gap: 12 }}>
            <View style={styles.skeletonLine} />
            <View style={[styles.skeletonLine, { width: "55%" }]} />
          </View>
        </View>
      ))}
    </View>
  );
}
const makeStyles = (colors: ReturnType<typeof useTheme>["colors"]) =>
  StyleSheet.create({
    button: {
      minHeight: 52,
      padding: 14,
      borderRadius: 28,
      alignItems: "center",
      justifyContent: "center",
    },
    buttonText: {
      fontFamily: "Commissioner",
      fontSize: 15,
      fontWeight: "700",
      lineHeight: 22,
    },
    iconButton: {
      minWidth: 48,
      minHeight: 48,
      borderRadius: 24,
      backgroundColor: colors.surface,
      borderWidth: 1,
      borderColor: colors.line,
      alignItems: "center",
      justifyContent: "center",
    },
    badge: {
      borderRadius: 7,
      paddingHorizontal: 9,
      paddingVertical: 5,
      alignSelf: "flex-start",
      flexShrink: 1,
    },
    card: {
      borderRadius: 16,
      backgroundColor: colors.surface,
      borderWidth: 1,
      borderColor: colors.line,
      overflow: "hidden",
    },
    discount: { position: "absolute", top: 12, left: 12 },
    skeletonLine: {
      height: 16,
      backgroundColor: colors.line,
      borderRadius: 4,
      width: "85%",
    },
  });
