import 'package:flutter/material.dart';
import '../theme/md3e_tokens.dart';
import 'spring_motion.dart';

class ConnectedGroupOption<T> {
  const ConnectedGroupOption({
    required this.value,
    required this.label,
    this.icon,
    this.selectedIcon,
    this.tooltip,
  });

  final T value;
  final String label;
  final IconData? icon;
  final IconData? selectedIcon;
  final String? tooltip;
}

class Md3eConnectedButtonGroup<T> extends StatefulWidget {
  const Md3eConnectedButtonGroup({
    super.key,
    required this.options,
    required this.selected,
    required this.onSelected,
    this.height = 42,
    this.enabled = true,
  });

  final List<ConnectedGroupOption<T>> options;
  final T selected;
  final ValueChanged<T> onSelected;
  final double height;
  final bool enabled;

  @override
  State<Md3eConnectedButtonGroup<T>> createState() =>
      _Md3eConnectedButtonGroupState<T>();
}

class _Md3eConnectedButtonGroupState<T>
    extends State<Md3eConnectedButtonGroup<T>> {
  int? _pressedIndex;
  int? _hoveredIndex;

  @override
  Widget build(BuildContext context) {
    final cs = Theme.of(context).colorScheme;
    final count = widget.options.length;

    return Row(
      mainAxisSize: MainAxisSize.max,
      children: [
        for (int i = 0; i < count; i++) ...[
          if (i > 0) const SizedBox(width: 2),
          Expanded(
            child: _buildSegment(context, cs, i, count),
          ),
        ],
      ],
    );
  }

  Widget _buildSegment(
    BuildContext context,
    ColorScheme cs,
    int index,
    int count,
  ) {
    final opt = widget.options[index];
    final isSelected = opt.value == widget.selected;
    final isPressed = _pressedIndex == index;
    final isHovered = _hoveredIndex == index;
    final isFirst = index == 0;
    final isLast = index == count - 1;

    final double fullR = widget.height / 2;
    const double innerR = Md3eRadius.small;
    final BorderRadius fixedRadius = BorderRadius.horizontal(
      left: Radius.circular(isFirst ? fullR : innerR),
      right: Radius.circular(isLast ? fullR : innerR),
    );

    final Color baseBg = isSelected ? cs.primary : cs.surfaceContainerHigh;
    final Color bg = isHovered && widget.enabled
        ? Color.alphaBlend(
            (isSelected ? cs.onPrimary : cs.onSurface).withValues(alpha: 0.08),
            baseBg,
          )
        : baseBg;
    final Color fg = isSelected ? cs.onPrimary : cs.onSurfaceVariant;

    Widget child = MouseRegion(
      cursor:
          widget.enabled ? SystemMouseCursors.click : SystemMouseCursors.basic,
      onEnter: (_) => setState(() => _hoveredIndex = index),
      onExit: (_) => setState(() {
        if (_hoveredIndex == index) _hoveredIndex = null;
        if (_pressedIndex == index) _pressedIndex = null;
      }),
      child: GestureDetector(
        behavior: HitTestBehavior.opaque,
        onTapDown: widget.enabled
            ? (_) => setState(() => _pressedIndex = index)
            : null,
        onTapUp: widget.enabled
            ? (_) {
                setState(() => _pressedIndex = null);
                widget.onSelected(opt.value);
              }
            : null,
        onTapCancel: () => setState(() {
          if (_pressedIndex == index) _pressedIndex = null;
        }),
        child: SpringValue(
          target: isPressed ? 0.965 : 1.0,
          role: SpringRole.fastSpatial,
          builder: (ctx, scale, _) {
            return Transform.scale(
              scale: scale,
              child: SpringColor(
                color: bg,
                role: SpringRole.fastEffects,
                builder: (ctx, animBg, _) {
                  return Container(
                    height: widget.height,
                    alignment: Alignment.center,
                    padding: const EdgeInsets.symmetric(horizontal: 12),
                    decoration: BoxDecoration(
                      color: animBg,
                      borderRadius: fixedRadius,
                    ),
                    child: Row(
                      mainAxisAlignment: MainAxisAlignment.center,
                      mainAxisSize: MainAxisSize.min,
                      children: [
                        if (opt.icon != null) ...[
                          Icon(
                            isSelected
                                ? (opt.selectedIcon ?? opt.icon)
                                : opt.icon,
                            size: 18,
                            color: fg,
                          ),
                          const SizedBox(width: 7),
                        ],
                        Flexible(
                          child: Text(
                            opt.label,
                            maxLines: 1,
                            overflow: TextOverflow.ellipsis,
                            style: (isSelected
                                    ? Md3eTypography.emphasizedLabelLarge(
                                        context)
                                    : Theme.of(context).textTheme.labelLarge!)
                                .copyWith(color: fg),
                          ),
                        ),
                      ],
                    ),
                  );
                },
              ),
            );
          },
        ),
      ),
    );

    if (opt.tooltip != null) {
      child = Tooltip(message: opt.tooltip!, child: child);
    }
    return Opacity(opacity: widget.enabled ? 1.0 : 0.45, child: child);
  }
}

