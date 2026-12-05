import 'package:flutter/material.dart';
import '../ffi/recx_controller.dart';
import '../theme/md3e_tokens.dart';
import 'spring_motion.dart';

class MiniDock extends StatelessWidget {
  const MiniDock({
    super.key,
    required this.controller,
  });

  final RecXController controller;

  @override
  Widget build(BuildContext context) {
    final cs = Theme.of(context).colorScheme;
    final cfg = controller.config;

    return Scaffold(
      backgroundColor: const Color(0xFF0B0B0B),
      body: GestureDetector(
        behavior: HitTestBehavior.translucent,
        onPanStart: (_) => controller.windowStartDrag(),
        child: Container(
          decoration: BoxDecoration(
            color: const Color(0xFF0B0B0B),
            borderRadius: BorderRadius.circular(12),
            border: Border.all(
              color: Colors.white.withValues(alpha: 0.08),
              width: 1,
            ),
          ),
          padding: const EdgeInsets.symmetric(vertical: 12, horizontal: 10),
          child: ValueListenableBuilder<TelemetrySnapshot>(
            valueListenable: controller.telemetryNotifier,
            builder: (context, tel, _) {
              final isRec = tel.isRecording;
              final isPaused = tel.isPaused;
              final isActive = tel.isActive;
              final counting = controller.countdownRemaining > 0;

              return Column(
                mainAxisAlignment: MainAxisAlignment.spaceBetween,
                children: [
                  Text(
                    counting
                        ? '${controller.countdownRemaining}с'
                        : formatDurationMs(tel.elapsedMs),
                    maxLines: 1,
                    style:
                        Md3eTypography.emphasizedLabelMedium(context).copyWith(
                      color: isRec
                          ? const Color(0xFFFF2D2D)
                          : counting
                              ? cs.primary
                              : cs.onSurface,
                      fontFeatures: Md3eTypography.tabular,
                    ),
                  ),
                  _CapsuleRecordButton(
                    isRecording: isRec,
                    isPaused: isPaused,
                    isActive: isActive,
                    onTap: controller.toggleRecording,
                  ),
                  _DockCircleButton(
                    icon: isPaused
                        ? Icons.play_arrow_rounded
                        : Icons.pause_rounded,
                    tooltip: isPaused ? 'Продолжить (F10)' : 'Пауза (F10)',
                    enabled: isRec || isPaused,
                    bg: isPaused ? cs.primary : const Color(0xFF1A1A1A),
                    fg: isPaused ? cs.onPrimary : cs.onSurfaceVariant,
                    size: 40,
                    radius: Md3eRadius.full,
                    onTap: controller.togglePause,
                  ),
                  _DockCircleButton(
                    icon: Icons.photo_camera_outlined,
                    tooltip: 'Скриншот (F11)',
                    bg: const Color(0xFF1A1A1A),
                    fg: cs.onSurfaceVariant,
                    size: 40,
                    radius: Md3eRadius.full,
                    onTap: controller.takeScreenshot,
                  ),
                  _DockCircleButton(
                    icon: cfg.recordMic
                        ? Icons.mic_rounded
                        : Icons.mic_off_rounded,
                    tooltip: cfg.recordMic
                        ? 'Выключить микрофон'
                        : 'Включить микрофон',
                    enabled: !isActive,
                    bg: cfg.recordMic ? cs.primary : const Color(0xFF1A1A1A),
                    fg: cfg.recordMic ? cs.onPrimary : cs.onSurfaceVariant,
                    size: 40,
                    radius: cfg.recordMic ? 14 : Md3eRadius.full,
                    onTap: () => controller.updateConfig(
                      cfg.copyWith(recordMic: !cfg.recordMic),
                    ),
                  ),
                  _DockCircleButton(
                    icon: Icons.open_in_full_rounded,
                    tooltip: 'Развернуть окно',
                    bg: Colors.transparent,
                    fg: cs.onSurfaceVariant,
                    size: 36,
                    radius: Md3eRadius.full,
                    onTap: controller.toggleMiniMode,
                  ),
                ],
              );
            },
          ),
        ),
      ),
    );
  }
}

class _CapsuleRecordButton extends StatelessWidget {
  const _CapsuleRecordButton({
    required this.isRecording,
    required this.isPaused,
    required this.isActive,
    required this.onTap,
  });

  final bool isRecording;
  final bool isPaused;
  final bool isActive;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final Color bg = isRecording
        ? const Color(0xFFFF2D2D)
        : isPaused
            ? const Color(0xFF2A2A2A)
            : const Color(0xFF1A1A1A);
    final double targetRadius = isActive ? 14.0 : 22.0;

    return ExpressivePressable(
      onTap: onTap,
      tooltip: isActive ? 'Стоп (F9)' : 'Старт (F9)',
      pressedScale: 0.90,
      hoverScale: 1.05,
      builder: (ctx, hovered, pressed) {
        return SpringValue(
          target: pressed ? 11.0 : targetRadius,
          role: SpringRole.fastSpatial,
          builder: (ctx, r, _) {
            return SpringColor(
              color: hovered && !isActive ? const Color(0xFF242424) : bg,
              role: SpringRole.fastEffects,
              builder: (ctx, animBg, _) {
                return Container(
                  width: 44,
                  height: 44,
                  decoration: BoxDecoration(
                    color: animBg,
                    borderRadius: BorderRadius.circular(r.clamp(8.0, 22.0)),
                    border: isActive
                        ? null
                        : Border.all(color: Colors.white, width: 1.5),
                  ),
                  alignment: Alignment.center,
                  child: AnimatedContainer(
                    duration: const Duration(milliseconds: 180),
                    curve: Curves.easeOutCubic,
                    width: 14,
                    height: 14,
                    decoration: BoxDecoration(
                      color: isActive ? Colors.white : const Color(0xFFFF2D2D),
                      borderRadius: BorderRadius.circular(isActive ? 3.5 : 7),
                    ),
                  ),
                );
              },
            );
          },
        );
      },
    );
  }
}

class _DockCircleButton extends StatelessWidget {
  const _DockCircleButton({
    required this.icon,
    required this.tooltip,
    required this.bg,
    required this.fg,
    required this.size,
    required this.radius,
    required this.onTap,
    this.enabled = true,
  });

  final IconData icon;
  final String tooltip;
  final Color bg;
  final Color fg;
  final double size;
  final double radius;
  final VoidCallback onTap;
  final bool enabled;

  @override
  Widget build(BuildContext context) {
    return ExpressivePressable(
      enabled: enabled,
      onTap: onTap,
      tooltip: tooltip,
      pressedScale: 0.90,
      hoverScale: 1.04,
      builder: (ctx, hovered, pressed) {
        return Opacity(
          opacity: enabled ? 1.0 : 0.35,
          child: SpringValue(
            target: pressed ? 10.0 : radius,
            role: SpringRole.fastSpatial,
            builder: (ctx, r, _) {
              return SpringColor(
                color: bg,
                role: SpringRole.fastEffects,
                builder: (ctx, animBg, _) {
                  return Container(
                    width: size,
                    height: size,
                    decoration: BoxDecoration(
                      color: animBg,
                      borderRadius:
                          BorderRadius.circular(r.clamp(6.0, size * 0.5)),
                    ),
                    alignment: Alignment.center,
                    child: Icon(icon, size: size * 0.48, color: fg),
                  );
                },
              );
            },
          ),
        );
      },
    );
  }
}
