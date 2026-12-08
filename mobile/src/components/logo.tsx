import Svg, { Circle, Path } from "react-native-svg";
import { useTheme } from "../theme";
export function Logo({
  size = 64,
  part = "all",
}: {
  size?: number;
  part?: "left" | "right" | "all";
}) {
  const { colors } = useTheme();
  return (
    <Svg
      width={size}
      height={size}
      viewBox="0 0 80 80"
      accessibilityLabel="Reworth logo"
    >
      {part !== "right" && (
        <Path
          fill={colors.teal}
          d="M16 26C16 19.3726 21.3726 14 28 14H42C45.3137 14 48 16.6863 48 20V26C48 29.3137 45.3137 32 42 32H30C26.6863 32 24 34.6863 24 38V44C24 47.3137 21.3137 50 18 50H16V26Z"
        />
      )}
      {part !== "left" && (
        <Path
          fill={colors.muted}
          d="M64 54C64 60.6274 58.6274 66 52 66H38C34.6863 66 32 63.3137 32 60V54C32 50.6863 34.6863 48 38 48H50C53.3137 48 56 45.3137 56 42V36C56 32.6863 58.6863 30 62 30H64V54Z"
        />
      )}
      {part === "all" && <Circle fill={colors.accent} cx="40" cy="40" r="7" />}
    </Svg>
  );
}