class StandardGroupAction {
  const StandardGroupAction({
    required this.icon,
    this.selectedIcon,
    required this.tooltip,
    required this.onPressed,
    this.label,
    this.selected = false,
    this.enabled = true,
  });

  final IconData icon;
  final IconData? selectedIcon;
  final String tooltip;
  final VoidCallback onPressed;
  final String? label;
  final bool selected;
  final bool enabled;
}

class Md3eStandardButtonGroup extends StatelessWidget {
  const Md3eStandardButtonGroup({
    super.key,
    required this.actions,
    this.height = 48,
  });

  final List<StandardGroupAction> actions;
  final double height;

  @override
  Widget build(BuildContext context) {
    final cs = Theme.of(context).colorScheme;
    return Row(
      mainAxisSize: MainAxisSize.min,
      children: [
        for (int i = 0; i < actions.length; i++) ...[
          if (i > 0) const SizedBox(width: 2),
          _buildAction(context, cs, actions[i], i, actions.length),
        ],
      ],
    );
  }

  Widget _buildAction(
    BuildContext context,
    ColorScheme cs,
    StandardGroupAction act,
    int index,
    int total,
  ) {
    final isFirst = index == 0;
    final isLast = index == total - 1;
    final double outer = height / 2;
    final double inner = 6;
    final radius = BorderRadius.horizontal(
      left: Radius.circular(isFirst ? outer : inner),
      right: Radius.circular(isLast ? outer : inner),
    );
    return ExpressivePressable(
      enabled: act.enabled,
      onTap: act.onPressed,
      tooltip: act.tooltip,
      pressedScale: 0.94,
      hoverScale: 1.0,
      builder: (ctx, hovered, pressed) {
        final Color baseBg =
            act.selected ? cs.primary : cs.surfaceContainerHighest;
        final Color bg = hovered && act.enabled
            ? Color.alphaBlend(
                (act.selected ? cs.onPrimary : cs.onSurface)
                    .withValues(alpha: 0.08),
                baseBg,
              )
            : baseBg;
        final Color fg = act.selected ? cs.onPrimary : cs.onSurfaceVariant;

        return Opacity(
          opacity: act.enabled ? 1.0 : 0.4,
          child: SpringColor(
            color: bg,
            role: SpringRole.fastEffects,
            builder: (ctx, animBg, _) {
              return Container(
                height: height,
                width: act.label != null ? null : height + 4,
                padding: EdgeInsets.symmetric(
                    horizontal: act.label != null ? 16 : 0),
                decoration: BoxDecoration(
                  color: animBg,
                  borderRadius: radius,
                ),
                child: Row(
                  mainAxisAlignment: MainAxisAlignment.center,
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    Icon(
                      act.selected ? (act.selectedIcon ?? act.icon) : act.icon,
                      size: 20,
                      color: fg,
                    ),
                    if (act.label != null) ...[
                      const SizedBox(width: 8),
                      Text(
                        act.label!,
                        style: Md3eTypography.emphasizedLabelLarge(context)
                            .copyWith(color: fg),
                      ),
                    ],
                  ],
                ),
              );
            },
          ),
        );
      },
    );
  }
}
