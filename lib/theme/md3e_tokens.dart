import 'dart:math' as math;
import 'package:flutter/material.dart';

abstract final class Md3eRadius {
  static const double none = 0;
  static const double extraSmall = 4;
  static const double small = 8;
  static const double medium = 12;
  static const double large = 16;
  static const double largeIncreased = 20;
  static const double extraLarge = 28;
  static const double extraLargeIncreased = 32;
  static const double extraExtraLarge = 48;
  static const double full = 999;

  static double nested(double outer, double padding) =>
      math.max(0.0, outer - padding);
}

enum Md3eMotionScheme { expressive, standard }

abstract final class Md3eMotion {
  static SpringDescription defaultSpatial(Md3eMotionScheme scheme) =>
      scheme == Md3eMotionScheme.expressive
          ? SpringDescription.withDampingRatio(
              mass: 1.0,
              stiffness: 900.0,
              ratio: 0.9,
            )
          : SpringDescription.withDampingRatio(
              mass: 1.0,
              stiffness: 1400.0,
              ratio: 0.95,
            );

  static SpringDescription fastSpatial(Md3eMotionScheme scheme) =>
      scheme == Md3eMotionScheme.expressive
          ? SpringDescription.withDampingRatio(
              mass: 1.0,
              stiffness: 1800.0,
              ratio: 0.85,
            )
          : SpringDescription.withDampingRatio(
              mass: 1.0,
              stiffness: 2400.0,
              ratio: 0.95,
            );

  static SpringDescription slowSpatial(Md3eMotionScheme scheme) =>
      scheme == Md3eMotionScheme.expressive
          ? SpringDescription.withDampingRatio(
              mass: 1.0,
              stiffness: 600.0,
              ratio: 0.9,
            )
          : SpringDescription.withDampingRatio(
              mass: 1.0,
              stiffness: 900.0,
              ratio: 0.95,
            );

  static final SpringDescription defaultEffects =
      SpringDescription.withDampingRatio(
    mass: 1.0,
    stiffness: 1600.0,
    ratio: 1.0,
  );

  static final SpringDescription fastEffects =
      SpringDescription.withDampingRatio(
    mass: 1.0,
    stiffness: 3800.0,
    ratio: 1.0,
  );

  static final SpringDescription slowEffects =
      SpringDescription.withDampingRatio(
    mass: 1.0,
    stiffness: 800.0,
    ratio: 1.0,
  );
}

class Md3eMotionProvider extends InheritedWidget {
  const Md3eMotionProvider({
    super.key,
    required this.scheme,
    required super.child,
  });

  final Md3eMotionScheme scheme;

  static Md3eMotionScheme of(BuildContext context) {
    return context
            .dependOnInheritedWidgetOfExactType<Md3eMotionProvider>()
            ?.scheme ??
        Md3eMotionScheme.expressive;
  }

  @override
  bool updateShouldNotify(Md3eMotionProvider oldWidget) =>
      oldWidget.scheme != scheme;
}

abstract final class Md3eTypography {
  static const List<FontFeature> tabular = [FontFeature.tabularFigures()];

