import 'package:flutter/material.dart';
import '../theme/md3e_tokens.dart';
import 'spring_motion.dart';

class NavRailDestination {
  const NavRailDestination({
    required this.label,
    required this.icon,
    required this.selectedIcon,
    this.badgeCount = 0,
  });

  final String label;
  final IconData icon;
  final IconData selectedIcon;
  final int badgeCount;
}

class Md3eNavigationRail extends StatelessWidget {
  const Md3eNavigationRail({
    super.key,
    required this.destinations,
    required this.selectedIndex,
    required this.expanded,
    required this.onSelect,
    required this.onToggleExpand,
    required this.isRecording,
    required this.isPaused,
    required this.footer,
  });

  final List<NavRailDestination> destinations;
  final int selectedIndex;
  final bool expanded;
  final ValueChanged<int> onSelect;
  final VoidCallback onToggleExpand;
  final bool isRecording;
  final bool isPaused;
  final Widget footer;

  @override
  Widget build(BuildContext context) {
    final cs = Theme.of(context).colorScheme;
    final targetWidth = expanded ? 212.0 : 96.0;

    return SpringValue(
      target: targetWidth,
      role: SpringRole.defaultSpatial,
      builder: (ctx, width, _) {
        final w = width.clamp(92.0, 232.0);
        final showExpandedLayout = w > 148.0;

        return Container(
          width: w,
          color: cs.surface,
          padding: const EdgeInsets.fromLTRB(8, 8, 8, 16),
          child: Column(
            crossAxisAlignment: showExpandedLayout
                ? CrossAxisAlignment.start
                : CrossAxisAlignment.center,
            children: [
              ExpressivePressable(
                onTap: onToggleExpand,
                tooltip: expanded ? 'Свернуть меню' : 'Развернуть меню',
                builder: (ctx, hovered, pressed) {
                  return Container(
                    height: 44,
                    width: showExpandedLayout ? double.infinity : 48,
                    padding: EdgeInsets.symmetric(
                        horizontal: showExpandedLayout ? 14 : 0),
                    decoration: BoxDecoration(
                      color: hovered
                          ? cs.onSurface.withValues(alpha: 0.08)
                          : Colors.transparent,
                      borderRadius: BorderRadius.circular(Md3eRadius.full),
                    ),
                    child: Row(
                      mainAxisAlignment: showExpandedLayout
                          ? MainAxisAlignment.start
                          : MainAxisAlignment.center,
                      children: [
                        Icon(
                          expanded ? Icons.menu_open_rounded : Icons.menu_rounded,
                          color: cs.onSurfaceVariant,
                          size: 22,
                        ),
                        if (showExpandedLayout) ...[
                          const SizedBox(width: 12),
                          Expanded(
                            child: Text(
                              'Меню',
                              overflow: TextOverflow.ellipsis,
                              maxLines: 1,
                              style: Md3eTypography.emphasizedTitleMedium(ctx)
                                  .copyWith(color: cs.onSurface),
                            ),
                          ),
                        ],
                      ],
                    ),
                  );
                },
              ),
              const SizedBox(height: 18),
              for (int i = 0; i < destinations.length; i++) ...[
                _RailItem(
                  destination: destinations[i],
                  selected: i == selectedIndex,
                  expanded: showExpandedLayout,
                  onTap: () => onSelect(i),
                ),
                const SizedBox(height: 10),
              ],
              const Spacer(),
              footer,
            ],
          ),
        );
      },
    );
  }
}

class _RailItem extends StatefulWidget {
  const _RailItem({
    required this.destination,
    required this.selected,
    required this.expanded,
    required this.onTap,
  });

  final NavRailDestination destination;
  final bool selected;
  final bool expanded;
  final VoidCallback onTap;

  @override
  State<_RailItem> createState() => _RailItemState();
}

class _RailItemState extends State<_RailItem> {
  bool _hovered = false;

