import { Tabs } from "expo-router";
import { Icon } from "../../components/ui";
import { useTheme } from "../../theme";
import { apiConfigured } from "../../data/api";
export default function TabLayout() {
  const { colors, reducedMotion } = useTheme();
  return (
    <Tabs
      screenOptions={{
        headerShown: false,
        animation: reducedMotion ? "none" : "fade",
        tabBarActiveTintColor: colors.teal,
        tabBarInactiveTintColor: colors.muted,
        tabBarStyle: {
          backgroundColor: colors.surface,
          borderTopColor: colors.line,
          minHeight: 68,
          paddingTop: 8,
          paddingBottom: 8,
        },
        tabBarLabelStyle: { fontSize: 11, fontWeight: "600" },
      }}
    >
      <Tabs.Screen
        name="index"
        options={{
          title: "Home",
          tabBarIcon: ({ focused }) => (
            <Icon name="home" color={focused ? colors.teal : colors.muted} />
          ),
        }}
      />
      <Tabs.Screen
        name="explore"
        options={{
          title: "Explore",
          tabBarIcon: ({ focused }) => (
            <Icon name="search" color={focused ? colors.teal : colors.muted} />
          ),
        }}
      />
      <Tabs.Screen
        name="assets"
        options={{
          href: apiConfigured ? null : "/assets",
          title: "My Assets",
          tabBarIcon: ({ focused }) => (
            <Icon name="layers" color={focused ? colors.teal : colors.muted} />
          ),
        }}
      />
      <Tabs.Screen
        name="activity"
        options={{
          href: apiConfigured ? null : "/activity",
          title: "Activity",
          tabBarIcon: ({ focused }) => (
            <Icon
              name="activity"
              color={focused ? colors.teal : colors.muted}
            />
          ),
        }}
      />
      <Tabs.Screen
        name="profile"
        options={{
          title: "Profile",
          tabBarIcon: ({ focused }) => (
            <Icon name="user" color={focused ? colors.teal : colors.muted} />
          ),
        }}
      />
    </Tabs>
  );
}
