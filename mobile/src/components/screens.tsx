import { useRef, useState, type ReactNode } from "react";
import {
  Modal,
  Pressable,
  ScrollView,
  Text,
  TextInput,
  View,
  type KeyboardTypeOptions,
} from "react-native";
import { SafeAreaView } from "react-native-safe-area-context";
import { useLocalSearchParams, useRouter } from "expo-router";
import { useTheme } from "../theme";
import { useDemo } from "../state";
import { available, units, type Command } from "../data/demo";
import {
  canPurchase,
  entitlementLabel,
  money,
  type Listing,
} from "../data/marketplace";
import { useNow } from "../hooks/use-marketplace";
import {
  Badge,
  Button,
  Expiry,
  Icon,
  IconButton,
  ListingPhoto,
  Price,
  StatePanel,
} from "./ui";
import { FadeIn } from "./motion";
import { Logo } from "./logo";
export function Page({
  title,
  children,
  back = false,
  showNotifications = true,
  notificationCount = 0,
}: {
  title: string;
  children: ReactNode;
  back?: boolean;
  showNotifications?: boolean;
  notificationCount?: number;
}) {
  const { ui, colors } = useTheme();
  const router = useRouter();
  return (
    <SafeAreaView style={ui.page} edges={["top", "bottom"]}>
      <ScrollView
        keyboardShouldPersistTaps="handled"
        contentContainerStyle={ui.content}
      >
        <View style={ui.between}>
          {back ? (
            <IconButton
              name="arrow-left"
              label="Go back"
              onPress={() =>
                router.canGoBack() ? router.back() : router.replace("/")
              }
            />
          ) : (
            <Logo size={34} />
          )}
          {!back && showNotifications && (
            <View style={{ position: "relative" }}>
              <IconButton
                name="bell"
                label={notificationCount > 0 ? `Notifications, ${notificationCount} unread` : "Notifications"}
                onPress={() => router.push("/notifications")}
              />
              {notificationCount > 0 ? (
                <View
                  accessibilityLabel={`${notificationCount} unread notifications`}
                  style={{
                    position: "absolute",
                    top: -2,
                    right: -2,
                    minWidth: 18,
                    height: 18,
                    paddingHorizontal: 4,
                    borderRadius: 9,
                    alignItems: "center",
                    justifyContent: "center",
                    backgroundColor: colors.amber,
                  }}
                >
                  <Text style={{ color: colors.onPrimary, fontSize: 10, fontWeight: "800" }}>
                    {notificationCount > 99 ? "99+" : notificationCount}
                  </Text>
                </View>
              ) : null}
            </View>
          )}
        </View>
        <Text accessibilityRole="header" style={ui.title}>
          {title}
        </Text>
        {children}
      </ScrollView>
    </SafeAreaView>
  );
}
export function Field({
  label,
  value,
  onChange,
  multiline = false,
  keyboardType = "default",
  secureTextEntry = false,
  autoCapitalize = "sentences",
  autoCorrect = true,
}: {
  label: string;
  value: string;
  onChange: (s: string) => void;
  multiline?: boolean;
  keyboardType?: KeyboardTypeOptions;
  secureTextEntry?: boolean;
  autoCapitalize?: "none" | "sentences" | "words" | "characters";
  autoCorrect?: boolean;
}) {
  const { ui, colors } = useTheme();
  const [passwordVisible, setPasswordVisible] = useState(false);
  return (
    <View style={{ gap: 8 }}>
      <Text style={ui.muted}>{label}</Text>
      <View>
        <TextInput
          accessibilityLabel={label}
          value={value}
          onChangeText={onChange}
          multiline={multiline}
          numberOfLines={multiline ? 4 : 1}
          keyboardType={keyboardType}
          secureTextEntry={secureTextEntry && !passwordVisible}
          autoCapitalize={autoCapitalize}
          autoCorrect={autoCorrect}
          style={[
            ui.body,
            {
              backgroundColor: colors.surface,
              borderWidth: 1,
              borderColor: colors.line,
              borderRadius: 12,
              padding: 14,
              paddingRight: secureTextEntry ? 56 : 14,
              minHeight: 50,
              ...(multiline ? { minHeight: 112, textAlignVertical: "top" as const } : {}),
            },
          ]}
        />
        {secureTextEntry && (
          <Pressable
            accessibilityRole="button"
            accessibilityLabel={passwordVisible ? "Hide password" : "Show password"}
            onPress={() => setPasswordVisible((visible) => !visible)}
            style={{ position: "absolute", right: 4, top: 0, bottom: 0, width: 48, alignItems: "center", justifyContent: "center" }}
          >
            <Icon name={passwordVisible ? "eye-off" : "eye"} color={colors.muted} />
          </Pressable>
        )}
      </View>
    </View>
  );
}
export function Quantity({
  value,
  max,
  onChange,
}: {
  value: number;
  max: number;
  onChange: (n: number) => void;
}) {
  const { ui } = useTheme();
  return (
    <View style={ui.between}>
      <Text style={ui.body}>Quantity · up to {max}</Text>
      <View style={ui.row}>
        <Button
          label="−"
          disabled={value <= 1}
          onPress={() => onChange(value - 1)}
          secondary
        />
        <FadeIn key={value}>
          <Text accessibilityLabel={`Quantity ${value}`} style={ui.body}>
            {value}
          </Text>
        </FadeIn>
        <Button
          label="+"
          disabled={value >= max}
          onPress={() => onChange(value + 1)}
          secondary
        />
      </View>
    </View>
  );
}
function useAction() {
  const { execute } = useDemo();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const lock = useRef(false);
  async function run(
    command: Command,
    done?: (id: string) => void,
    id?: string,
  ) {
    if (lock.current) return;
    lock.current = true;
    setBusy(true);
    setError("");
    try {
      const result = await execute(command, id);
      done?.(result);
    } catch (e) {
      setError(e instanceof Error ? e.message : "Please try again.");
    } finally {
      lock.current = false;
      setBusy(false);
    }
  }
  return { run, busy, error };
}
export function ErrorText({ text }: { text: string }) {
  const { ui, colors } = useTheme();
  return text ? (
    <Text
      accessibilityLiveRegion="polite"
      style={[ui.body, { color: colors.amber }]}
    >
      {text}
    </Text>
  ) : null;
}
function Terms({ listing }: { listing: Listing }) {
  const { ui } = useTheme();
  return (
    <>
      <View style={ui.panel}>
        <Text style={ui.heading}>How to use it</Text>
        <Text style={ui.body}>{listing.redemption}</Text>
      </View>
      <Text style={ui.heading}>Before you buy</Text>
      <Text style={ui.body}>{listing.restrictions}</Text>
    </>
  );
}
export function Details() {
  const { id } = useLocalSearchParams<{ id: string }>();
  const { state, profile, updateProfile } = useDemo();
  const [followError, setFollowError] = useState("");
  const { ui } = useTheme();
  const router = useRouter();
  const now = useNow();
  const l = state.listings.find((l) => l.id === id);
  return (
    <View style={ui.page}>
      <Page title={l?.title ?? "Offer not found"} back>
        {!l ? (
          <StatePanel
            title="Offer not found"
            message="Explore the marketplace for another offer."
          />
        ) : (
          <>
            <View style={{ borderRadius: 16, overflow: "hidden" }}>
              <ListingPhoto photo={l.photo} height={240} />
            </View>
            <View style={ui.between}>
              <Badge>{l.category}</Badge>
              <Expiry listing={l} />
            </View>
            <Text style={ui.heading}>{entitlementLabel(l, now)}</Text>
            <Text style={ui.muted}>
              {l.merchant.name} · {l.merchant.location}
            </Text>
            <Button
              secondary
              label={
                profile.followed.includes(l.merchant.id)
                  ? "Unfollow merchant"
                  : "Follow merchant"
              }
              onPress={() => {
                const id = l.merchant.id;
                setFollowError("");
                updateProfile((p) => ({
                  ...p,
                  followed: p.followed.includes(id)
                    ? p.followed.filter((v) => v !== id)
                    : [...p.followed, id],
                })).catch(() =>
                  setFollowError(
                    "Couldn’t save your followed merchants. Try again.",
                  ),
                );
              }}
            />
            <ErrorText text={followError} />
            <Price listing={l} large />
            <Text style={ui.body}>{l.description}</Text>
            <Text style={ui.muted}>
              Valid until{" "}
              {new Date(l.expiresAt).toLocaleString("en-NG", {
                timeZone: "Africa/Lagos",
              })}{" "}
              WAT
            </Text>
            <Terms listing={l} />
          </>
        )}
      </Page>
      {l && (
        <View style={{ padding: 16 }}>
          <Button
            disabled={!canPurchase(l, now) || !!l.sellerAssetId}
            label={
              l.sellerAssetId
                ? "Your resale listing"
                : canPurchase(l, now)
                  ? "Buy pass · " + money(l.priceKobo)
                  : "Offer unavailable"
            }
            onPress={() =>
              router.push({ pathname: "/checkout/[id]", params: { id: l.id } })
            }
          />
        </View>
      )}
    </View>
  );
}
export function Checkout() {
  const { id } = useLocalSearchParams<{ id: string }>();
  const { state, outcome } = useDemo();
  const { ui } = useTheme();
  const router = useRouter();
  const now = useNow();
  const l = state.listings.find((l) => l.id === id);
  const [quantity, setQuantity] = useState(1);
  const [settled, setSettled] = useState("");
  const [request, setRequest] = useState(
    () => `purchase-${Date.now()}-${Math.random()}`,
  );
  const action = useAction();
  if (!l)
    return (
      <Page title="Offer unavailable" back>
        <StatePanel
          title="Offer not found"
          message="Please choose another offer."
        />
      </Page>
    );
  const total = Math.round((l.priceKobo * quantity) / units(l));
  return (
    <Page
      title={
        settled
          ? outcome === "success"
            ? "Your pass is ready"
            : "Purchase not completed"
          : "Review purchase"
      }
      back
    >
      {settled ? (
        <>
          <StatePanel
            title={
              outcome === "success"
                ? "Pass saved"
                : outcome === "failed"
                  ? "Purchase unsuccessful"
                  : "Settlement expired"
            }
            message={
              outcome === "success"
                ? "Your pass is saved in My Assets."
                : "No asset was added and no money was charged."
            }
          />
          {outcome === "success" ? (
            <Button
              label="Open your pass"
              onPress={() =>
                router.replace({
                  pathname: "/asset/[id]",
                  params: { id: settled },
                })
              }
            />
          ) : (
            <Button
              label="Try again"
              onPress={() => {
                setRequest(`purchase-${Date.now()}-${Math.random()}`);
                setSettled("");
              }}
            />
          )}
        </>
      ) : (
        <>
          <Text style={ui.heading}>{l.title}</Text>
          <Text style={ui.muted}>{l.merchant.name}</Text>
          <Quantity value={quantity} max={units(l)} onChange={setQuantity} />
          <View style={ui.panel}>
            <Text style={ui.body}>Asking price · {money(total)}</Text>
            <Text style={ui.muted}>Service fee · {money(0)}</Text>
            <Text style={ui.heading}>Total · {money(total)}</Text>
          </View>
          <ErrorText text={action.error} />
          <Button
            label={action.busy ? "Saving your pass…" : "Confirm purchase"}
            disabled={action.busy || !canPurchase(l, now)}
            onPress={() =>
              action.run(
                { type: "purchase", listingId: l.id, quantity, outcome },
                setSettled,
                request,
              )
            }
          />
          <Text style={ui.muted}>
            This purchase is recorded on this device. No payment will be taken.
          </Text>
        </>
      )}
    </Page>
  );
}
export function Assets() {
  const { state } = useDemo();
  const { ui } = useTheme();
  const router = useRouter();
  const now = useNow();
  const [filter, setFilter] = useState("Active");
  const shown = state.assets.filter((a) =>
    filter === "Expired"
      ? a.listing.expiresAt <= now
      : filter === "Redeemed"
        ? a.quantity === 0
        : filter === "Listed"
          ? a.reserved > 0
          : a.quantity > 0 && a.listing.expiresAt > now,
  );
  return (
    <Page title="Your good things">
      <ScrollView horizontal contentContainerStyle={{ gap: 8 }}>
        {["Active", "Listed", "Redeemed", "Expired"].map((f) => (
          <Button
            key={f}
            label={f}
            secondary={filter !== f}
            onPress={() => setFilter(f)}
          />
        ))}
      </ScrollView>
      {!shown.length && (
        <StatePanel
          title="Nothing here yet"
          message="Passes with this status will appear here."
        />
      )}
      {shown.map((a) => (
        <FadeIn key={filter + a.id}>
          <View style={ui.panel}>
            <Text style={ui.heading}>{a.listing.merchant.name}</Text>
            <Text style={ui.body}>
              {a.listing.entitlement.type === "time-based"
                ? entitlementLabel(a.listing, now)
                : `${a.quantity} remaining · ${a.reserved} reserved`}
            </Text>
            <Expiry listing={a.listing} />
            <Text style={ui.muted}>
              Remaining face value ·{" "}
              {money(
                Math.round(
                  (a.listing.originalKobo * a.quantity) / units(a.listing),
                ),
              )}
            </Text>
            <Button
              label="View pass"
              secondary
              onPress={() =>
                router.push({ pathname: "/asset/[id]", params: { id: a.id } })
              }
            />
          </View>
        </FadeIn>
      ))}
    </Page>
  );
}
export function AssetDetails() {
  const { id } = useLocalSearchParams<{ id: string }>();
  const { state } = useDemo();
  const { ui } = useTheme();
  const now = useNow();
  const router = useRouter();
  const a = state.assets.find((a) => a.id === id);
  return (
    <Page title="Your pass" back>
      {!a ? (
        <StatePanel
          title="Pass not found"
          message="Choose a pass in My Assets."
        />
      ) : (
        <>
          <ListingPhoto photo={a.listing.photo} />
          <Text style={ui.heading}>{a.listing.title}</Text>
          <Text style={ui.body}>{a.listing.merchant.name}</Text>
          <Expiry listing={a.listing} />
          <Text style={ui.muted}>
            Remaining face value ·{" "}
            {money(
              Math.round(
                (a.listing.originalKobo * a.quantity) / units(a.listing),
              ),
            )}
          </Text>
          <Text style={ui.body}>
            {a.quantity} remaining · {a.reserved} reserved · {a.redeemed}{" "}
            redeemed
          </Text>
          <Text style={ui.muted}>
            Original purchase value · {money(a.listing.priceKobo)}
          </Text>
          <Terms listing={a.listing} />
          <Button
            label="Redeem or present pass"
            disabled={available(a) <= 0 || a.listing.expiresAt <= now}
            onPress={() =>
              router.push({ pathname: "/redeem/[id]", params: { id: a.id } })
            }
          />
          <Button
            label="Sell remaining value"
            secondary
            disabled={available(a) <= 0 || a.listing.expiresAt <= now}
            onPress={() =>
              router.push({ pathname: "/sell/[id]", params: { id: a.id } })
            }
          />
          {state.sales
            .filter((s) => s.assetId === a.id)
            .map((s) => (
              <View key={s.id} style={ui.panel}>
                <Text style={ui.body}>
                  Listing · {s.quantity} units · {money(s.priceKobo)}
                </Text>
                <Badge>{s.status}</Badge>
                {s.status === "active" && (
                  <Button
                    label="Manage listing"
                    secondary
                    onPress={() =>
                      router.push({
                        pathname: "/manage/[id]",
                        params: { id: s.id },
                      })
                    }
                  />
                )}
              </View>
            ))}
          <Text style={ui.heading}>Usage history</Text>
          {state.activity
            .filter((x) => x.assetId === a.id)
            .map((x) => (
              <Text key={x.id} style={ui.muted}>
                {x.title} · {new Date(x.at).toLocaleString()}
              </Text>
            ))}
        </>
      )}
    </Page>
  );
}
export function Sell() {
  const { id } = useLocalSearchParams<{ id: string }>();
  const { state } = useDemo();
  const { ui } = useTheme();
  const router = useRouter();
  const a = state.assets.find((a) => a.id === id);
  const [quantity, setQuantity] = useState(1);
  const [price, setPrice] = useState("");
  const [hours, setHours] = useState("24");
  const [review, setReview] = useState(false);
  const action = useAction();
  if (!a)
    return (
      <Page title="Pass unavailable" back>
        <Text style={ui.body}>Choose an owned pass.</Text>
      </Page>
    );
  const kobo = Math.round(Number(price) * 100);
  return (
    <Page title={review ? "Review your listing" : "Pass on the value"} back>
      <Text style={ui.heading}>{a.listing.title}</Text>
      <Quantity
        value={quantity}
        max={available(a)}
        onChange={(n) => {
          setQuantity(n);
          setReview(false);
        }}
      />
      <Field
        label="Asking price for selected quantity (₦)"
        value={price}
        onChange={(s) => {
          setPrice(s);
          setReview(false);
        }}
        keyboardType="decimal-pad"
      />
      <Field
        label="Listing validity (hours)"
        value={hours}
        onChange={(s) => {
          setHours(s);
          setReview(false);
        }}
        keyboardType="decimal-pad"
      />
      <Text style={ui.muted}>
        Original remaining value for selected quantity ·{" "}
        {money(
          Math.round((a.listing.originalKobo * quantity) / units(a.listing)),
        )}
      </Text>
      <View style={ui.panel}>
        <Text style={ui.body}>Service fee · ₦0</Text>
        <Text style={ui.heading}>
          Listing total · {money(Number.isFinite(kobo) ? kobo : 0)}
        </Text>
        <Text style={ui.muted}>This listing will be saved on this device.</Text>
      </View>
      <ErrorText text={action.error} />
      <Button
        label={
          action.busy
            ? "Publishing…"
            : review
              ? "Publish listing"
              : "Review listing"
        }
        disabled={
          action.busy ||
          !Number.isSafeInteger(kobo) ||
          kobo <= 0 ||
          !Number.isFinite(Number(hours)) ||
          Number(hours) <= 0 ||
          available(a) < quantity ||
          !/^\d+(\.\d{1,2})?$/.test(price)
        }
        onPress={() =>
          review
            ? action.run(
                {
                  type: "list",
                  assetId: a.id,
                  quantity,
                  priceKobo: kobo,
                  expiresAt: Math.min(
                    a.listing.expiresAt,
                    Date.now() + Number(hours) * 3600000,
                  ),
                },
                () =>
                  router.replace({
                    pathname: "/asset/[id]",
                    params: { id: a.id },
                  }),
              )
            : setReview(true)
        }
      />
      {review && (
        <Text style={ui.body}>
          Publishing reserves {quantity} units until cancellation or expiry.
          Expiry is capped at your pass validity.
        </Text>
      )}
    </Page>
  );
}
export function Manage() {
  const { id } = useLocalSearchParams<{ id: string }>();
  const { state } = useDemo();
  const { ui } = useTheme();
  const s = state.sales.find((s) => s.id === id);
  const [price, setPrice] = useState(s ? String(s.priceKobo / 100) : "");
  const action = useAction();
  return (
    <Page title="Manage listing" back>
      {!s ? (
        <Text style={ui.body}>Listing not found.</Text>
      ) : (
        <>
          <Badge>{s.status}</Badge>
          <Text style={ui.body}>
            {s.quantity} units · current price {money(s.priceKobo)}
          </Text>
          <Text style={ui.muted}>
            Ends {new Date(s.expiresAt).toLocaleString()}
          </Text>
          <Field
            label="New asking price (₦)"
            value={price}
            onChange={setPrice}
            keyboardType="decimal-pad"
          />
          <ErrorText text={action.error} />
          <Button
            label="Update price"
            disabled={
              action.busy ||
              s.status !== "active" ||
              !/^\d+(\.\d{1,2})?$/.test(price)
            }
            onPress={() =>
              action.run({
                type: "price",
                saleId: s.id,
                priceKobo: Math.round(Number(price) * 100),
              })
            }
          />
          <ConfirmButton
            label="Cancel listing and release units"
            message="Reserved units will become available again."
            disabled={action.busy || s.status !== "active"}
            onConfirm={() => action.run({ type: "cancel", saleId: s.id })}
          />
        </>
      )}
    </Page>
  );
}
export function Redeem() {
  const { id } = useLocalSearchParams<{ id: string }>();
  const { state } = useDemo();
  const { ui } = useTheme();
  const a = state.assets.find((a) => a.id === id);
  const [quantity, setQuantity] = useState(1);
  const [done, setDone] = useState(false);
  const action = useAction();
  const now = useNow();
  return (
    <Page title={done ? "Confirmed" : "Use your pass"} back>
      {!a ? (
        <Text style={ui.body}>Pass not found.</Text>
      ) : (
        <>
          <Logo size={80} />
          <Text style={ui.heading}>{a.listing.merchant.name}</Text>
          <Text style={[ui.body, { fontFamily: "SourceCodePro" }]}>
            RW · {a.id.slice(-8).toUpperCase()}
          </Text>
          <Text style={ui.body}>{a.listing.redemption}</Text>
          <Text style={ui.muted}>
            This records usage on this device. This reference cannot be used for
            merchant entry.
          </Text>
          {a.listing.entitlement.type === "unit-based" && !done && (
            <Quantity
              value={quantity}
              max={available(a)}
              onChange={setQuantity}
            />
          )}
          <ErrorText text={action.error} />
          {done ? (
            <StatePanel
              title="Usage recorded"
              message={
                a.listing.entitlement.type === "time-based"
                  ? "Your membership is valid until its original expiry date."
                  : `${a.quantity} remaining on this pass.`
              }
            />
          ) : (
            <Button
              label={
                action.busy
                  ? "Confirming…"
                  : a.listing.entitlement.type === "time-based"
                    ? "Record presentation"
                    : "Confirm redemption"
              }
              disabled={
                action.busy ||
                a.listing.expiresAt <= now ||
                available(a) < quantity
              }
              onPress={() =>
                action.run({ type: "redeem", assetId: a.id, quantity }, () =>
                  setDone(true),
                )
              }
            />
          )}
        </>
      )}
    </Page>
  );
}
export function ActivityScreen() {
  const { state } = useDemo();
  const { ui } = useTheme();
  const router = useRouter();
  return (
    <Page title="Every exchange">
      {!state.activity.length && (
        <StatePanel
          title="A fresh start"
          message="Your purchases, listings and redemptions will appear here."
        />
      )}
      {state.activity.map((a) => (
        <FadeIn key={a.id}>
          <View style={ui.panel}>
            <Text style={ui.heading}>{a.title}</Text>
            <Text style={ui.body}>{a.description}</Text>
            <Badge>{a.status}</Badge>
            <Button
              label="View details"
              secondary
              onPress={() =>
                router.push({
                  pathname: "/transaction/[id]",
                  params: { id: a.id },
                })
              }
            />
          </View>
        </FadeIn>
      ))}
    </Page>
  );
}
export function Transaction() {
  const { id } = useLocalSearchParams<{ id: string }>();
  const { state } = useDemo();
  const { ui } = useTheme();
  const a = state.activity.find((x) => x.id === id);
  return (
    <Page title="Exchange details" back>
      {!a ? (
        <Text style={ui.body}>Transaction not found.</Text>
      ) : (
        <>
          <Text style={ui.heading}>{a.title}</Text>
          <Badge>{a.status}</Badge>
          <Text style={ui.body}>{a.description}</Text>
          <Text style={ui.heading}>{money(a.amountKobo)}</Text>
          <Text style={ui.muted}>
            {new Date(a.at).toLocaleString()} · RW-
            {a.id.slice(-8).toUpperCase()}
          </Text>
        </>
      )}
    </Page>
  );
}
export function ConfirmButton({
  label,
  message,
  onConfirm,
  disabled = false,
}: {
  label: string;
  message: string;
  onConfirm: () => void;
  disabled?: boolean;
}) {
  const [open, setOpen] = useState(false);
  const { ui, reducedMotion } = useTheme();
  return (
    <>
      <Button
        label={label}
        secondary
        disabled={disabled}
        onPress={() => setOpen(true)}
      />
      <Modal
        transparent
        visible={open}
        onRequestClose={() => setOpen(false)}
        animationType={reducedMotion ? "none" : "fade"}
      >
        <View
          style={{
            flex: 1,
            backgroundColor: "#0008",
            justifyContent: "center",
            padding: 24,
          }}
        >
          <View accessibilityViewIsModal style={ui.panel}>
            <Text style={ui.heading}>{label}?</Text>
            <Text style={ui.body}>{message}</Text>
            <Button
              label="Confirm"
              onPress={() => {
                setOpen(false);
                onConfirm();
              }}
            />
            <Button label="Go back" secondary onPress={() => setOpen(false)} />
          </View>
        </View>
      </Modal>
    </>
  );
}
