import { useEffect, useState } from "react";
import { Animated, Easing, Text, View } from "react-native";
import { Logo } from "./logo";
import { Button, Badge } from "./ui";
import { useTheme } from "../theme";
export function Launch({
  started,
  onDone,
}: {
  started: boolean;
  onDone: () => void;
}) {
  const { colors, ui, reducedMotion } = useTheme();
  const [progress] = useState(() => new Animated.Value(0));
  useEffect(() => {
    if (!started) return;
    const timer = setTimeout(onDone, 3000);
    return () => clearTimeout(timer);
  }, [started, onDone]);
  useEffect(() => {
    if (!started) return;
    if (reducedMotion) {
      progress.setValue(1);
      return;
    }
    progress.setValue(0);
    const animation = Animated.timing(progress, {
      toValue: 1,
      duration: 3000,
      easing: Easing.linear,
      useNativeDriver: true,
    });
    animation.start();
    return () => animation.stop();
  }, [started, reducedMotion, progress]);
  const assemble = progress.interpolate({
    inputRange: [0, 0.52, 1],
    outputRange: [0, 1, 1],
  });
  const wordmark = progress.interpolate({
    inputRange: [0, 0.3, 0.7, 1],
    outputRange: [0, 0, 1, 1],
  });
  return (
    <Animated.View
      testID="launch-screen"
      style={[
        ui.page,
        {
          alignItems: "center",
          justifyContent: "center",
          gap: 12,
          opacity: reducedMotion
            ? 1
            : progress.interpolate({
                inputRange: [0, 0.82, 1],
                outputRange: [1, 1, 0],
              }),
        },
      ]}
    >
      <View style={{ width: 96, height: 96 }}>
        <Animated.View
          style={{
            position: "absolute",
            transform: [
              {
                translateX: assemble.interpolate({
                  inputRange: [0, 1],
                  outputRange: [-22, 0],
                }),
              },
            ],
          }}
        >
          <Logo size={96} part="left" />
        </Animated.View>
        <Animated.View
          style={{
            position: "absolute",
            transform: [
              {
                translateX: assemble.interpolate({
                  inputRange: [0, 1],
                  outputRange: [22, 0],
                }),
              },
            ],
          }}
        >
          <Logo size={96} part="right" />
        </Animated.View>
        <Animated.View
          style={{
            position: "absolute",
            left: 40,
            top: 40,
            width: 16,
            height: 16,
            borderRadius: 8,
            backgroundColor: colors.accent,
            opacity: wordmark,
            transform: [{ scale: assemble }],
          }}
        />
      </View>
      <Animated.Text
        style={[
          ui.title,
          {
            opacity: wordmark,
            transform: [
              {
                translateY: wordmark.interpolate({
                  inputRange: [0, 1],
                  outputRange: [7, 0],
                }),
              },
            ],
          },
        ]}
      >
        Reworth
      </Animated.Text>
    </Animated.View>
  );
}
export function Onboarding() {
  const { ui, completeOnboarding } = useTheme();
  const [step, setStep] = useState(0);
  const slides = [
    [
      "Recover unused value",
      "Pass on the sessions, tickets and memberships you won’t use.",
    ],
    [
      "Discover more for less",
      "Find prepaid services with real value still remaining.",
    ],
    [
      "Pass it on with confidence",
      "Review validity and restrictions before each exchange.",
    ],
  ];
  return (
    <View style={[ui.page, { justifyContent: "center", padding: 28, gap: 24 }]}>
      <Logo size={88} />
      <Badge>{step + 1} / 3</Badge>
      <Text style={ui.title}>{slides[step][0]}</Text>
      <Text style={ui.body}>{slides[step][1]}</Text>
      <Button
        label={step === 2 ? "Discover offers" : "Continue"}
        onPress={() => (step === 2 ? completeOnboarding() : setStep(step + 1))}
      />
    </View>
  );
}
