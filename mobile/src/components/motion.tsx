import { useEffect, useState, type ReactNode } from "react";
import { Animated, Easing, View } from "react-native";
import { useTheme } from "../theme";

export function Reveal({
  open,
  children,
}: {
  open: boolean;
  children: ReactNode;
}) {
  const { reducedMotion } = useTheme();
  const [progress] = useState(() => new Animated.Value(open ? 1 : 0));
  const [height, measure] = useState(0);
  const [closing, setClosing] = useState(false);
  useEffect(() => {
    if (reducedMotion || (open && !height)) {
      if (reducedMotion) progress.setValue(open ? 1 : 0);
      return;
    }
    const animation = Animated.timing(progress, {
      toValue: open ? 1 : 0,
      duration: 180,
      easing: Easing.out(Easing.cubic),
      useNativeDriver: false,
    });
    animation.start(({ finished }) => {
      if (finished && !open) setClosing(false);
    });
    return () => animation.stop();
  }, [open, reducedMotion, progress, height]);
  if (reducedMotion) return open ? <View>{children}</View> : null;
  if (!open && !closing) return null;
  return (
    <Animated.View
      aria-hidden={!open}
      pointerEvents={open ? "auto" : "none"}
      style={{
        overflow: "hidden",
        height: Animated.multiply(progress, height),
        opacity: progress,
      }}
    >
      <View
        style={{ position: "absolute", left: 0, right: 0, top: 0 }}
        onLayout={(e) => {
          measure(e.nativeEvent.layout.height);
          if (open) setClosing(true);
        }}
      >
        {children}
      </View>
    </Animated.View>
  );
}

export function FadeIn({ children }: { children: ReactNode }) {
  const { reducedMotion } = useTheme();
  const [opacity] = useState(() => new Animated.Value(reducedMotion ? 1 : 0));
  useEffect(() => {
    if (reducedMotion) {
      opacity.setValue(1);
      return;
    }
    const animation = Animated.timing(opacity, {
      toValue: 1,
      duration: 180,
      useNativeDriver: true,
    });
    animation.start();
    return () => animation.stop();
  }, [opacity, reducedMotion]);
  return <Animated.View style={{ opacity }}>{children}</Animated.View>;
}
