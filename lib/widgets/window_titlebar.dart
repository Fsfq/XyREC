import 'package:flutter/material.dart';
import '../ffi/recx_controller.dart';
import '../theme/md3e_tokens.dart';
import 'spring_motion.dart';
import 'xyrec_wordmark.dart';

class RecXWindowTitleBar extends StatelessWidget {
  const RecXWindowTitleBar({
    super.key,
    required this.controller,
  });

  final RecXController controller;

  @override
  Widget build(BuildContext context) {
    final cs = Theme.of(context).colorScheme;

    return GestureDetector(
      behavior: HitTestBehavior.translucent,
      onPanStart: (_) => controller.windowStartDrag(),
      onDoubleTap: controller.windowToggleMaximize,
      child: Container(
        height: 44,
        color: cs.surface,
        padding: const EdgeInsets.only(left: 18, right: 8),
        child: Row(
          children: [
            XyrecWordmark(
              style: Md3eTypography.emphasizedTitleSmall(context).copyWith(
                color: cs.onSurface,
              ),
            ),
            const SizedBox(width: 8),
            Text(
              '0.1.4 Alpha',
              style: Theme.of(context).textTheme.labelSmall?.copyWith(
                    color: cs.onSurfaceVariant.withValues(alpha: 0.72),
                    fontWeight: FontWeight.w500,
                  ),
            ),
            const Spacer(),
            ValueListenableBuilder<TelemetrySnapshot>(
              valueListenable: controller.telemetryNotifier,
              builder: (ctx, tel, _) => Text(
                '${tel.processCpuPct.toStringAsFixed(1)}% CPU   ${tel.processRamMb.toStringAsFixed(0)} МБ   ${tel.diskFreeGb.toStringAsFixed(1)} ГБ свободно',
                style: Theme.of(ctx).textTheme.labelSmall?.copyWith(
                      color: cs.onSurfaceVariant,
                      fontFeatures: Md3eTypography.tabular,
                    ),
              ),
            ),
            const SizedBox(width: 12),
            _WindowButton(
              icon: Icons.dock_rounded,
              tooltip: 'Мини-панель скраю',
              iconSize: 16,
              onTap: controller.toggleMiniMode,
            ),
            const SizedBox(width: 4),
            _WindowButton(
              icon: Icons.remove_rounded,
              tooltip: 'Свернуть',
              onTap: controller.windowMinimize,
            ),
            const SizedBox(width: 4),
            _WindowButton(
              icon: Icons.crop_square_rounded,
              tooltip: 'Развернуть',
              iconSize: 15,
              onTap: controller.windowToggleMaximize,
            ),
            const SizedBox(width: 4),
            _WindowButton(
              icon: Icons.close_rounded,
              tooltip: 'Закрыть',
              isClose: true,
              onTap: controller.windowClose,
            ),
          ],
        ),
      ),
    );
  }
}

class _WindowButton extends StatelessWidget {
  const _WindowButton({
    required this.icon,
    required this.tooltip,
    required this.onTap,
    this.isClose = false,
    this.iconSize = 18,
  });

  final IconData icon;
  final String tooltip;
  final VoidCallback onTap;
  final bool isClose;
  final double iconSize;

  @override
  Widget build(BuildContext context) {
    final cs = Theme.of(context).colorScheme;
    return ExpressivePressable(
      onTap: onTap,
      tooltip: tooltip,
      pressedScale: 0.90,
      hoverScale: 1.0,
      builder: (ctx, hovered, pressed) {
        final Color bg = hovered
            ? (isClose ? cs.error : cs.surfaceContainerHighest)
            : Colors.transparent;
        final Color fg = hovered
            ? (isClose ? cs.onError : cs.onSurface)
            : cs.onSurfaceVariant;
        return Container(
          width: 34,
          height: 28,
          decoration: BoxDecoration(
            color: bg,
            borderRadius: BorderRadius.circular(Md3eRadius.small),
          ),
          alignment: Alignment.center,
          child: Icon(icon, size: iconSize, color: fg),
        );
      },
    );
  }
}
