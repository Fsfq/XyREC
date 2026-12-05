import 'package:flutter/material.dart';
import 'md3e_tokens.dart';

abstract final class Md3eTheme {
  static ThemeData monochrome() {
    const black = Color(0xFF000000);
    const surfaceLow = Color(0xFF0C0C0C);
    const surfaceContainer = Color(0xFF121212);
    const surfaceHigh = Color(0xFF1A1A1A);
    const surfaceHighest = Color(0xFF242424);
    const white = Color(0xFFFFFFFF);
    const muted = Color(0xFF9E9E9E);
    const border = Color(0xFF2A2A2A);
    const recordRed = Color(0xFFFF453A);

    const scheme = ColorScheme(
      brightness: Brightness.dark,
      primary: white,
      onPrimary: black,
      primaryContainer: white,
      onPrimaryContainer: black,
      secondary: white,
      onSecondary: black,
      secondaryContainer: Color(0xFF262626),
      onSecondaryContainer: white,
      tertiary: white,
      onTertiary: black,
      tertiaryContainer: Color(0xFF262626),
      onTertiaryContainer: white,
      error: recordRed,
      onError: white,
      errorContainer: Color(0xFF3A1212),
      onErrorContainer: Color(0xFFFFB4AB),
      surface: black,
      onSurface: white,
      onSurfaceVariant: muted,
      surfaceContainerLowest: black,
      surfaceContainerLow: surfaceLow,
      surfaceContainer: surfaceContainer,
      surfaceContainerHigh: surfaceHigh,
      surfaceContainerHighest: surfaceHighest,
      outline: Color(0xFF444444),
      outlineVariant: border,
      inverseSurface: white,
      onInverseSurface: black,
      inversePrimary: black,
    );

    final textTheme = Md3eTypography.baseline(white);

    return ThemeData(
      useMaterial3: true,
      colorScheme: scheme,
      scaffoldBackgroundColor: black,
      textTheme: textTheme,
      fontFamily: 'Segoe UI Variable',
      fontFamilyFallback: const ['Segoe UI', 'Roboto'],
      dividerTheme: const DividerThemeData(
        color: border,
        thickness: 1,
        space: 1,
      ),
      cardTheme: CardThemeData(
        color: surfaceLow,
        elevation: 0,
        margin: EdgeInsets.zero,
        shape: RoundedRectangleBorder(
          borderRadius: BorderRadius.circular(Md3eRadius.extraLarge),
        ),
      ),
      filledButtonTheme: FilledButtonThemeData(
        style: FilledButton.styleFrom(
          backgroundColor: white,
          foregroundColor: black,
          disabledBackgroundColor: surfaceHigh,
          disabledForegroundColor: muted,
        ),
      ),
      snackBarTheme: SnackBarThemeData(
        behavior: SnackBarBehavior.floating,
        backgroundColor: white,
        contentTextStyle: textTheme.bodyMedium?.copyWith(color: black),
        actionTextColor: black,
        shape: RoundedRectangleBorder(
          borderRadius: BorderRadius.circular(Md3eRadius.large),
        ),
      ),
      sliderTheme: SliderThemeData(
        activeTrackColor: white,
        inactiveTrackColor: surfaceHighest,
        thumbColor: white,
        overlayColor: white.withValues(alpha: 0.12),
        trackHeight: 4,
      ),
      switchTheme: SwitchThemeData(
        thumbColor: WidgetStateProperty.resolveWith((states) {
          if (states.contains(WidgetState.selected)) return black;
          return muted;
        }),
        trackColor: WidgetStateProperty.resolveWith((states) {
          if (states.contains(WidgetState.selected)) return white;
          return surfaceHigh;
        }),
        trackOutlineColor: WidgetStateProperty.resolveWith((states) {
          if (states.contains(WidgetState.selected)) return Colors.transparent;
          return border;
        }),
      ),
      tooltipTheme: TooltipThemeData(
        waitDuration: const Duration(milliseconds: 350),
        decoration: BoxDecoration(
          color: white,
          borderRadius: BorderRadius.circular(Md3eRadius.small),
        ),
        textStyle: textTheme.labelMedium?.copyWith(color: black),
      ),
    );
  }
}
