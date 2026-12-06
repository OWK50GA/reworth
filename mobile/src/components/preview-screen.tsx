import { ScrollView, Text, View } from "react-native";
import { useRouter } from "expo-router";
import { SafeAreaView } from "react-native-safe-area-context";
import { Badge, Button, Icon, IconButton } from "./ui";
import { useTheme } from "../theme";
export function PreviewScreen({
  title,
  description,
  icon,
}: {
  title: string;
  description: string;
  icon: "layers" | "activity" | "user" | "bell";
}) {
  const { colors, ui } = useTheme();
  const router = useRouter();
  return (
    <SafeAreaView style={ui.page} edges={["top"]}>
      <ScrollView contentContainerStyle={ui.content}>
        <View style={ui.between}>
          <Text style={ui.eyebrow}>REWORTH</Text>
          {icon === "bell" ? (
            <IconButton
              name="x"
              label="Close notifications"
              onPress={() =>
                router.canGoBack() ? router.back() : router.replace("/")
              }
            />
          ) : (
            <IconButton
              name="bell"
              label="Notifications"
              onPress={() => router.push("/notifications")}
            />
          )}
        </View>
        <Text style={ui.title}>{title}</Text>
        <Badge>Foundation preview</Badge>
        <View style={[ui.panel, { padding: 28, gap: 20 }]}>
          <View
            style={{
              backgroundColor: colors.pale,
              padding: 16,
              borderRadius: 18,
              alignSelf: "flex-start",
            }}
          >
            <Icon name={icon} size={30} color={colors.teal} />
          </View>
          <Text style={ui.heading}>Good things are taking shape.</Text>
          <Text style={ui.body}>{description}</Text>
          <Button
            label="Discover offers"
            onPress={() => router.navigate("/")}
          />
        </View>
        <Text style={ui.muted}>
          This milestone uses sample data. Accounts, transactions and
          notifications are not connected yet.
        </Text>
      </ScrollView>
    </SafeAreaView>
  );
}
