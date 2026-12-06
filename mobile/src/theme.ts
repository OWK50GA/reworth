import { StyleSheet } from "react-native";

export const colors = {
  background: "#FAF9F6",
  surface: "#FFFFFF",
  ink: "#183B37",
  muted: "#667773",
  teal: "#08695B",
  pale: "#E9F2EC",
  line: "#E3E8E2",
  amber: "#855414",
  amberPale: "#FFF1D9",
  disabled: "#D9DFDA",
};
export const space = { xs: 4, sm: 8, md: 16, lg: 24, xl: 32 };
export const ui = StyleSheet.create({
  page: { flex: 1, backgroundColor: colors.background },
  content: {
    padding: space.lg,
    gap: space.lg,
    width: "100%",
    maxWidth: 720,
    alignSelf: "center",
  },
  row: { flexDirection: "row", alignItems: "center", gap: space.sm },
  between: {
    flexDirection: "row",
    alignItems: "center",
    justifyContent: "space-between",
    gap: space.md,
  },
  title: {
    fontSize: 30,
    lineHeight: 37,
    fontWeight: "700",
    color: colors.ink,
    letterSpacing: -0.9,
  },
  heading: {
    fontSize: 21,
    lineHeight: 28,
    fontWeight: "700",
    color: colors.ink,
    letterSpacing: -0.4,
  },
  body: { fontSize: 15, lineHeight: 23, color: colors.ink },
  muted: { fontSize: 13, lineHeight: 20, color: colors.muted },
  eyebrow: {
    fontSize: 11,
    lineHeight: 17,
    letterSpacing: 1.6,
    fontWeight: "700",
    color: colors.teal,
  },
  panel: {
    backgroundColor: colors.surface,
    borderRadius: 20,
    borderWidth: 1,
    borderColor: colors.line,
    padding: space.md,
    gap: space.sm,
  },
});
