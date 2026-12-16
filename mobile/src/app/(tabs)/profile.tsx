import { useState, type ComponentProps, type ReactNode } from "react";
import { Pressable, Switch, Text, View } from "react-native";
import Constants from "expo-constants";
import { useTheme } from "../../theme";
import { useDemo } from "../../state";
import { useNow } from "../../hooks/use-marketplace";
import {
  Page,
  Field,
  ErrorText,
  ConfirmButton,
} from "../../components/screens";
import { Button, Icon } from "../../components/ui";
import { Reveal } from "../../components/motion";
import { apiConfigured } from "../../data/api";
import { LiveProfile } from "../../components/account";

function Setting({
  title,
  icon,
  open,
  toggle,
  children,
}: {
  title: string;
  icon: ComponentProps<typeof Icon>["name"];
  open: boolean;
  toggle: () => void;
  children: ReactNode;
}) {
  const { ui, colors } = useTheme();
  return (
    <View style={{ borderTopWidth: 1, borderColor: colors.line }}>
      <Pressable
        accessibilityRole="button"
        accessibilityLabel={title}
        aria-expanded={open}
        onPress={toggle}
        style={({ pressed }) => [
          ui.between,
          { minHeight: 58, opacity: pressed ? 0.65 : 1 },
        ]}
      >
        <Icon name={icon} />
        <Text style={[ui.body, { flex: 1 }]}>{title}</Text>
        <Icon name={open ? "chevron-up" : "chevron-down"} size={18} />
      </Pressable>
      <Reveal open={open}>
        <View style={{ gap: 12, paddingBottom: 16 }}>{children}</View>
      </Reveal>
    </View>
  );
}
function DemoProfile() {
  const { ui, colors, appearance, setAppearance, storageError } = useTheme();
  const { profile, state, updateProfile, reset, outcome, setOutcome } =
    useDemo();
  const now = useNow();
  const [section, show] = useState("");
  const [developer, showDeveloper] = useState(false);
  const [name, setName] = useState(profile.name);
  const [email, setEmail] = useState(profile.email);
  const [message, setMessage] = useState("");
  const [busy, setBusy] = useState(false);
  const merchants = [
    ...new Map(state.listings.map((l) => [l.merchant.id, l.merchant])).values(),
  ];
  const activePasses = state.assets.filter(
    (a) => a.quantity > 0 && a.listing.expiresAt > now,
  ).length;
  const purchases = state.activity.filter(
    (a) => a.title === "Purchase successful",
  ).length;
  const initials = profile.name
    .trim()
    .split(/\s+/)
    .slice(0, 2)
    .map((x) => Array.from(x)[0])
    .join("")
    .toUpperCase();
  async function save(work: () => Promise<void>, success = "") {
    setBusy(true);
    setMessage("");
    try {
      await work();
      setMessage(success);
    } catch {
      setMessage("Couldn’t save your changes. Try again.");
    } finally {
      setBusy(false);
    }
  }
  function sectionProps(title: string) {
    return {
      title,
      open: section === title,
      toggle: () => {
        show(section === title ? "" : title);
        setMessage("");
      },
    };
  }
  return (
    <Page title="Profile">
      <View style={ui.panel}>
        <View style={ui.row}>
          <View
            style={{
              backgroundColor: colors.pale,
              width: 58,
              height: 58,
              borderRadius: 29,
              alignItems: "center",
              justifyContent: "center",
            }}
          >
            {initials ? (
              <Text style={ui.heading}>{initials}</Text>
            ) : (
              <Icon name="user" size={25} />
            )}
          </View>
          <View style={{ flex: 1 }}>
            <Text style={ui.heading}>{profile.name || "Your profile"}</Text>
            {!!profile.email && <Text style={ui.muted}>{profile.email}</Text>}
          </View>
        </View>
        <View style={[ui.row, { gap: 24, flexWrap: "wrap" }]}>
          <Text style={ui.body}>
            {activePasses} active {activePasses === 1 ? "pass" : "passes"}
          </Text>
          <Text style={ui.body}>
            {purchases} {purchases === 1 ? "purchase" : "purchases"}
          </Text>
        </View>
      </View>
      <View style={[ui.panel, { gap: 0 }]}>
        <Setting {...sectionProps("Personal information")} icon="user">
          <Field label="Display name" value={name} onChange={setName} />
          <Field
            label="Email (optional)"
            keyboardType="email-address"
            value={email}
            onChange={setEmail}
          />
          <Button
            label="Save changes"
            disabled={busy}
            onPress={() => {
              if (!name.trim()) {
                setMessage("Enter a display name.");
                return;
              }
              if (
                email.trim() &&
                !/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(email.trim())
              ) {
                setMessage("Check your email address.");
                return;
              }
              void save(
                () =>
                  updateProfile((p) => ({
                    ...p,
                    name: name.trim(),
                    email: email.trim(),
                  })),
                "Profile saved.",
              );
            }}
          />
        </Setting>
        <Setting {...sectionProps("Appearance")} icon="sun">
          {(["system", "light", "dark"] as const).map((v) => (
            <Button
              key={v}
              secondary={appearance !== v}
              label={
                (appearance === v ? "✓ " : "") + v[0].toUpperCase() + v.slice(1)
              }
              onPress={() => setAppearance(v)}
            />
          ))}
        </Setting>
        <Setting {...sectionProps("Notifications")} icon="bell">
          {(
            [
              ["activityAlerts", "Account activity"],
              ["expiryAlerts", "Pass expiry reminders"],
            ] as const
          ).map(([key, label]) => (
            <View key={key} style={ui.between}>
              <Text style={[ui.body, { flex: 1 }]}>{label}</Text>
              <Switch
                accessibilityLabel={label}
                value={profile[key]}
                disabled={busy}
                onValueChange={(value) =>
                  void save(() =>
                    updateProfile((p) => ({ ...p, [key]: value })),
                  )
                }
              />
            </View>
          ))}
          <Text style={ui.muted}>
            Choose what appears in your in-app inbox.
          </Text>
        </Setting>
        <Setting {...sectionProps("Followed merchants")} icon="heart">
          {merchants.map((m) => (
            <View key={m.id} style={ui.between}>
              <Text style={[ui.body, { flex: 1 }]}>{m.name}</Text>
              <Button
                secondary
                label={profile.followed.includes(m.id) ? "Unfollow" : "Follow"}
                disabled={busy}
                onPress={() =>
                  void save(() =>
                    updateProfile((p) => ({
                      ...p,
                      followed: p.followed.includes(m.id)
                        ? p.followed.filter((id) => id !== m.id)
                        : [...p.followed, m.id],
                    })),
                  )
                }
              />
            </View>
          ))}
        </Setting>
        <Setting {...sectionProps("Currency")} icon="credit-card">
          <Text style={ui.body}>₦ · Nigerian naira (NGN)</Text>
        </Setting>
        <Setting {...sectionProps("Help")} icon="help-circle">
          <Text style={ui.body}>Where are my passes?</Text>
          <Text style={ui.muted}>
            Open My Assets to see remaining sessions, expiry dates and usage
            history.
          </Text>
          <Text style={ui.body}>How do I cancel a listing?</Text>
          <Text style={ui.muted}>
            Open the pass in My Assets, choose Manage listing and confirm
            cancellation to release the reserved units.
          </Text>
        </Setting>
        <Setting {...sectionProps("About Reworth")} icon="info">
          <Text style={ui.body}>Reworth {Constants.expoConfig?.version}</Text>
          <Text style={ui.muted}>
            Discover and pass on unused prepaid services. Your passes, activity
            and preferences are stored on this device.
          </Text>
          {__DEV__ && (
            <>
              <Button
                secondary
                label="Developer tools"
                onPress={() => showDeveloper(!developer)}
              />
              {developer && (
                <>
                  <Text style={ui.muted}>Checkout outcome</Text>
                  {(["success", "failed", "expired"] as const).map((o) => (
                    <Button
                      key={o}
                      label={o}
                      secondary={o !== outcome}
                      onPress={() => setOutcome(o)}
                    />
                  ))}
                  <ConfirmButton
                    label="Reset marketplace data"
                    message="This restores the original passes and removes purchases, sales and activity on this device."
                    onConfirm={() =>
                      void save(reset, "Marketplace data reset.")
                    }
                  />
                </>
              )}
            </>
          )}
        </Setting>
      </View>
      {!!message && (
        <Text accessibilityLiveRegion="polite" style={ui.body}>
          {message}
        </Text>
      )}
      <ErrorText text={storageError} />
    </Page>
  );
}

export default function ProfileRoute() {
  return apiConfigured ? <LiveProfile /> : <DemoProfile />;
}