  @override
  Widget build(BuildContext context) {
    final cs = Theme.of(context).colorScheme;
    final dest = widget.destination;
    final sel = widget.selected;

    final Color pillColor = sel
        ? cs.secondaryContainer
        : _hovered
            ? cs.onSurface.withValues(alpha: 0.08)
            : Colors.transparent;
    final Color iconColor =
        sel ? cs.onSecondaryContainer : cs.onSurfaceVariant;
    final Color labelColor = sel
        ? (widget.expanded ? cs.onSecondaryContainer : cs.secondary)
        : cs.onSurfaceVariant;

    return MouseRegion(
      cursor: SystemMouseCursors.click,
      onEnter: (_) => setState(() => _hovered = true),
      onExit: (_) => setState(() => _hovered = false),
      child: GestureDetector(
        behavior: HitTestBehavior.opaque,
        onTap: widget.onTap,
        child: SpringColor(
          color: pillColor,
          role: SpringRole.fastEffects,
          builder: (ctx, animBg, _) {
            if (widget.expanded) {
              return Container(
                height: 48,
                width: double.infinity,
                padding: const EdgeInsets.symmetric(horizontal: 14),
                decoration: BoxDecoration(
                  color: animBg,
                  borderRadius: BorderRadius.circular(Md3eRadius.full),
                ),
                child: Row(
                  children: [
                    Icon(
                      sel ? dest.selectedIcon : dest.icon,
                      size: 22,
                      color: iconColor,
                    ),
                    const SizedBox(width: 12),
                    Expanded(
                      child: Text(
                        dest.label,
                        maxLines: 1,
                        overflow: TextOverflow.fade,
                        softWrap: false,
                        style: (sel
                                ? Md3eTypography.emphasizedLabelLarge(ctx)
                                : Theme.of(ctx).textTheme.labelLarge!)
                            .copyWith(color: labelColor),
                      ),
                    ),
                    if (dest.badgeCount > 0)
                      Container(
                        padding: const EdgeInsets.symmetric(
                            horizontal: 7, vertical: 2),
                        decoration: BoxDecoration(
                          color: sel
                              ? cs.secondary.withValues(alpha: 0.2)
                              : cs.surfaceContainerHighest,
                          borderRadius: BorderRadius.circular(Md3eRadius.full),
                        ),
                        child: Text(
                          '${dest.badgeCount}',
                          style: Md3eTypography.emphasizedLabelSmall(ctx)
                              .copyWith(
                            color: iconColor,
                            fontFeatures: Md3eTypography.tabular,
                          ),
                        ),
                      ),
                  ],
                ),
              );
            }

            return SizedBox(
              width: double.infinity,
              child: Column(
                mainAxisSize: MainAxisSize.min,
                children: [
                  Stack(
                    clipBehavior: Clip.none,
                    alignment: Alignment.center,
                    children: [
                      SpringValue(
                        target: sel ? 56.0 : (_hovered ? 48.0 : 40.0),
                        role: SpringRole.fastSpatial,
                        builder: (ctx, pillW, _) {
                          return Container(
                            width: pillW.clamp(36.0, 62.0),
                            height: 34,
                            decoration: BoxDecoration(
                              color: animBg,
                              borderRadius:
                                  BorderRadius.circular(Md3eRadius.full),
                            ),
                            alignment: Alignment.center,
                            child: Icon(
                              sel ? dest.selectedIcon : dest.icon,
                              size: 22,
                              color: iconColor,
                            ),
                          );
                        },
                      ),
                      if (dest.badgeCount > 0)
                        Positioned(
                          right: -2,
                          top: 0,
                          child: Container(
                            padding: const EdgeInsets.symmetric(
                                horizontal: 5, vertical: 1),
                            decoration: BoxDecoration(
                              color: cs.tertiary,
                              borderRadius:
                                  BorderRadius.circular(Md3eRadius.full),
                            ),
                            child: Text(
                              '${dest.badgeCount > 99 ? '99+' : dest.badgeCount}',
                              style: Md3eTypography.emphasizedLabelSmall(ctx)
                                  .copyWith(
                                color: cs.onTertiary,
                                fontSize: 10,
                                fontFeatures: Md3eTypography.tabular,
                              ),
                            ),
                          ),
                        ),
                    ],
                  ),
                  const SizedBox(height: 4),
                  Text(
                    dest.label,
                    maxLines: 1,
                    overflow: TextOverflow.fade,
                    softWrap: false,
                    style: (sel
                            ? Md3eTypography.emphasizedLabelMedium(ctx)
                            : Theme.of(ctx).textTheme.labelMedium!)
                        .copyWith(color: labelColor),
                  ),
                ],
              ),
            );
          },
        ),
      ),
    );
  }
}
