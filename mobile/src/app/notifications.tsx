import { Text, View } from "react-native";
import { useRouter } from "expo-router";
import { Page } from "../components/screens";
import { Button, Expiry, StatePanel } from "../components/ui";
import { useDemo } from "../state";
import { useTheme } from "../theme";
import { useNow } from "../hooks/use-marketplace";
import { apiConfigured } from "../data/api";
import { LiveNotifications } from "../components/live-notifications";
function DemoNotifications() {
  const { state, profile } = useDemo();
  const { ui } = useTheme();
  const router = useRouter(),
    now = useNow();
  const expiring = profile.expiryAlerts
    ? state.assets
        .filter(
          (a) =>
            a.quantity > 0 &&
            a.listing.expiresAt > now &&
            a.listing.expiresAt <= now + 48 * 3600000,
        )
        .sort((a, b) => a.listing.expiresAt - b.listing.expiresAt)
    : [];
  const activity = profile.activityAlerts ? state.activity : [];
  return (
    <Page title="Notifications" back>
      {!!expiring.length && <Text style={ui.heading}>Expiring soon</Text>}
      {expiring.map((a) => (
        <View key={a.id} style={ui.panel}>
          <Text style={ui.body}>{a.listing.title}</Text>
          <Expiry listing={a.listing} />
          <Button
            secondary
            label="View pass"
            onPress={() =>
              router.push({ pathname: "/asset/[id]", params: { id: a.id } })
            }
          />
        </View>
      ))}
      {!!activity.length && <Text style={ui.heading}>Account activity</Text>}
      {activity.map((a) => (
        <View style={ui.panel} key={a.id}>
          <Text style={ui.body}>{a.title}</Text>
          <Text style={ui.muted}>{a.description}</Text>
          <Button
            secondary
            label="View details"
            onPress={() =>
              router.push({
                pathname: "/transaction/[id]",
                params: { id: a.id },
              })
            }
          />
        </View>
      ))}
      {!expiring.length && !activity.length && (
        <StatePanel
          title="You’re all caught up"
          message="Manage in-app alerts in your profile."
        />
      )}
    </Page>
  );
}
export default function Notifications() {
  return apiConfigured ? <LiveNotifications /> : <DemoNotifications />;
}