  static TextTheme baseline(Color onSurface) => TextTheme(
        displayLarge: TextStyle(
          fontSize: 57,
          height: 64 / 57,
          letterSpacing: -0.2,
          fontWeight: FontWeight.w400,
          color: onSurface,
        ),
        displayMedium: TextStyle(
          fontSize: 45,
          height: 52 / 45,
          letterSpacing: 0,
          fontWeight: FontWeight.w400,
          color: onSurface,
        ),
        displaySmall: TextStyle(
          fontSize: 36,
          height: 44 / 36,
          letterSpacing: 0,
          fontWeight: FontWeight.w400,
          color: onSurface,
        ),
        headlineLarge: TextStyle(
          fontSize: 32,
          height: 40 / 32,
          letterSpacing: 0,
          fontWeight: FontWeight.w400,
          color: onSurface,
        ),
        headlineMedium: TextStyle(
          fontSize: 28,
          height: 36 / 28,
          letterSpacing: 0,
          fontWeight: FontWeight.w400,
          color: onSurface,
        ),
        headlineSmall: TextStyle(
          fontSize: 24,
          height: 32 / 24,
          letterSpacing: 0,
          fontWeight: FontWeight.w400,
          color: onSurface,
        ),
        titleLarge: TextStyle(
          fontSize: 22,
          height: 28 / 22,
          letterSpacing: 0,
          fontWeight: FontWeight.w400,
          color: onSurface,
        ),
        titleMedium: TextStyle(
          fontSize: 16,
          height: 24 / 16,
          letterSpacing: 0.2,
          fontWeight: FontWeight.w500,
          color: onSurface,
        ),
        titleSmall: TextStyle(
          fontSize: 14,
          height: 20 / 14,
          letterSpacing: 0.1,
          fontWeight: FontWeight.w500,
          color: onSurface,
        ),
        bodyLarge: TextStyle(
          fontSize: 16,
          height: 24 / 16,
          letterSpacing: 0.5,
          fontWeight: FontWeight.w400,
          color: onSurface,
        ),
        bodyMedium: TextStyle(
          fontSize: 14,
          height: 20 / 14,
          letterSpacing: 0.2,
          fontWeight: FontWeight.w400,
          color: onSurface,
        ),
        bodySmall: TextStyle(
          fontSize: 12,
          height: 16 / 12,
          letterSpacing: 0.4,
          fontWeight: FontWeight.w400,
          color: onSurface,
        ),
        labelLarge: TextStyle(
          fontSize: 14,
          height: 20 / 14,
          letterSpacing: 0.1,
          fontWeight: FontWeight.w500,
          color: onSurface,
        ),
        labelMedium: TextStyle(
          fontSize: 12,
          height: 16 / 12,
          letterSpacing: 0.5,
          fontWeight: FontWeight.w500,
          color: onSurface,
        ),
        labelSmall: TextStyle(
          fontSize: 11,
          height: 16 / 11,
          letterSpacing: 0.5,
          fontWeight: FontWeight.w500,
          color: onSurface,
        ),
      );

  static TextStyle emphasizedDisplaySmall(BuildContext ctx) =>
      Theme.of(ctx).textTheme.displaySmall!.copyWith(
            fontWeight: FontWeight.w500,
            letterSpacing: 0,
          );

  static TextStyle emphasizedHeadlineMedium(BuildContext ctx) =>
      Theme.of(ctx).textTheme.headlineMedium!.copyWith(
            fontWeight: FontWeight.w500,
            letterSpacing: 0,
          );

  static TextStyle emphasizedHeadlineSmall(BuildContext ctx) =>
      Theme.of(ctx).textTheme.headlineSmall!.copyWith(
            fontWeight: FontWeight.w500,
            letterSpacing: 0,
          );

  static TextStyle emphasizedTitleLarge(BuildContext ctx) =>
      Theme.of(ctx).textTheme.titleLarge!.copyWith(
            fontWeight: FontWeight.w500,
            letterSpacing: 0,
          );

  static TextStyle emphasizedTitleMedium(BuildContext ctx) =>
      Theme.of(ctx).textTheme.titleMedium!.copyWith(
            fontWeight: FontWeight.w700,
            letterSpacing: 0.15,
          );

  static TextStyle emphasizedTitleSmall(BuildContext ctx) =>
      Theme.of(ctx).textTheme.titleSmall!.copyWith(
            fontWeight: FontWeight.w700,
            letterSpacing: 0.1,
          );

  static TextStyle emphasizedLabelLarge(BuildContext ctx) =>
      Theme.of(ctx).textTheme.labelLarge!.copyWith(
            fontWeight: FontWeight.w700,
            letterSpacing: 0.1,
          );

  static TextStyle emphasizedLabelMedium(BuildContext ctx) =>
      Theme.of(ctx).textTheme.labelMedium!.copyWith(
            fontWeight: FontWeight.w700,
            letterSpacing: 0.5,
          );

  static TextStyle emphasizedLabelSmall(BuildContext ctx) =>
      Theme.of(ctx).textTheme.labelSmall!.copyWith(
            fontWeight: FontWeight.w700,
            letterSpacing: 0.5,
          );
}
